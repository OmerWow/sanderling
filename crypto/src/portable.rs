//! Algorithms from RustCrypto and dalek, which Servo has anyway for `crypto.subtle`. They work on
//! every processor, and use its instructions for AES, SHA and carry-less products where it has
//! them.
//!
//! Only for clients: a server would need to sign.

use std::marker::PhantomData;
use std::sync::{Arc, LazyLock};

use aes_gcm::aead::consts::{U12, U16};
use aes_gcm::aead::{AeadInOut, KeyInit};
use aes_gcm::{Aes128Gcm, Aes256Gcm};
use chacha20poly1305::ChaCha20Poly1305;
use hmac::{EagerHash, Hmac, Mac};
use ml_kem::kem::{Decapsulate, KeyExport};
use ml_kem::ml_kem_768;
use rustls::crypto::cipher::{
    AeadKey, InboundOpaqueMessage, InboundPlainMessage, Iv, KeyBlockShape, MessageDecrypter,
    MessageEncrypter, Nonce, OutboundOpaqueMessage, OutboundPlainMessage, PrefixedPayload,
    Tls12AeadAlgorithm, Tls13AeadAlgorithm, UnsupportedOperationError, make_tls12_aad,
    make_tls13_aad,
};
use rustls::crypto::hash::{self, HashAlgorithm};
use rustls::crypto::tls12::PrfUsingHmac;
use rustls::crypto::tls13::HkdfUsingHmac;
use rustls::crypto::{
    ActiveKeyExchange, CipherSuiteCommon, CompletedKeyExchange, CryptoProvider, GetRandomFailed,
    KeyExchangeAlgorithm, KeyProvider, SecureRandom, SharedSecret, SupportedKxGroup,
    WebPkiSupportedAlgorithms, hmac as tls_hmac,
};
use rustls::pki_types::PrivateKeyDer;
use rustls::sign::SigningKey;
use rustls::{
    CipherSuite, ConnectionTrafficSecrets, ContentType, Error, NamedGroup, PeerMisbehaved,
    ProtocolVersion, SignatureScheme, SupportedCipherSuite, Tls12CipherSuite, Tls13CipherSuite,
};
use sha2::{Digest, Sha256, Sha384};

use crate::signatures;

pub fn provider() -> CryptoProvider {
    static ALGORITHMS: LazyLock<WebPkiSupportedAlgorithms> =
        LazyLock::new(|| signatures::with_rare_ones(signatures::ALGORITHMS));
    let mut cipher_suites = CIPHER_SUITES.to_vec();
    if !has_aes() {
        // The sort keeps the order of the others.
        cipher_suites.sort_by_key(|suite| {
            (
                suite.version().version != ProtocolVersion::TLSv1_3,
                !is_chacha(suite),
            )
        });
    }
    CryptoProvider {
        cipher_suites,
        kx_groups: vec![&X25519MlKem768, &X25519, &P256, &P384],
        signature_verification_algorithms: *ALGORITHMS,
        secure_random: &Random,
        key_provider: &NoKeys,
    }
}

/// Without instructions for AES, ChaCha20 is much faster.
fn has_aes() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("aes") && is_x86_feature_detected!("pclmulqdq");
    #[cfg(target_arch = "aarch64")]
    return std::arch::is_aarch64_feature_detected!("aes");
}

fn is_chacha(suite: &SupportedCipherSuite) -> bool {
    matches!(
        suite.suite(),
        CipherSuite::TLS13_CHACHA20_POLY1305_SHA256
            | CipherSuite::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256
            | CipherSuite::TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256
    )
}

#[derive(Debug)]
struct Random;

impl SecureRandom for Random {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), GetRandomFailed> {
        getrandom::fill(bytes).map_err(|_| GetRandomFailed)
    }
}

/// The browser has no certificates of its own.
#[derive(Debug)]
struct NoKeys;

