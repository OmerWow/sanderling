use std::io::{Read as _, Write as _};
use std::sync::Arc;

use graviola::hashing::Sha256;
use graviola::signing::{ecdsa, rsa};
use rcgen::{CertificateParams, PublicKeyData, SignatureAlgorithm};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, alg_id};
use rustls::{
    ClientConfig, ClientConnection, Error, HandshakeKind, NamedGroup, ProtocolVersion,
    RootCertStore, ServerConfig, ServerConnection, SupportedCipherSuite,
};

use super::*;

/// The key of a server.
struct Key {
    algorithm: &'static SignatureAlgorithm,
    public: Vec<u8>,
    private: Vec<u8>,
    sign: Box<dyn Fn(&[u8]) -> Vec<u8>>,
}

impl PublicKeyData for Key {
    fn der_bytes(&self) -> &[u8] {
        &self.public
    }

    fn algorithm(&self) -> &'static SignatureAlgorithm {
        self.algorithm
    }
}

impl rcgen::SigningKey for Key {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, rcgen::Error> {
        Ok((self.sign)(message))
    }
}

fn ecdsa_key() -> Key {
    let key = ecdsa::SigningKey::<ecdsa::P256>::generate().unwrap();
    Key {
        algorithm: &rcgen::PKCS_ECDSA_P256_SHA256,
        public: key.private_key.public_key_uncompressed().to_vec(),
        private: key.to_pkcs8_der(&mut [0; 512]).unwrap().to_vec(),
        sign: Box::new(move |message| {
            key.sign_asn1::<Sha256>(&[message], &mut [0; 128])
                .unwrap()
                .to_vec()
        }),
    }
}

fn rsa_key() -> Key {
    let key = rsa::SigningKey::generate(rsa::KeySize::Rsa2048).unwrap();
    Key {
        algorithm: &rcgen::PKCS_RSA_SHA256,
        public: key
            .public_key()
            .to_pkcs1_der(&mut [0; 1024])
            .unwrap()
            .to_vec(),
        private: key.to_pkcs8_der(&mut [0; 4096]).unwrap().to_vec(),
        sign: Box::new(move |message| {
            key.sign_pkcs1_sha256(&mut [0; 256], message)
                .unwrap()
                .to_vec()
        }),
    }
}

/// A server on this computer that a client trusts.
struct Site {
    certificate: CertificateDer<'static>,
    private: Vec<u8>,
}

impl Site {
    fn new(key: &Key) -> Self {
        let mut params = CertificateParams::new(["localhost".into()]).unwrap();
        params.serial_number = Some(1.into());
        let certificate = params.self_signed(key).unwrap();
        Self {
            certificate: certificate.der().clone(),
            private: key.private.clone(),
        }
    }

    fn server(&self, provider: CryptoProvider) -> ServerConnection {
        let config = ServerConfig::builder_with_provider(provider.into())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![self.certificate.clone()],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.private.clone())),
            )
            .unwrap();
        ServerConnection::new(config.into()).unwrap()
    }

    fn client(&self, provider: CryptoProvider) -> ClientConnection {
        let mut roots = RootCertStore::empty();
        roots.add(self.certificate.clone()).unwrap();
        client(provider, roots)
    }
}

fn client(provider: CryptoProvider, roots: RootCertStore) -> ClientConnection {
    let config = ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    ClientConnection::new(config.into(), "localhost".try_into().unwrap()).unwrap()
}

/// Carries messages back and forth until neither side has one.
fn talk(client: &mut ClientConnection, server: &mut ServerConnection) -> Result<(), Error> {
    while client.wants_write() || server.wants_write() {
        let mut sent = Vec::new();
        while client.wants_write() {
            client.write_tls(&mut sent).unwrap();
        }
        let mut rest = sent.as_slice();
        while !rest.is_empty() {
            server.read_tls(&mut rest).unwrap();
            // The client has the better reason when it gives up.
            let _ = server.process_new_packets();
        }
        let mut sent = Vec::new();
        while server.wants_write() {
            server.write_tls(&mut sent).unwrap();
        }
        let mut rest = sent.as_slice();
        while !rest.is_empty() {
            client.read_tls(&mut rest).unwrap();
            client.process_new_packets()?;
        }
    }
    Ok(())
}

