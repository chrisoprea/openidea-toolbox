//! Streaming downloads and integrity verification (minisign `.sig`, `SHA256SUMS`).

use std::path::Path;

use futures::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::error::{AppError, AppResult};

/// Downloads `url` to `dest`, reporting `(downloaded, total)` at most every 256 KiB.
pub async fn to_file(client: &reqwest::Client, url: &str, dest: &Path, mut progress: impl FnMut(u64, Option<u64>)) -> AppResult<()> {
    let res = client.get(url).send().await?.error_for_status()?;
    let total = res.content_length();
    let tmp = dest.with_extension("part");
    let mut file = tokio::fs::File::create(&tmp).await?;
    let mut stream = res.bytes_stream();
    let (mut done, mut last) = (0u64, 0u64);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        file.write_all(&chunk).await?;
        done += chunk.len() as u64;
        if done - last >= 256 * 1024 {
            last = done;
            progress(done, total);
        }
    }
    file.flush().await?;
    drop(file);
    progress(done, total);
    tokio::fs::rename(&tmp, dest).await?;
    Ok(())
}

pub async fn text(client: &reqwest::Client, url: &str) -> AppResult<String> {
    Ok(client.get(url).send().await?.error_for_status()?.text().await?)
}

fn integrity(msg: &str) -> AppError {
    AppError::update(format!("Integrity check failed: {msg}"))
}

/// Verifies a Tauri updater signature: both the public key and the `.sig` file are base64 of the
/// minisign text format.
pub fn verify_minisign(pubkey_b64: &str, signature_b64: &str, data: &[u8]) -> AppResult<()> {
    use base64_lite::decode;
    let key_text = decode(pubkey_b64.trim()).ok_or_else(|| integrity("invalid public key"))?;
    let sig_text = decode(signature_b64.trim()).ok_or_else(|| integrity("invalid signature encoding"))?;
    let pk = minisign_verify::PublicKey::decode(&key_text).map_err(|_| integrity("invalid public key"))?;
    let sig = minisign_verify::Signature::decode(&sig_text).map_err(|_| integrity("invalid signature"))?;
    pk.verify(data, &sig, false).map_err(|_| integrity("signature does not match"))
}

/// Checks `file_name`'s digest against a `sha256sum`-style list (`<hex>  <name>`).
pub fn verify_sha256(sums: &str, file_name: &str, data: &[u8]) -> AppResult<()> {
    let expected = sums
        .lines()
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            Some((parts.next()?, parts.next()?.trim_start_matches('*')))
        })
        .find(|(_, name)| *name == file_name)
        .map(|(hash, _)| hash.to_lowercase())
        .ok_or_else(|| integrity("file is not listed in the checksum list"))?;
    let actual = hex::encode(Sha256::digest(data));
    if actual == expected {
        Ok(())
    } else {
        Err(integrity("checksum does not match"))
    }
}

/// Minimal standard base64 decoder into UTF-8 text (avoids another dependency).
mod base64_lite {
    pub fn decode(input: &str) -> Option<String> {
        fn val(c: u8) -> Option<u32> {
            Some(match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            } as u32)
        }
        let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=').collect();
        let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
        for chunk in bytes.chunks(4) {
            let mut acc = 0u32;
            for (i, b) in chunk.iter().enumerate() {
                acc |= val(*b)? << (18 - 6 * i);
            }
            let n = chunk.len();
            if n < 2 {
                return None;
            }
            out.push((acc >> 16) as u8);
            if n > 2 {
                out.push((acc >> 8) as u8);
            }
            if n > 3 {
                out.push(acc as u8);
            }
        }
        String::from_utf8(out).ok()
    }

    #[cfg(test)]
    pub fn encode(input: &[u8]) -> String {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in input.chunks(3) {
            let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                if i <= c.len() {
                    s.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        for s in ["", "a", "ab", "abc", "untrusted comment: x\nRWQ"] {
            assert_eq!(base64_lite::decode(&base64_lite::encode(s.as_bytes())).as_deref(), Some(s));
        }
    }

    #[test]
    fn decodes_openidea_public_key() {
        let key = match &crate::integrations::descriptor("openidea")
            .unwrap()
            .platform_spec(crate::integrations::Os::Windows)
            .unwrap()
            .installer
            .as_ref()
            .unwrap()
            .verify
        {
            crate::integrations::Verify::Minisign(k) => k.clone(),
            other => panic!("unexpected {other:?}"),
        };
        let text = base64_lite::decode(&key).unwrap();
        assert!(text.starts_with("untrusted comment: minisign public key"));
        assert!(minisign_verify::PublicKey::decode(&text).is_ok());
    }

    #[test]
    fn minisign_roundtrip_and_tamper() {
        let kp = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let data = b"installer bytes";
        let sig = minisign::sign(Some(&kp.pk), &kp.sk, std::io::Cursor::new(&data[..]), None, None).unwrap();
        let pk_b64 = base64_lite::encode(kp.pk.to_box().unwrap().to_string().as_bytes());
        let sig_b64 = base64_lite::encode(sig.to_string().as_bytes());
        verify_minisign(&pk_b64, &sig_b64, data).unwrap();
        assert!(verify_minisign(&pk_b64, &sig_b64, b"tampered").is_err());
    }

    #[test]
    fn sha256_list() {
        let data = b"hello";
        let sums = format!("{}  CrabCraft-1.0.0-setup.exe\nabc  other.zip\n", hex::encode(Sha256::digest(data)));
        verify_sha256(&sums, "CrabCraft-1.0.0-setup.exe", data).unwrap();
        assert!(verify_sha256(&sums, "CrabCraft-1.0.0-setup.exe", b"x").is_err());
        assert!(verify_sha256(&sums, "missing.exe", data).is_err());
    }
}
