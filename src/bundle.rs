//! Encrypted bundle formats. Same layout as `build.py` and `catalog.py` write.
//!
//! `form.bin` is `salt[16] | iv[12] | AES-256-GCM ciphertext`. The key is
//! PBKDF2-HMAC-SHA256 of the trimmed password, 600 000 rounds.
//!
//! Each `forms/<code>.bin` is `iv[12] | ciphertext`. Its key is in the manifest.

use std::collections::HashMap;

use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::Deserialize;
use sha2::Sha256;

pub const PBKDF2_ROUNDS: u32 = 600_000;
pub const WRONG_PASSWORD: &str = "Cannot unlock form. Check the coordinator password.";

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Field {
    pub id: String,
    pub label: String,
    pub page: usize,
    pub section: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(rename = "type")]
    pub kind: String,
}

impl Field {
    pub fn is_checkbox(&self) -> bool {
        self.kind == "checkbox"
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct FormEntry {
    pub code: String,
    pub title: String,
    pub key: String,
    pub count: usize,
}

#[derive(Deserialize)]
struct RawPack {
    fields: Vec<Field>,
    aliases: HashMap<String, Vec<String>>,
    labels: Vec<String>,
    ratios: Vec<f64>,
    vectors: String,
    pdf: String,
    pages: Vec<String>,
    forms: Vec<FormEntry>,
}

/// Decrypted DDRF package, with base64 payloads decoded.
#[derive(Clone, Debug)]
pub struct Pack {
    pub fields: Vec<Field>,
    pub aliases: HashMap<String, Vec<String>>,
    pub labels: Vec<String>,
    pub ratios: Vec<f64>,
    /// Glyph templates, 432 bytes per label (24 × 18 cells).
    pub vectors: Vec<u8>,
    /// Blank DDRF PDF.
    pub pdf: Vec<u8>,
    /// PNG preview of pages 1 to 3.
    pub pages: Vec<Vec<u8>>,
    pub forms: Vec<FormEntry>,
}

/// One approved form from `forms/<code>.bin`.
#[derive(Clone, Debug)]
pub struct FormPage {
    pub w: f64,
    pub h: f64,
    pub png: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct FormDoc {
    pub pdf: Vec<u8>,
    pub pages: Vec<FormPage>,
}

#[derive(Deserialize)]
struct RawFormDoc {
    pdf: String,
    pages: Vec<RawFormPage>,
}

#[derive(Deserialize)]
struct RawFormPage {
    w: f64,
    h: f64,
    img: String,
}

pub fn derive_key(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.trim().as_bytes(), salt, PBKDF2_ROUNDS, &mut key);
    key
}

fn decrypt(key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    cipher
        .decrypt(Nonce::from_slice(iv), ciphertext)
        .map_err(|_| WRONG_PASSWORD.to_string())
}

fn b64(s: &str) -> Result<Vec<u8>, String> {
    B64.decode(s).map_err(|e| format!("Bad bundle data: {e}"))
}

/// Unlock `form.bin` with the coordinator password.
pub fn unlock(password: &str, data: &[u8]) -> Result<Pack, String> {
    if data.len() < 16 + 12 + 16 {
        return Err("Bundle is too short.".into());
    }
    let (salt, rest) = data.split_at(16);
    let (iv, ciphertext) = rest.split_at(12);
    let key = derive_key(password, salt);
    let plain = decrypt(&key, iv, ciphertext).map_err(|_| WRONG_PASSWORD.to_string())?;
    let raw: RawPack = serde_json::from_slice(&plain).map_err(|_| WRONG_PASSWORD.to_string())?;
    Ok(Pack {
        fields: raw.fields,
        aliases: raw.aliases,
        labels: raw.labels,
        ratios: raw.ratios,
        vectors: b64(&raw.vectors)?,
        pdf: b64(&raw.pdf)?,
        pages: raw.pages.iter().map(|p| b64(p)).collect::<Result<_, _>>()?,
        forms: raw.forms,
    })
}

/// Decrypt one approved form with the key from the manifest.
pub fn open_form(entry: &FormEntry, data: &[u8]) -> Result<FormDoc, String> {
    if data.len() < 12 + 16 {
        return Err("Form file is too short.".into());
    }
    let key = b64(&entry.key)?;
    let (iv, ciphertext) = data.split_at(12);
    let plain = decrypt(&key, iv, ciphertext)?;
    let raw: RawFormDoc = serde_json::from_slice(&plain).map_err(|e| e.to_string())?;
    Ok(FormDoc {
        pdf: b64(&raw.pdf)?,
        pages: raw
            .pages
            .iter()
            .map(|p| {
                Ok(FormPage {
                    w: p.w,
                    h: p.h,
                    png: b64(&p.img)?,
                })
            })
            .collect::<Result<_, String>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derive_key_trims_password() {
        let salt = [7u8; 16];
        assert_eq!(derive_key("  secret  ", &salt), derive_key("secret", &salt));
    }

    #[test]
    fn wrong_password_is_rejected() {
        let data = vec![0u8; 64];
        assert_eq!(unlock("nope", &data).unwrap_err(), WRONG_PASSWORD);
    }

    #[test]
    fn short_bundle_is_rejected() {
        assert_eq!(unlock("x", &[0u8; 10]).unwrap_err(), "Bundle is too short.");
    }
}