impl KeyProvider for NoKeys {
    fn load_private_key(&self, _: PrivateKeyDer<'static>) -> Result<Arc<dyn SigningKey>, Error> {
        Err(Error::General("signing is not supported".into()))
    }
}

/// After this many messages with one key, AES-GCM needs a new one. It is what `rustls` uses.
const AES_LIMIT: u64 = 1 << 24;

const ECDSA: &[SignatureScheme] = &[
    SignatureScheme::ED25519,
    SignatureScheme::ECDSA_NISTP521_SHA512,
    SignatureScheme::ECDSA_NISTP384_SHA384,
    SignatureScheme::ECDSA_NISTP256_SHA256,
];

const RSA: &[SignatureScheme] = &[
    SignatureScheme::RSA_PSS_SHA512,
    SignatureScheme::RSA_PSS_SHA384,
    SignatureScheme::RSA_PSS_SHA256,
    SignatureScheme::RSA_PKCS1_SHA512,
    SignatureScheme::RSA_PKCS1_SHA384,
    SignatureScheme::RSA_PKCS1_SHA256,
];

macro_rules! tls13 {
    ($suite:ident, $hash:ident, $aead:expr, $limit:expr) => {
        SupportedCipherSuite::Tls13(&Tls13CipherSuite {
            common: CipherSuiteCommon {
                suite: CipherSuite::$suite,
                hash_provider: &Hashing::<$hash>(PhantomData),
                confidentiality_limit: $limit,
            },
            hkdf_provider: &HkdfUsingHmac(&Hashing::<$hash>(PhantomData)),
            aead_alg: $aead,
            quic: None,
        })
    };
}

macro_rules! tls12 {
    ($suite:ident, $hash:ident, $aead:expr, $limit:expr, $sign:expr) => {
        SupportedCipherSuite::Tls12(&Tls12CipherSuite {
            common: CipherSuiteCommon {
                suite: CipherSuite::$suite,
                hash_provider: &Hashing::<$hash>(PhantomData),
                confidentiality_limit: $limit,
            },
            kx: KeyExchangeAlgorithm::ECDHE,
            sign: $sign,
            aead_alg: $aead,
            prf_provider: &PrfUsingHmac(&Hashing::<$hash>(PhantomData)),
        })
    };
}

static CIPHER_SUITES: &[SupportedCipherSuite] = &[
    tls13!(TLS13_AES_128_GCM_SHA256, Sha256, AES_128, AES_LIMIT),
    tls13!(TLS13_AES_256_GCM_SHA384, Sha384, AES_256, AES_LIMIT),
    tls13!(TLS13_CHACHA20_POLY1305_SHA256, Sha256, CHACHA, u64::MAX),
    tls12!(
        TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
        Sha256,
        AES_128,
        AES_LIMIT,
        ECDSA
    ),
    tls12!(
        TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
        Sha384,
        AES_256,
        AES_LIMIT,
        ECDSA
    ),
    tls12!(
        TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
        Sha256,
        CHACHA,
        u64::MAX,
        ECDSA
    ),
    tls12!(
        TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
        Sha256,
        AES_128,
        AES_LIMIT,
        RSA
    ),
    tls12!(
        TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
        Sha384,
        AES_256,
        AES_LIMIT,
        RSA
    ),
    tls12!(
        TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
        Sha256,
        CHACHA,
        u64::MAX,
        RSA
    ),
];

struct Hashing<H>(PhantomData<fn() -> H>);

trait Named: Digest + EagerHash + Clone + Send + Sync + 'static {
    const NAME: HashAlgorithm;
}

impl Named for Sha256 {
    const NAME: HashAlgorithm = HashAlgorithm::SHA256;
}

impl Named for Sha384 {
    const NAME: HashAlgorithm = HashAlgorithm::SHA384;
}

struct Started<H>(H);

impl<H: Named> hash::Hash for Hashing<H> {
    fn start(&self) -> Box<dyn hash::Context> {
        Box::new(Started(H::new()))
    }

