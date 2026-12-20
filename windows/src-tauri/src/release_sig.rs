//! Ed25519 signature verification for MoonBrowser release manifests (`SHA256SUMS.txt`).
//!
//! Releases are signed offline with a dedicated Ed25519 release-signing key kept outside the
//! repository. The updater fetches `SHA256SUMS.txt.sig` alongside `SHA256SUMS.txt` and refuses
//! to trust any hash in the manifest unless the signature verifies against the embedded public
//! key below (fail closed).

use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};

/// Embedded Ed25519 release-signing public key (32 raw bytes).
pub const RELEASE_PUBLIC_KEY: [u8; 32] = [
    0x3b, 0x63, 0x5f, 0xb3, 0x91, 0x71, 0x4b, 0x1f,
    0xd6, 0x20, 0x96, 0x8d, 0x1f, 0x63, 0xc7, 0x42,
    0x84, 0xc6, 0x05, 0x89, 0x91, 0xf4, 0x76, 0x45,
    0xc6, 0x4c, 0xee, 0x29, 0x45, 0xdd, 0x7a, 0xa9,
];

/// Lowercase SHA-256 fingerprint of `RELEASE_PUBLIC_KEY` for independent verification.
pub const RELEASE_PUBLIC_KEY_SHA256: &str =
    "bbb4af0b2ca8d3403f78407a9b20294c5fd64bf9c020f29fa0cc5ff984976e99";

/// Decode a detached signature file: accepts either raw 64 bytes or standard Base64 (trimmed).
fn decode_signature(sig_bytes: &[u8]) -> Result<[u8; 64], String> {
    if sig_bytes.is_empty() {
        return Err("Release signature is empty.".to_string());
    }
    if sig_bytes.len() == 64 {
        let mut raw = [0u8; 64];
        raw.copy_from_slice(sig_bytes);
        return Ok(raw);
    }
    let text = std::str::from_utf8(sig_bytes)
        .map_err(|_| "Release signature is not valid UTF-8 Base64.".to_string())?
        .trim();
    if text.is_empty() {
        return Err("Release signature is empty.".to_string());
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(text)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(text))
        .map_err(|_| "Release signature is malformed Base64.".to_string())?;
    if decoded.len() != 64 {
        return Err(format!(
            "Release signature has invalid length ({} bytes, expected 64).",
            decoded.len()
        ));
    }
    let mut raw = [0u8; 64];
    raw.copy_from_slice(&decoded);
    Ok(raw)
}

/// Verify `manifest_bytes` against `sig_bytes` using an explicit 32-byte Ed25519 public key.
pub fn verify_manifest_signature_with_key(
    manifest_bytes: &[u8],
    sig_bytes: &[u8],
    public_key: &[u8; 32],
) -> Result<(), String> {
    if manifest_bytes.is_empty() {
        return Err("Release manifest is empty.".to_string());
    }
    let raw_sig = decode_signature(sig_bytes)?;
    let vk = VerifyingKey::from_bytes(public_key)
        .map_err(|_| "Embedded release public key is invalid.".to_string())?;
    let sig = Signature::from_bytes(&raw_sig);
    vk.verify_strict(manifest_bytes, &sig)
        .map_err(|_| "Release manifest signature verification failed.".to_string())
}

/// Verify `SHA256SUMS.txt` bytes against `SHA256SUMS.txt.sig` using the embedded public key.
pub fn verify_manifest_signature(manifest_bytes: &[u8], sig_bytes: &[u8]) -> Result<(), String> {
    verify_manifest_signature_with_key(manifest_bytes, sig_bytes, &RELEASE_PUBLIC_KEY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    // RFC 8032 Section 7.1 TEST 2 (message = 0x72)
    const RFC8032_PUB: [u8; 32] = [
        0x3d, 0x40, 0x17, 0xc3, 0xe8, 0x43, 0x89, 0x5a,
        0x92, 0xb7, 0x0a, 0xa7, 0x4d, 0x1b, 0x7e, 0xbc,
        0x9c, 0x98, 0x2c, 0xcf, 0x2e, 0xc4, 0x96, 0x8c,
        0xc0, 0xcd, 0x55, 0xf1, 0x2a, 0xf4, 0x66, 0x0c,
    ];
    const RFC8032_MSG: &[u8] = &[0x72];
    const RFC8032_SIG: [u8; 64] = [
        0x92, 0xa0, 0x09, 0xa9, 0xf0, 0xd4, 0xca, 0xb8,
        0x72, 0x0e, 0x82, 0x0b, 0x5f, 0x64, 0x25, 0x40,
        0xa2, 0xb2, 0x7b, 0x54, 0x16, 0x50, 0x3f, 0x8f,
        0xb3, 0x76, 0x22, 0x23, 0xeb, 0xdb, 0x69, 0xda,
        0x08, 0x5a, 0xc1, 0xe4, 0x3e, 0x15, 0x99, 0x6e,
        0x45, 0x8f, 0x36, 0x13, 0xd0, 0xf1, 0x1d, 0x8c,
        0x38, 0x7b, 0x2e, 0xae, 0xb4, 0x30, 0x2a, 0xee,
        0xb0, 0x0d, 0x29, 0x16, 0x12, 0xbb, 0x0c, 0x00,
    ];

    #[test]
    fn embedded_public_key_matches_documented_fingerprint() {
        let mut h = Sha256::new();
        h.update(RELEASE_PUBLIC_KEY);
        let fp: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(fp, RELEASE_PUBLIC_KEY_SHA256);
        assert!(VerifyingKey::from_bytes(&RELEASE_PUBLIC_KEY).is_ok());
    }

    #[test]
    fn valid_signature_passes_raw_and_base64() {
        assert!(verify_manifest_signature_with_key(RFC8032_MSG, &RFC8032_SIG, &RFC8032_PUB).is_ok());
        let b64 = format!(
            "{}\n",
            base64::engine::general_purpose::STANDARD.encode(RFC8032_SIG)
        );
        assert!(verify_manifest_signature_with_key(RFC8032_MSG, b64.as_bytes(), &RFC8032_PUB).is_ok());
    }

    #[test]
    fn tampered_manifest_fails_closed() {
        let tampered = b"s"; // 0x73 instead of 0x72
        assert!(verify_manifest_signature_with_key(tampered, &RFC8032_SIG, &RFC8032_PUB).is_err());
    }

    #[test]
    fn wrong_key_fails_closed() {
        assert!(verify_manifest_signature(RFC8032_MSG, &RFC8032_SIG).is_err());
    }

    #[test]
    fn malformed_or_missing_signature_fails_closed() {
        assert!(verify_manifest_signature_with_key(RFC8032_MSG, b"", &RFC8032_PUB).is_err());
        assert!(verify_manifest_signature_with_key(RFC8032_MSG, b"   \n", &RFC8032_PUB).is_err());
        assert!(verify_manifest_signature_with_key(RFC8032_MSG, b"not-valid-base64!!!", &RFC8032_PUB).is_err());
        assert!(verify_manifest_signature_with_key(RFC8032_MSG, &RFC8032_SIG[..32], &RFC8032_PUB).is_err());
        assert!(verify_manifest_signature_with_key(b"", &RFC8032_SIG, &RFC8032_PUB).is_err());
    }
}
