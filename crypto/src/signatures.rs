//! Checking signatures of servers and certificates.

use ed25519_dalek::Verifier as _;
use p256::ecdsa::signature::hazmat::PrehashVerifier as _;
use rsa::pkcs1::DecodeRsaPublicKey as _;
use rsa::traits::PublicKeyParts as _;
use rsa::{Pkcs1v15Sign, Pss, PublicKey};
use rustls::SignatureScheme;
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::{
    AlgorithmIdentifier, InvalidSignature, SignatureVerificationAlgorithm, alg_id,
};
use sha2::{Digest, Sha256, Sha384, Sha512};

type Algorithm = &'static dyn SignatureVerificationAlgorithm;

pub static ALGORITHMS: WebPkiSupportedAlgorithms = WebPkiSupportedAlgorithms {
    all: &[
        P256_SHA256,
        P256_SHA384,
        P256_SHA512,
        P384_SHA256,
        P384_SHA384,
        P384_SHA512,
        ED25519,
        PSS_SHA256,
        PSS_SHA384,
        PSS_SHA512,
        PKCS1_SHA256,
        PKCS1_SHA384,
        PKCS1_SHA512,
    ],
    // With TLS 1.2 a scheme does not say which curve the key is on. With TLS 1.3 only the first
    // of each counts.
    mapping: &[
        (
            SignatureScheme::ECDSA_NISTP256_SHA256,
            &[P256_SHA256, P384_SHA256],
        ),
        (
            SignatureScheme::ECDSA_NISTP384_SHA384,
            &[P384_SHA384, P256_SHA384],
        ),
        (SignatureScheme::ED25519, &[ED25519]),
        (SignatureScheme::RSA_PSS_SHA512, &[PSS_SHA512]),
        (SignatureScheme::RSA_PSS_SHA384, &[PSS_SHA384]),
        (SignatureScheme::RSA_PSS_SHA256, &[PSS_SHA256]),
        (SignatureScheme::RSA_PKCS1_SHA512, &[PKCS1_SHA512]),
        (SignatureScheme::RSA_PKCS1_SHA384, &[PKCS1_SHA384]),
        (SignatureScheme::RSA_PKCS1_SHA256, &[PKCS1_SHA256]),
    ],
};

/// Adds what few servers use and Graviola does not have: the curve P-521, and RSA certificates
/// that leave out a field which should be there.
///
/// The result lives as long as the program, so call this once.
pub fn with_rare_ones(algorithms: WebPkiSupportedAlgorithms) -> WebPkiSupportedAlgorithms {
    let mut all = algorithms.all.to_vec();
    all.extend([P521_SHA256, P521_SHA384, P521_SHA512]);
    for (id, usual) in [
        (WITHOUT_FIELD_SHA256, alg_id::RSA_PKCS1_SHA256),
        (WITHOUT_FIELD_SHA384, alg_id::RSA_PKCS1_SHA384),
        (WITHOUT_FIELD_SHA512, alg_id::RSA_PKCS1_SHA512),
    ] {
        let of = algorithms
            .all
            .iter()
            .find(|of| of.signature_alg_id() == usual);
        all.extend(of.map(|of| &*Box::leak(Box::new(WithoutField { id, of: *of })) as Algorithm));
    }
    let mut mapping = algorithms.mapping.to_vec();
    mapping.push((SignatureScheme::ECDSA_NISTP521_SHA512, &[P521_SHA512]));
    WebPkiSupportedAlgorithms {
        all: all.leak(),
        mapping: mapping.leak(),
    }
}