    fn hash(&self, data: &[u8]) -> hash::Output {
        hash::Output::new(&H::digest(data))
    }

    fn output_len(&self) -> usize {
        <H as Digest>::output_size()
    }

    fn algorithm(&self) -> HashAlgorithm {
        H::NAME
    }
}

impl<H: Named> hash::Context for Started<H> {
    fn fork_finish(&self) -> hash::Output {
        hash::Output::new(&self.0.clone().finalize())
    }

    fn fork(&self) -> Box<dyn hash::Context> {
        Box::new(Self(self.0.clone()))
    }

    fn finish(self: Box<Self>) -> hash::Output {
        hash::Output::new(&self.0.finalize())
    }

    fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }
}

struct HmacKey<H: EagerHash>(Hmac<H>);

impl<H: Named> tls_hmac::Hmac for Hashing<H>
where
    Hmac<H>: Mac + KeyInit + Clone + Send + Sync,
{
    fn with_key(&self, key: &[u8]) -> Box<dyn tls_hmac::Key> {
        Box::new(HmacKey::<H>(
            <Hmac<H> as KeyInit>::new_from_slice(key).expect("every length is right"),
        ))
    }

    fn hash_output_len(&self) -> usize {
        <H as Digest>::output_size()
    }
}

impl<H: Named> tls_hmac::Key for HmacKey<H>
where
    Hmac<H>: Mac + Clone + Send + Sync,
{
    fn sign_concat(&self, first: &[u8], middle: &[&[u8]], last: &[u8]) -> tls_hmac::Tag {
        let mut mac = self.0.clone();
        mac.update(first);
        for part in middle {
            mac.update(part);
        }
        mac.update(last);
        tls_hmac::Tag::new(&mac.finalize().into_bytes())
    }

    fn tag_len(&self) -> usize {
        <H as Digest>::output_size()
    }
}

/// How messages are encrypted.
struct Encryption<A> {
    key_len: usize,
    /// Whether TLS 1.2 sends eight bytes of the nonce with each message.
    sends_nonce: bool,
    cipher: PhantomData<fn() -> A>,
}

const AES_128: &Encryption<Aes128Gcm> = &Encryption {
    key_len: 16,
    sends_nonce: true,
    cipher: PhantomData,
};
const AES_256: &Encryption<Aes256Gcm> = &Encryption {
    key_len: 32,
    sends_nonce: true,
    cipher: PhantomData,
};
const CHACHA: &Encryption<ChaCha20Poly1305> = &Encryption {
    key_len: 32,
    sends_nonce: false,
    cipher: PhantomData,
};

const TAG_LEN: usize = 16;
const SENT_NONCE_LEN: usize = 8;
const LONGEST_MESSAGE: usize = 1 << 14;

trait Cipher: AeadInOut<NonceSize = U12, TagSize = U16> + KeyInit + Send + Sync + 'static {
    fn with_key(key: &AeadKey) -> Self {
        Self::new_from_slice(key.as_ref()).expect("`key_len` is right")
    }

    fn encrypt(
        &self,
        nonce: [u8; 12],
        aad: &[u8],
        message: &mut [u8],
    ) -> Result<[u8; TAG_LEN], Error> {
        self.encrypt_inout_detached(&nonce.into(), aad, message.into())
            .map(Into::into)
            .map_err(|_| Error::EncryptError)
    }

    fn decrypt(
        &self,
        nonce: [u8; 12],
        aad: &[u8],
        message: &mut [u8],
        tag: [u8; TAG_LEN],
    ) -> Result<(), Error> {
        self.decrypt_inout_detached(&nonce.into(), aad, message.into(), &tag.into())
            .map_err(|_| Error::DecryptError)
    }
}

impl<A> Cipher for A where
    A: AeadInOut<NonceSize = U12, TagSize = U16> + KeyInit + Send + Sync + 'static
{
}

