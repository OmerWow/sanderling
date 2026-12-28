//! Signatures of files, such as packed extensions.

use p256::ecdsa::signature::hazmat::PrehashVerifier;
use p256::pkcs8::DecodePublicKey;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileSignature {
    /// PKCS #1 version 1.5.
    Rsa,
    /// With the curve P-256, and the signature in ASN.1.
    Ecdsa,
}

impl FileSignature {
    /// Whether this is the signature of the SHA-256 hash of all parts, one after the other. `key`
    /// is a `SubjectPublicKeyInfo`.
    pub fn is_valid(self, key: &[u8], parts: &[&[u8]], signature: &[u8]) -> bool {
        let mut hash = Sha256::new();
        for part in parts {
            hash.update(part);
        }
        let hash = hash.finalize();
        match self {
            Self::Rsa => rsa::RsaPublicKey::from_public_key_der(key).is_ok_and(|key| {
                let key = rsa::pkcs1v15::VerifyingKey::<Sha256>::new(key);
                rsa::pkcs1v15::Signature::try_from(signature)
                    .is_ok_and(|signature| key.verify_prehash(&hash, &signature).is_ok())
            }),
            Self::Ecdsa => p256::ecdsa::VerifyingKey::from_public_key_der(key).is_ok_and(|key| {
                p256::ecdsa::Signature::from_der(signature)
                    .is_ok_and(|signature| key.verify_prehash(&hash, &signature).is_ok())
            }),
        }
    }
}