fn both() -> [(&'static str, CryptoProvider); 2] {
    [("graviola", graviola()), ("portable", portable::provider())]
}

fn only(
    mut provider: CryptoProvider,
    suite: SupportedCipherSuite,
    group: NamedGroup,
) -> CryptoProvider {
    provider.cipher_suites = vec![suite];
    provider.kx_groups.retain(|known| known.name() == group);
    provider
}

#[test]
fn every_combination() {
    let [ecdsa, rsa] = [ecdsa_key(), rsa_key()].map(|key| Site::new(&key));
    let messages = [1, 15, 16, 17, 1 << 14, (1 << 14) + 1].map(|len| vec![len as u8; len]);
    for (name, provider) in both() {
        for suite in &provider.cipher_suites {
            let suite_name = format!("{:?}", suite.suite());
            let site = if suite_name.contains("_RSA_") {
                &rsa
            } else {
                &ecdsa
            };
            for group in &provider.kx_groups {
                let version = suite.version().version;
                if !group.usable_for_version(version) {
                    continue;
                }
                let what = format!("{name}, {suite_name}, {:?}", group.name());
                let mut client = site.client(only(provider.clone(), *suite, group.name()));
                let mut server = site.server(graviola());
                talk(&mut client, &mut server).expect(&what);
                assert!(!client.is_handshaking(), "{what}");
                for message in &messages {
                    client.writer().write_all(message).unwrap();
                    server.writer().write_all(message).unwrap();
                    talk(&mut client, &mut server).expect(&what);
                    let mut received = vec![0; message.len()];
                    server.reader().read_exact(&mut received).unwrap();
                    assert!(received == *message, "{what}");
                    client.reader().read_exact(&mut received).unwrap();
                    assert!(received == *message, "{what}");
                }
            }
        }
    }
}

#[test]
fn changed_messages() {
    let [ecdsa, rsa] = [ecdsa_key(), rsa_key()].map(|key| Site::new(&key));
    for (name, provider) in both() {
        for suite in &provider.cipher_suites {
            let is_rsa = format!("{:?}", suite.suite()).contains("_RSA_");
            let site = if is_rsa { &rsa } else { &ecdsa };
            for from_end in [1, 17] {
                let mut client = site.client(only(provider.clone(), *suite, NamedGroup::X25519));
                let mut server = site.server(graviola());
                talk(&mut client, &mut server).unwrap();
                server.writer().write_all(b"a message").unwrap();
                let mut sent = Vec::new();
                server.write_tls(&mut sent).unwrap();
                let place = sent.len() - from_end;
                sent[place] ^= 1;
                client.read_tls(&mut sent.as_slice()).unwrap();
                let result = client.process_new_packets();
                assert!(
                    matches!(result, Err(Error::DecryptError)),
                    "{name}, {:?}: {result:?}",
                    suite.suite()
                );
            }
        }
    }
}

#[test]
fn strange_certificate() {
    let [site, other] = [ecdsa_key(), ecdsa_key()].map(|key| Site::new(&key));
    for (name, provider) in both() {
        let mut client = other.client(provider);
        let result = talk(&mut client, &mut site.server(graviola()));
        assert!(
            matches!(result, Err(Error::InvalidCertificate(_))),
            "{name}: {result:?}"
        );
    }
}

/// Servers without post-quantum keys must not have to ask for a key for X25519.
#[test]
fn round_trips() {
    let site = Site::new(&ecdsa_key());
    for (name, provider) in both() {
        for group in [NamedGroup::X25519MLKEM768, NamedGroup::X25519] {
            let mut client = site.client(provider.clone());
            let mut theirs = graviola();
            theirs.kx_groups.retain(|known| known.name() == group);
            talk(&mut client, &mut site.server(theirs)).unwrap();
            assert_eq!(
                client.handshake_kind(),
                Some(HandshakeKind::Full),
                "{name}, {group:?}"
            );
            assert_eq!(client.protocol_version(), Some(ProtocolVersion::TLSv1_3));
        }
    }
}

/// X25519 with a point that makes the secret zero, whatever the key.
#[test]
fn bad_shares() {
    for (name, provider) in both() {
        for group in &provider.kx_groups {
            for share in [
                vec![0; 32],
                Vec::new(),
                vec![4; 65],
                vec![4; 97],
                vec![0; 1088 + 32],
            ] {
                let what = format!("{name}, {:?}, {} bytes", group.name(), share.len());
                assert!(group.start().unwrap().complete(&share).is_err(), "{what}");
            }
        }
    }
}

#[test]
fn signatures_with_rsa() {
    let message = b"a message";
    let key = rsa_key();
    let signature = (key.sign)(message);
    for (name, provider) in both() {
        let known = provider.signature_verification_algorithms.all;
        let usual = known
            .iter()
            .find(|known| known.signature_alg_id() == alg_id::RSA_PKCS1_SHA256)
            .unwrap();
        // The certificates of a few servers leave out the NULL at the end.
        let without_field = known
            .iter()
            .find(|known| {
                known.signature_alg_id().as_ref() == &usual.signature_alg_id().as_ref()[..11]
            })
            .unwrap();
        for algorithm in [usual, without_field] {
            assert!(
                algorithm
                    .verify_signature(&key.public, message, &signature)
                    .is_ok(),
                "{name}"
            );
            assert!(
                algorithm
                    .verify_signature(&key.public, b"another", &signature)
                    .is_err(),
                "{name}"
            );
        }
    }
}