impl<A: Cipher> Tls13AeadAlgorithm for Encryption<A> {
    fn encrypter(&self, key: AeadKey, iv: Iv) -> Box<dyn MessageEncrypter> {
        Box::new(Tls13(A::with_key(&key), iv))
    }

    fn decrypter(&self, key: AeadKey, iv: Iv) -> Box<dyn MessageDecrypter> {
        Box::new(Tls13(A::with_key(&key), iv))
    }

    fn key_len(&self) -> usize {
        self.key_len
    }

    fn extract_keys(
        &self,
        _: AeadKey,
        _: Iv,
    ) -> Result<ConnectionTrafficSecrets, UnsupportedOperationError> {
        Err(UnsupportedOperationError)
    }
}

struct Tls13<A>(A, Iv);

impl<A: Cipher> MessageEncrypter for Tls13<A> {
    fn encrypt(
        &mut self,
        message: OutboundPlainMessage<'_>,
        number: u64,
    ) -> Result<OutboundOpaqueMessage, Error> {
        let len = self.encrypted_payload_len(message.payload.len());
        let mut payload = PrefixedPayload::with_capacity(len);
        payload.extend_from_chunks(&message.payload);
        payload.extend_from_slice(&message.typ.to_array());
        let nonce = Nonce::new(&self.1, number).0;
        let tag = self
            .0
            .encrypt(nonce, &make_tls13_aad(len), payload.as_mut())?;
        payload.extend_from_slice(&tag);
        Ok(OutboundOpaqueMessage::new(
            ContentType::ApplicationData,
            // TLS 1.3 calls itself that here.
            ProtocolVersion::TLSv1_2,
            payload,
        ))
    }

    fn encrypted_payload_len(&self, len: usize) -> usize {
        len + 1 + TAG_LEN
    }
}

impl<A: Cipher> MessageDecrypter for Tls13<A> {
    fn decrypt<'a>(
        &mut self,
        mut message: InboundOpaqueMessage<'a>,
        number: u64,
    ) -> Result<InboundPlainMessage<'a>, Error> {
        let nonce = Nonce::new(&self.1, number).0;
        let aad = make_tls13_aad(message.payload.len());
        let (text, tag) = message
            .payload
            .split_last_chunk_mut::<TAG_LEN>()
            .ok_or(Error::DecryptError)?;
        self.0.decrypt(nonce, &aad, text, *tag)?;
        let len = text.len();
        message.payload.truncate(len);
        message.into_tls13_unpadded_message()
    }
}

impl<A: Cipher> Tls12AeadAlgorithm for Encryption<A> {
    fn encrypter(&self, key: AeadKey, iv: &[u8], sent: &[u8]) -> Box<dyn MessageEncrypter> {
        Box::new(Tls12 {
            cipher: A::with_key(&key),
            iv: Iv::copy(&[iv, sent].concat()),
            sends_nonce: self.sends_nonce,
        })
    }

    fn decrypter(&self, key: AeadKey, iv: &[u8]) -> Box<dyn MessageDecrypter> {
        let mut whole = [0; 12];
        whole[..iv.len()].copy_from_slice(iv);
        Box::new(Tls12 {
            cipher: A::with_key(&key),
            iv: Iv::new(whole),
            sends_nonce: self.sends_nonce,
        })
    }

    fn key_block_shape(&self) -> KeyBlockShape {
        let explicit_nonce_len = if self.sends_nonce { SENT_NONCE_LEN } else { 0 };
        KeyBlockShape {
            enc_key_len: self.key_len,
            fixed_iv_len: 12 - explicit_nonce_len,
            explicit_nonce_len,
        }
    }

    fn extract_keys(
        &self,
        _: AeadKey,
        _: &[u8],
        _: &[u8],
    ) -> Result<ConnectionTrafficSecrets, UnsupportedOperationError> {
        Err(UnsupportedOperationError)
    }
}

