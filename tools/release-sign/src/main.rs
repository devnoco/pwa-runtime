//! Release zip signing tool. Not shipped.
//!
//! ```text
//! release-sign keygen <public-key-out>   creates the secret key in the user folder and writes the public key as a Rust array
//! release-sign sign <file>               writes <file>.sig (base64)
//! release-sign verify <file>             checks <file>.sig the way installed runtimes do
//! ```
//!
//! Secret key: `%USERPROFILE%\.pwa-runtime-release\signing.key` (override with `PWA_RUNTIME_SIGNING_KEY`)
//!
//! Signing and verifying use the public key compiled into the runtime, so a release signed with any
//! other key fails here instead of being rejected later by every installed runtime.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// The public key installed runtimes trust (the same file self-update compiles in).
const TRUSTED_PUBLIC_KEY: [u8; 32] =
    include!("../../../crates/installer/src/release_public_key.in");

fn key_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("PWA_RUNTIME_SIGNING_KEY") {
        return Ok(PathBuf::from(path));
    }
    let home = std::env::var_os("USERPROFILE").context("USERPROFILE is not set")?;
    Ok(PathBuf::from(home)
        .join(".pwa-runtime-release")
        .join("signing.key"))
}

fn load_key() -> Result<SigningKey> {
    let path = key_path()?;
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let bytes: [u8; 32] = STANDARD
        .decode(text.trim())?
        .try_into()
        .map_err(|_| anyhow::anyhow!("signing key must be 32 bytes"))?;
    Ok(SigningKey::from_bytes(&bytes))
}

fn keygen(public_out: &str) -> Result<()> {
    let path = key_path()?;
    if path.exists() {
        bail!("{} already exists; refusing to overwrite", path.display());
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| anyhow::anyhow!("random: {e}"))?;
    let key = SigningKey::from_bytes(&seed);
    std::fs::create_dir_all(path.parent().context("key dir")?)?;
    std::fs::write(&path, STANDARD.encode(seed))?;
    let public = key.verifying_key().to_bytes();
    let array = public
        .iter()
        .map(|b| format!("0x{b:02x}"))
        .collect::<Vec<_>>()
        .join(", ");
    std::fs::write(public_out, format!("[{array}]\n"))?;
    println!("private key: {}", path.display());
    println!("public key:  {public_out}");
    println!("Back up the private key. Without it, installed runtimes can't accept new releases.");
    Ok(())
}

/// Signs `data`, refusing a key that does not match `trusted`. Returns the base64 signature.
fn sign_bytes(key: &SigningKey, data: &[u8], trusted: &[u8; 32]) -> Result<String> {
    if key.verifying_key().as_bytes() != trusted {
        bail!(
            "this signing key does not match crates/installer/src/release_public_key.in; \
             installed runtimes would reject the release"
        );
    }
    let encoded = STANDARD.encode(key.sign(data).to_bytes());
    verify_bytes(data, &encoded, trusted)?;
    Ok(encoded)
}

/// Same check as the runtime's self-update: strict ed25519 over the exact bytes.
fn verify_bytes(data: &[u8], sig_text: &str, trusted: &[u8; 32]) -> Result<()> {
    let raw = STANDARD
        .decode(sig_text.trim())
        .context("signature is not base64")?;
    let signature = Signature::from_slice(&raw).context("bad signature length")?;
    VerifyingKey::from_bytes(trusted)?
        .verify_strict(data, &signature)
        .context("signature does not verify against the trusted public key")?;
    Ok(())
}

fn sign(file: &str) -> Result<()> {
    let data = std::fs::read(file).with_context(|| format!("read {file}"))?;
    let encoded = sign_bytes(&load_key()?, &data, &TRUSTED_PUBLIC_KEY)?;
    let out = format!("{file}.sig");
    std::fs::write(&out, encoded)?;
    println!("{out}");
    Ok(())
}

fn verify(file: &str) -> Result<()> {
    let data = std::fs::read(file).with_context(|| format!("read {file}"))?;
    let sig_path = format!("{file}.sig");
    let sig = std::fs::read_to_string(&sig_path).with_context(|| format!("read {sig_path}"))?;
    verify_bytes(&data, &sig, &TRUSTED_PUBLIC_KEY)?;
    println!("ok: {sig_path}");
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["keygen", out] => keygen(out),
        ["sign", file] => sign(file),
        ["verify", file] => verify(file),
        _ => bail!(
            "usage: release-sign keygen <public-key-out> | release-sign sign <file> | release-sign verify <file>"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_only_with_the_trusted_key() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let trusted = key.verifying_key().to_bytes();
        let sig = sign_bytes(&key, b"release.zip", &trusted).unwrap();
        verify_bytes(b"release.zip", &sig, &trusted).unwrap();
        assert!(verify_bytes(b"tampered.zip", &sig, &trusted).is_err());

        let other = SigningKey::from_bytes(&[9u8; 32]);
        assert!(
            sign_bytes(&other, b"release.zip", &trusted).is_err(),
            "a key the runtime does not trust must be refused"
        );
        let foreign = STANDARD.encode(other.sign(b"release.zip").to_bytes());
        assert!(verify_bytes(b"release.zip", &foreign, &trusted).is_err());
    }

    #[test]
    fn trusts_the_key_compiled_into_the_runtime() {
        let embedded = include_str!("../../../crates/installer/src/release_public_key.in");
        let parsed: Vec<u8> = embedded
            .trim()
            .trim_matches(['[', ']'])
            .split(',')
            .map(|b| u8::from_str_radix(b.trim().trim_start_matches("0x"), 16).unwrap())
            .collect();
        assert_eq!(parsed, TRUSTED_PUBLIC_KEY);
    }
}
