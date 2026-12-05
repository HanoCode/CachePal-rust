//! AES-256-GCM 分块加密的会话同步密文格式。
//! 头部 magic 8 字节 + 盐 16 字节；PBKDF2-SHA256 600000 轮派生密钥。

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read as _;

pub const MAGIC: &[u8; 8] = b"CPSYNC1\x01";
pub const CHUNK_SIZE: usize = 4 << 20;
pub const ITERATIONS: u32 = 600_000;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 12;
pub const KEY_LEN: usize = 32;
pub const HEADER_LEN: usize = 8 + SALT_LEN;

pub const ERR_WRONG_PASSPHRASE: &str = "wrong passphrase or corrupted data";

pub fn derive_key_ok(passphrase: &str, salt: &[u8]) -> [u8; KEY_LEN] {
    let mut k = [0u8; KEY_LEN];
    pbkdf2::pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), salt, ITERATIONS, &mut k);
    k
}

/// 分块序号编码为 AAD，阻止分块重排、删除或复制。
fn chunk_aad(idx: u64) -> [u8; 8] {
    idx.to_be_bytes()
}

fn random_bytes(n: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut buf = vec![0u8; n];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(buf)
}

/// 把内容流式分块加密写入 out。
pub fn encrypt(
    out: &mut dyn std::io::Write,
    input: &mut dyn std::io::Read,
    passphrase: &str,
) -> Result<(), String> {
    let salt = random_bytes(SALT_LEN).map_err(|e| e.to_string())?;
    out.write_all(MAGIC).map_err(|e| e.to_string())?;
    out.write_all(&salt).map_err(|e| e.to_string())?;
    let key = derive_key_ok(passphrase, &salt);
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key));
    let mut idx: u64 = 0;
    loop {
        let mut chunk = vec![0u8; CHUNK_SIZE];
        let mut filled = 0usize;
        loop {
            let n = input
                .read(&mut chunk[filled..])
                .map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            filled += n;
            if filled == CHUNK_SIZE {
                break;
            }
        }
        if filled == 0 && idx > 0 {
            break;
        }
        chunk.truncate(filled);
        let nonce_bytes = random_bytes(NONCE_LEN).map_err(|e| e.to_string())?;
        let ct = cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &chunk,
                    aad: &chunk_aad(idx),
                },
            )
            .map_err(|_| ERR_WRONG_PASSPHRASE.to_string())?;
        out.write_all(&nonce_bytes).map_err(|e| e.to_string())?;
        out.write_all(&ct).map_err(|e| e.to_string())?;
        idx += 1;
        if filled < CHUNK_SIZE {
            break;
        }
    }
    Ok(())
}

/// 解密整个密文流；首块认证失败视为口令错误或数据损坏。
pub fn decrypt(input: &mut dyn std::io::Read, passphrase: &str) -> Result<Vec<u8>, String> {
    let mut header = [0u8; HEADER_LEN];
    input
        .read_exact(&mut header)
        .map_err(|_| ERR_WRONG_PASSPHRASE.to_string())?;
    if &header[..8] != MAGIC {
        return Err("not a CachePal session pack".into());
    }
    let salt = &header[8..];
    let key = derive_key_ok(passphrase, salt);
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key));
    let mut out = Vec::new();
    let mut idx: u64 = 0;
    loop {
        let mut nonce = [0u8; NONCE_LEN];
        match input.read_exact(&mut nonce) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.to_string()),
        }
        // 单个密文分块最长 = nonce + chunkSize + GCM 标签(16)。
        let mut ct = Vec::new();
        let mut limited = input.take((CHUNK_SIZE + 16) as u64);
        limited.read_to_end(&mut ct).map_err(|e| e.to_string())?;
        if ct.is_empty() {
            break;
        }
        let plain = cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &ct,
                    aad: &chunk_aad(idx),
                },
            )
            .map_err(|_| ERR_WRONG_PASSPHRASE.to_string())?;
        out.extend_from_slice(&plain);
        idx += 1;
    }
    if idx == 0 {
        return Err(ERR_WRONG_PASSPHRASE.into());
    }
    Ok(out)
}

/// 明文 tar.gz 的校验和（manifest 用）。
pub fn checksum(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfig {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    pub target: String,
    pub passphrase: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_decrypt_round_trip() {
        let plain = b"hello world".repeat(100_000);
        let mut ct = Vec::new();
        encrypt(&mut ct, &mut plain.as_slice(), "pass-1").unwrap();
        let back = decrypt(&mut ct.as_slice(), "pass-1").unwrap();
        assert_eq!(back, plain);
    }

    #[test]
    fn wrong_passphrase_fails_on_first_chunk() {
        let mut ct = Vec::new();
        encrypt(&mut ct, &mut b"secret".as_slice(), "right").unwrap();
        let err = decrypt(&mut ct.as_slice(), "wrong").unwrap_err();
        assert_eq!(err, ERR_WRONG_PASSPHRASE);
    }

    #[test]
    fn tampered_chunk_rejected() {
        let mut ct = Vec::new();
        encrypt(&mut ct, &mut b"secret".as_slice(), "p").unwrap();
        let n = ct.len();
        ct[n - 1] ^= 0xff;
        assert!(decrypt(&mut ct.as_slice(), "p").is_err());
    }

    #[test]
    fn non_magic_header_rejected() {
        assert!(decrypt(&mut b"garbage!!".as_slice(), "p").is_err());
    }
}