struct Tls12<A> {
    cipher: A,
    /// Where the other side sends a part of each nonce, that part is zero here.
    iv: Iv,
    sends_nonce: bool,
}

impl<A: Cipher> MessageEncrypter for Tls12<A> {
    fn encrypt(
        &mut self,
        message: OutboundPlainMessage<'_>,
        number: u64,
    ) -> Result<OutboundOpaqueMessage, Error> {
        let mut payload =
            PrefixedPayload::with_capacity(self.encrypted_payload_len(message.payload.len()));
        let nonce = Nonce::new(&self.iv, number).0;
        let sent = if self.sends_nonce {
            &nonce[12 - SENT_NONCE_LEN..]
        } else {
            &[]
        };
        payload.extend_from_slice(sent);
        payload.extend_from_chunks(&message.payload);
        let aad = make_tls12_aad(number, message.typ, message.version, message.payload.len());
        let tag = self
            .cipher
            .encrypt(nonce, &aad, &mut payload.as_mut()[sent.len()..])?;
        payload.extend_from_slice(&tag);
        Ok(OutboundOpaqueMessage::new(
            message.typ,
            message.version,
            payload,
        ))
    }

    fn encrypted_payload_len(&self, len: usize) -> usize {
        len + TAG_LEN + if self.sends_nonce { SENT_NONCE_LEN } else { 0 }
    }
}

impl<A: Cipher> MessageDecrypter for Tls12<A> {
    fn decrypt<'a>(
        &mut self,
        mut message: InboundOpaqueMessage<'a>,
        number: u64,
    ) -> Result<InboundPlainMessage<'a>, Error> {
        let (typ, version) = (message.typ, message.version);
        let (rest, tag) = message
            .payload
            .split_last_chunk_mut::<TAG_LEN>()
            .ok_or(Error::DecryptError)?;
        let (nonce, text) = if self.sends_nonce {
            let (sent, text) = rest
                .split_first_chunk_mut::<SENT_NONCE_LEN>()
                .ok_or(Error::DecryptError)?;
            // The part that is zero, combined with the part that was sent.
            (Nonce::new(&self.iv, u64::from_be_bytes(*sent)).0, text)
        } else {
            (Nonce::new(&self.iv, number).0, rest)
        };
        let aad = make_tls12_aad(number, typ, version, text.len());
        self.cipher.decrypt(nonce, &aad, text, *tag)?;
        if text.len() > LONGEST_MESSAGE {
            return Err(Error::PeerSentOversizedRecord);
        }
        let begin = if self.sends_nonce { SENT_NONCE_LEN } else { 0 };
        let end = begin + text.len();
        Ok(message.into_plain_message_range(begin..end))
    }
}

const BAD_SHARE: Error = Error::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare);

fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| GetRandomFailed)?;
    Ok(bytes)
}

#[derive(Debug)]
struct X25519;

struct ActiveX25519 {
    secret: x25519_dalek::StaticSecret,
    public: x25519_dalek::PublicKey,
}

impl ActiveX25519 {
    fn start() -> Result<Self, Error> {
        let secret = x25519_dalek::StaticSecret::from(random::<32>()?);
        Ok(Self {
            public: (&secret).into(),
            secret,
        })
    }

    fn secret(&self, share: &[u8]) -> Result<x25519_dalek::SharedSecret, Error> {
        let share = <[u8; 32]>::try_from(share).map_err(|_| BAD_SHARE)?;
        let secret = self.secret.diffie_hellman(&share.into());
        // Otherwise the other side chose a point that makes the secret zero for every key.
        if secret.was_contributory() {
            Ok(secret)
        } else {
            Err(BAD_SHARE)
        }
    }
}

impl SupportedKxGroup for X25519 {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        Ok(Box::new(ActiveX25519::start()?))
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519
    }
}

impl ActiveKeyExchange for ActiveX25519 {
    fn complete(self: Box<Self>, share: &[u8]) -> Result<SharedSecret, Error> {
        Ok(self.secret(share)?.as_bytes().as_slice().into())
    }