/// The identifiers of RSA with PKCS #1 padding, without the NULL that belongs at the end.
const WITHOUT_FIELD_SHA256: AlgorithmIdentifier =
    AlgorithmIdentifier::from_slice(b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x0b");
const WITHOUT_FIELD_SHA384: AlgorithmIdentifier =
    AlgorithmIdentifier::from_slice(b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x0c");
const WITHOUT_FIELD_SHA512: AlgorithmIdentifier =
    AlgorithmIdentifier::from_slice(b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x0d");

#[derive(Debug)]
struct WithoutField {
    id: AlgorithmIdentifier,
    of: Algorithm,
}

impl SignatureVerificationAlgorithm for WithoutField {
    fn verify_signature(
        &self,
        key: &[u8],
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), InvalidSignature> {
        self.of.verify_signature(key, message, signature)
    }

    fn public_key_alg_id(&self) -> AlgorithmIdentifier {
        self.of.public_key_alg_id()
    }

    fn signature_alg_id(&self) -> AlgorithmIdentifier {
        self.id
    }
}

#[derive(Debug)]
struct Check {
    key: AlgorithmIdentifier,
    signature: AlgorithmIdentifier,
    /// Takes the key, the message and the signature. `None` if the signature is wrong.
    check: fn(&[u8], &[u8], &[u8]) -> Option<()>,
}

impl SignatureVerificationAlgorithm for Check {
    fn verify_signature(
        &self,
        key: &[u8],
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), InvalidSignature> {
        (self.check)(key, message, signature).ok_or(InvalidSignature)
    }

    fn public_key_alg_id(&self) -> AlgorithmIdentifier {
        self.key
    }

    fn signature_alg_id(&self) -> AlgorithmIdentifier {
        self.signature
    }
}

macro_rules! ecdsa {
    ($name:ident, $curve:ident, $key:ident, $signature:ident, $hash:ty, $shortest:literal) => {
        const $name: Algorithm = &Check {
            key: alg_id::$key,
            signature: alg_id::$signature,
            check: |key, message, signature| {
                // Certificates hold points in full, never shortened to one coordinate.
                if key.first() != Some(&4) {
                    return None;
                }
                let key = $curve::ecdsa::VerifyingKey::from_sec1_bytes(key).ok()?;
                let signature = $curve::ecdsa::Signature::from_der(signature).ok()?;
                key.verify_prehash(&widen(&<$hash>::digest(message), $shortest), &signature)
                    .ok()
            },
        };
    };
}

/// The library refuses a hash that is shorter than half of the curve's numbers, and takes only the
/// first bytes of one that is longer. Zeros in front leave the number that it stands for as it is.
fn widen(hash: &[u8], to: usize) -> Vec<u8> {
    let mut wide = vec![0; to.saturating_sub(hash.len())];
    wide.extend(hash);
    wide
}

ecdsa!(P256_SHA256, p256, ECDSA_P256, ECDSA_SHA256, Sha256, 16);
ecdsa!(P256_SHA384, p256, ECDSA_P256, ECDSA_SHA384, Sha384, 16);
ecdsa!(P256_SHA512, p256, ECDSA_P256, ECDSA_SHA512, Sha512, 16);
ecdsa!(P384_SHA256, p384, ECDSA_P384, ECDSA_SHA256, Sha256, 24);
ecdsa!(P384_SHA384, p384, ECDSA_P384, ECDSA_SHA384, Sha384, 24);
ecdsa!(P384_SHA512, p384, ECDSA_P384, ECDSA_SHA512, Sha512, 24);
ecdsa!(P521_SHA256, p521, ECDSA_P521, ECDSA_SHA256, Sha256, 33);
ecdsa!(P521_SHA384, p521, ECDSA_P521, ECDSA_SHA384, Sha384, 33);
ecdsa!(P521_SHA512, p521, ECDSA_P521, ECDSA_SHA512, Sha512, 33);

const ED25519: Algorithm = &Check {
    key: alg_id::ED25519,
    signature: alg_id::ED25519,
    check: |key, message, signature| {
        let key = ed25519_dalek::VerifyingKey::from_bytes(key.try_into().ok()?).ok()?;
        let signature = ed25519_dalek::Signature::from_slice(signature).ok()?;
        key.verify(message, &signature).ok()
    },
};

/// Shorter keys can be broken, and nobody gives out certificates for them any more.
const SHORTEST_RSA_KEY: u32 = 2048;

fn rsa_key(key: &[u8]) -> Option<PublicKey> {
    let key = PublicKey::from_pkcs1_der(key).ok()?;
    (key.n().bit_width() >= SHORTEST_RSA_KEY).then_some(key)
}

macro_rules! rsa {
    ($name:ident, $signature:ident, $hash:ty, $padding:expr) => {
        const $name: Algorithm = &Check {
            key: alg_id::RSA_ENCRYPTION,
            signature: alg_id::$signature,
            check: |key, message, signature| {
                rsa_key(key)?
                    .verify($padding, &<$hash>::digest(message), signature)
                    .ok()
            },
        };
    };
}

rsa!(
    PKCS1_SHA256,
    RSA_PKCS1_SHA256,
    Sha256,
    Pkcs1v15Sign::new::<Sha256>()
);
rsa!(
    PKCS1_SHA384,
    RSA_PKCS1_SHA384,
    Sha384,
    Pkcs1v15Sign::new::<Sha384>()
);
rsa!(
    PKCS1_SHA512,
    RSA_PKCS1_SHA512,
    Sha512,
    Pkcs1v15Sign::new::<Sha512>()
);
rsa!(PSS_SHA256, RSA_PSS_SHA256, Sha256, Pss::<Sha256>::new());
rsa!(PSS_SHA384, RSA_PSS_SHA384, Sha384, Pss::<Sha384>::new());
rsa!(PSS_SHA512, RSA_PSS_SHA512, Sha512, Pss::<Sha512>::new());
