//! Primitives of the PRONOTE wire format.
//!
//! The AES key is always an MD5 digest, so it is 16 bytes (AES-128-CBC) despite
//! the protocol notes calling it "256 bit". The IV is 16 bytes. Padding is
//! PKCS#7. Cipher text travels as upper-case hex.

/// MD5 digest of `data`.
pub fn md5(data: &[u8]) -> [u8; 16] {
    use md5::{Digest, Md5};
    let mut h = Md5::new();
    h.update(data);
    h.finalize().into()
}

/// SHA-1 digest of `data`.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    use sha1::{Digest, Sha1};
    let mut h = Sha1::new();
    h.update(data);
    h.finalize().into()
}

/// SHA-256 digest of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

/// AES-CBC encryption with PKCS#7 padding.
pub fn aes_encrypt(key: &[u8; 16], iv: &[u8; 16], plaintext: &[u8]) -> Vec<u8> {
    use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};
    type Enc = cbc::Encryptor<aes::Aes128>;
    Enc::new(key.as_slice().into(), iv.as_slice().into()).encrypt_padded_vec_mut::<Pkcs7>(plaintext)
}

/// AES-CBC decryption with PKCS#7 padding removed. Returns `None` when the
/// padding is invalid, which means the key or the IV is wrong.
pub fn aes_decrypt(key: &[u8; 16], iv: &[u8; 16], ciphertext: &[u8]) -> Option<Vec<u8>> {
    use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
    type Dec = cbc::Decryptor<aes::Aes128>;
    if ciphertext.is_empty() || !ciphertext.len().is_multiple_of(16) {
        return None;
    }
    Dec::new(key.as_slice().into(), iv.as_slice().into())
        .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
        .ok()
}

/// Upper-case hex.
pub fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Lower-case hex.
pub fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Parses a hex string of either case.
pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// Raw DEFLATE (zlib stream without the 2-byte header and 4-byte adler32
/// trailer), as used by the protocol when compression is enabled.
pub fn deflate_raw(data: &[u8]) -> Vec<u8> {
    use flate2::{write::DeflateEncoder, Compression};
    use std::io::Write;
    let mut e = DeflateEncoder::new(Vec::new(), Compression::new(6));
    e.write_all(data).expect("in-memory write cannot fail");
    e.finish().expect("in-memory flush cannot fail")
}

/// Inflates data produced by [`deflate_raw`].
pub fn inflate_raw(data: &[u8]) -> std::io::Result<Vec<u8>> {
    use flate2::read::DeflateDecoder;
    use std::io::Read;
    let mut out = Vec::new();
    DeflateDecoder::new(data).read_to_end(&mut out)?;
    Ok(out)
}

/// RSA PKCS#1 v1.5 encryption with the 1024-bit modulus shipped in PRONOTE's
/// client. Only used for plain-HTTP instances: the session IV is encrypted
/// with it before being sent.
pub fn rsa_encrypt_session_iv(_iv: &[u8; 16]) -> Result<Vec<u8>, crate::error::Error> {
    todo!("RSA PKCS#1 v1.5 with the published 1024-bit public key")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_order_number_matches_published_constant() {
        // MD5("") as key, zero IV, message "1".
        let key = md5(b"");
        let iv = [0u8; 16];
        assert_eq!(
            hex_lower(&aes_encrypt(&key, &iv, b"1")),
            "3fa959b13967e0ef176069e01e23c8d7"
        );
    }

    #[test]
    fn aes_round_trip() {
        let key = md5(b"k");
        let iv = [7u8; 16];
        let ct = aes_encrypt(&key, &iv, b"hello pronote");
        assert_eq!(
            aes_decrypt(&key, &iv, &ct).as_deref(),
            Some(&b"hello pronote"[..])
        );
        let other = [8u8; 16];
        assert!(aes_decrypt(&key, &other, &ct).is_none());
    }

    #[test]
    fn deflate_round_trip() {
        let data = br#"{"session":123,"no":"abc"}"#.repeat(50);
        let packed = deflate_raw(&data);
        assert!(packed.len() < data.len() / 5);
        assert_eq!(inflate_raw(&packed).unwrap(), data);
    }

    #[test]
    fn hex_helpers() {
        assert_eq!(hex_upper(&[0xde, 0xad, 0xbe, 0xef]), "DEADBEEF");
        assert_eq!(from_hex("deadBEEF").unwrap(), vec![0xde, 0xad, 0xbe, 0xef]);
        assert!(from_hex("abc").is_none());
    }
}
