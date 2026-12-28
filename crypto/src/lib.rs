//! What `rustls` needs for secure connections, without C code.
//!
//! There are two sets of algorithms:
//!
//! - Graviola, for processors that have what it needs, which most sold since 2015 do. Its inner
//!   loops are assembly inside of Rust code, most of it from s2n-bignum, where every routine is
//!   proven to compute the right thing. It is young, and nobody has audited the whole.
//! - [`portable`], for all others. It is Rust almost throughout, and slower.

mod files;
mod portable;
mod signatures;

use std::sync::LazyLock;

use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls_graviola::kx;

pub use files::FileSignature;

pub fn provider() -> CryptoProvider {
    if has_what_graviola_needs() {
        graviola()
    } else {
        portable::provider()
    }
}

/// Only for comparisons.
#[cfg(feature = "compare")]
pub fn portable() -> CryptoProvider {
    portable::provider()
}

pub fn graviola() -> CryptoProvider {
    static ALGORITHMS: LazyLock<WebPkiSupportedAlgorithms> = LazyLock::new(|| {
        signatures::with_rare_ones(
            rustls_graviola::default_provider().signature_verification_algorithms,
        )
    });
    CryptoProvider {
        signature_verification_algorithms: *ALGORITHMS,
        // The first message to a server carries keys for the first two. Most servers that do not
        // know the first want X25519, and have to ask for it if it is not there, which takes a
        // round trip. `rustls` itself puts P-384 before it.
        kx_groups: vec![kx::X25519MLKEM768, &kx::X25519, &kx::P256, &kx::P384],
        ..rustls_graviola::default_provider()
    }
}

/// Graviola ends the program on a processor without these.
#[cfg(target_arch = "x86_64")]
fn has_what_graviola_needs() -> bool {
    is_x86_feature_detected!("adx")
        && is_x86_feature_detected!("aes")
        && is_x86_feature_detected!("avx")
        && is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("bmi1")
        && is_x86_feature_detected!("bmi2")
        && is_x86_feature_detected!("pclmulqdq")
        && is_x86_feature_detected!("ssse3")
}

/// Graviola ends the program on a processor without these.
#[cfg(target_arch = "aarch64")]
fn has_what_graviola_needs() -> bool {
    use std::arch::is_aarch64_feature_detected;

    is_aarch64_feature_detected!("aes")
        && is_aarch64_feature_detected!("neon")
        && is_aarch64_feature_detected!("pmull")
        && is_aarch64_feature_detected!("sha2")
}

#[cfg(test)]
mod tests;
