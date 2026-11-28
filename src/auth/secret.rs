//! Random secrets (session cookies, API tokens) and their stored hashes.

use sha2::{Digest, Sha256};

/// 256 random bits, hex encoded, with a prefix.
pub fn generate(prefix: &str) -> String {
    let mut bytes = [0u8; 32];
    rand::fill(&mut bytes);
    format!("{prefix}{}", hex::encode(bytes))
}

/// Secrets are high-entropy, so a plain SHA-256 is enough to store them.
pub fn hash(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}