    fn pub_key(&self) -> &[u8] {
        self.public.as_bytes()
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519
    }
}

macro_rules! nist {
    ($name:ident, $active:ident, $curve:ident, $group:expr) => {
        #[derive(Debug)]
        struct $name;

        struct $active {
            secret: $curve::ecdh::EphemeralSecret,
            public: Box<[u8]>,
        }

        impl SupportedKxGroup for $name {
            fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
                use $curve::elliptic_curve::Generate as _;

                let secret =
                    $curve::ecdh::EphemeralSecret::try_generate().map_err(|_| GetRandomFailed)?;
                let public = secret.public_key().to_sec1_bytes();
                Ok(Box::new($active { secret, public }))
            }

            fn name(&self) -> NamedGroup {
                $group
            }
        }

        impl ActiveKeyExchange for $active {
            fn complete(self: Box<Self>, share: &[u8]) -> Result<SharedSecret, Error> {
                // TLS sends points in full, never shortened to one coordinate.
                if share.first() != Some(&4) {
                    return Err(BAD_SHARE);
                }
                let share = $curve::PublicKey::from_sec1_bytes(share).map_err(|_| BAD_SHARE)?;
                Ok(self
                    .secret
                    .diffie_hellman(&share)
                    .raw_secret_bytes()
                    .as_slice()
                    .into())
            }

            fn pub_key(&self) -> &[u8] {
                &self.public
            }

            fn group(&self) -> NamedGroup {
                $group
            }
        }
    };
}

nist!(P256, ActiveP256, p256, NamedGroup::secp256r1);
nist!(P384, ActiveP384, p384, NamedGroup::secp384r1);

/// X25519 together with ML-KEM, which is meant to hold against quantum computers. Both would have
/// to be broken.
#[derive(Debug)]
struct X25519MlKem768;

struct ActiveX25519MlKem768 {
    x25519: ActiveX25519,
    ml_kem: ml_kem_768::DecapsulationKey,
    /// The key for ML-KEM, then the one for X25519.
    public: Vec<u8>,
}

impl SupportedKxGroup for X25519MlKem768 {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        let x25519 = ActiveX25519::start()?;
        let ml_kem = ml_kem_768::DecapsulationKey::from_seed(random::<64>()?.into());
        let mut public = ml_kem.encapsulation_key().to_bytes().to_vec();
        public.extend(x25519.public.as_bytes());
        Ok(Box::new(ActiveX25519MlKem768 {
            x25519,
            ml_kem,
            public,
        }))
    }

    fn start_and_complete(&self, _: &[u8]) -> Result<CompletedKeyExchange, Error> {
        Err(Error::General("only for clients".into()))
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    fn usable_for_version(&self, version: ProtocolVersion) -> bool {
        version == ProtocolVersion::TLSv1_3
    }
}

impl ActiveKeyExchange for ActiveX25519MlKem768 {
    fn complete(self: Box<Self>, share: &[u8]) -> Result<SharedSecret, Error> {
        let (ml_kem, x25519) = share.split_last_chunk::<32>().ok_or(BAD_SHARE)?;
        let ml_kem = ml_kem_768::Ciphertext::try_from(ml_kem).map_err(|_| BAD_SHARE)?;
        let ml_kem = self.ml_kem.decapsulate(&ml_kem);
        let x25519 = self.x25519.secret(x25519)?;
        Ok([ml_kem.as_slice(), x25519.as_bytes()].concat().into())
    }

    fn hybrid_component(&self) -> Option<(NamedGroup, &[u8])> {
        Some((NamedGroup::X25519, self.x25519.pub_key()))
    }

    fn complete_hybrid_component(self: Box<Self>, share: &[u8]) -> Result<SharedSecret, Error> {
        Box::new(self.x25519).complete(share)
    }

    fn pub_key(&self) -> &[u8] {
        &self.public
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }
}
