//! Primitives of the PRONOTE wire format.
//!
//! The AES key is always an MD5 digest, so it is 16 bytes (AES-128-CBC) despite
//! the protocol notes calling it "256 bit". The IV is 16 bytes. Padding is
//! PKCS#7. Cipher text travels as upper-case hex.
//!
//! The official client never uses a key or an IV directly: it hashes the key
//! material with MD5, and hashes the IV material with MD5 as well. An absent IV
//! material means sixteen zero bytes. [`protocol_encrypt`] and
//! [`protocol_decrypt`] apply those rules so that the rest of the crate only
//! handles key and IV *material*.

use md5::{Digest, Md5};

use crate::error::{Error, Result};

/// Public modulus of the RSA key the PRONOTE clients ship (1024 bits, hex).
pub const RSA_MODULUS_HEX: &str =
    "B99B77A3D72D3A29B4271FC7B7300E2F791EB8948174BE7B8024667E915446D4\
EEA0C2424B8D1EBF7E2DDFF94691C6E994E839225C627D140A8F1146D1B0B5F18A09BBD3D8F421CA1E3E4796B301EEBC\
CF80D81A32A1580121B8294433C38377083C5517D5921E8A078CDC019B15775292EFDA2C30251B1CCABE812386C893E5";

/// Public exponent of the same key.
pub const RSA_EXPONENT: u64 = 65537;

/// MD5 digest of `data`.
pub fn md5(data: &[u8]) -> [u8; 16] {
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
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0xf) as usize] as char);
    }
    out
}

/// Lower-case hex.
pub fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0xf) as usize] as char);
    }
    out
}

/// Parses a hex string of either case.
pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    fn digit(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    }
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let (pairs, remainder) = s.as_bytes().as_chunks::<2>();
    debug_assert!(remainder.is_empty());
    pairs
        .iter()
        .map(|pair| Some((digit(pair[0])? << 4) | digit(pair[1])?))
        .collect()
}

/// Standard base64 with padding, as the `Uuid` field of `FonctionParametres`
/// and the RSA module expect.
pub fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Decodes standard or URL-safe Base64 with optional padding and ASCII
/// whitespace. Rejects mixed alphabets and noncanonical padding or tail bits.
pub fn base64_decode(text: &str) -> Result<Vec<u8>> {
    let invalid = || Error::Protocol("invalid base64".into());
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    let mut symbols = 0;
    let mut padding = 0;
    let mut standard = false;
    let mut url_safe = false;
    for byte in text.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
        if byte == b'=' {
            padding += 1;
            if padding > 2 {
                return Err(invalid());
            }
            continue;
        }
        if padding != 0 {
            return Err(invalid());
        }
        standard |= matches!(byte, b'+' | b'/');
        url_safe |= matches!(byte, b'-' | b'_');
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err(invalid()),
        };
        symbols += 1;
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    let required = match symbols % 4 {
        0 => 0,
        2 => 2,
        3 => 1,
        _ => return Err(invalid()),
    };
    if acc != 0 || (standard && url_safe) || (padding != 0 && padding != required) {
        return Err(invalid());
    }
    Ok(out)
}

/// The IV the protocol derives from `iv_material`: its MD5 digest, or sixteen
/// zero bytes when there is none.
pub fn effective_iv(iv_material: Option<&[u8]>) -> [u8; 16] {
    match iv_material {
        Some(material) if !material.is_empty() => md5(material),
        _ => [0u8; 16],
    }
}

/// Encrypts with the protocol's key and IV rules and returns upper-case hex.
pub fn protocol_encrypt(
    key_material: &[u8],
    iv_material: Option<&[u8]>,
    plaintext: &[u8],
) -> String {
    hex_upper(&aes_encrypt(
        &md5(key_material),
        &effective_iv(iv_material),
        plaintext,
    ))
}

/// Decrypts upper- or lower-case hex produced by [`protocol_encrypt`].
pub fn protocol_decrypt(
    key_material: &[u8],
    iv_material: Option<&[u8]>,
    hex: &str,
) -> Result<Vec<u8>> {
    let invalid = || Error::Crypto("invalid encrypted payload".into());
    let ciphertext = from_hex(hex).ok_or_else(invalid)?;
    aes_decrypt(&md5(key_material), &effective_iv(iv_material), &ciphertext).ok_or_else(invalid)
}

/// Cryptographically secure random bytes.
pub fn random_bytes(len: usize) -> Vec<u8> {
    use rand::{rngs::OsRng, RngCore};
    let mut out = vec![0u8; len];
    OsRng.fill_bytes(&mut out);
    out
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

/// Maximum byte count for a compressed protocol response.
pub(crate) const MAX_DEFLATE_INPUT: usize = 4 * 1024 * 1024;
const MAX_INFLATED_BYTES: usize = 16 * 1024 * 1024;

/// Inflates raw DEFLATE, with independent limits for input and output.
pub fn inflate_raw(data: &[u8]) -> std::io::Result<Vec<u8>> {
    inflate_with_limits(data, MAX_DEFLATE_INPUT, MAX_INFLATED_BYTES)
}

fn inflate_with_limits(
    data: &[u8],
    input_limit: usize,
    output_limit: usize,
) -> std::io::Result<Vec<u8>> {
    use flate2::{Decompress, FlushDecompress, Status};
    use std::io::{Error, ErrorKind};

    if data.len() > input_limit {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "compressed data exceeds its byte limit",
        ));
    }
    let mut decoder = Decompress::new(false);
    let mut output = Vec::new();
    let mut remaining = data;
    let mut chunk = [0; 8192];
    loop {
        let input_before = decoder.total_in();
        let output_before = decoder.total_out();
        let status = decoder
            .decompress(remaining, &mut chunk, FlushDecompress::None)
            .map_err(|_| Error::new(ErrorKind::InvalidData, "invalid DEFLATE data"))?;
        let read = (decoder.total_in() - input_before) as usize;
        let written = (decoder.total_out() - output_before) as usize;
        if written > output_limit.saturating_sub(output.len()) {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "inflated data exceeds its byte limit",
            ));
        }
        remaining = &remaining[read..];
        output.extend_from_slice(&chunk[..written]);
        if status == Status::StreamEnd {
            if remaining.is_empty() {
                return Ok(output);
            }
            return Err(Error::new(ErrorKind::InvalidData, "trailing DEFLATE data"));
        }
        if read == 0 && written == 0 {
            return Err(Error::new(
                ErrorKind::UnexpectedEof,
                "incomplete DEFLATE stream",
            ));
        }
    }
}

/// RSA PKCS#1 v1.5 encryption with the 1024-bit public key shipped in PRONOTE's
/// client. Only used for plain-HTTP instances: the session IV material is
/// encrypted with it before being sent. Each call produces different cipher
/// text because the padding is random.
pub fn rsa_encrypt_session_iv(iv_material: &[u8; 16]) -> Result<Vec<u8>> {
    use rsa::{BigUint, RsaPublicKey};
    let modulus = from_hex(RSA_MODULUS_HEX)
        .ok_or_else(|| Error::Protocol("built-in RSA modulus is not hex".into()))?;
    let key = RsaPublicKey::new(
        BigUint::from_bytes_be(&modulus),
        BigUint::from(RSA_EXPONENT),
    )
    .map_err(|e| Error::Protocol(format!("built-in RSA key is invalid: {e}")))?;
    rsa_encrypt(&key, iv_material)
}

/// RSA PKCS#1 v1.5 encryption with an arbitrary public key.
pub fn rsa_encrypt(key: &rsa::RsaPublicKey, data: &[u8]) -> Result<Vec<u8>> {
    use rand::rngs::OsRng;
    use rsa::Pkcs1v15Encrypt;
    key.encrypt(&mut OsRng, Pkcs1v15Encrypt, data)
        .map_err(|e| Error::Crypto(format!("RSA encryption failed: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MD5("") as key, zero IV, message "1": the published first order number.
    const FIRST_ORDER: &str = "3fa959b13967e0ef176069e01e23c8d7";

    #[test]
    fn first_order_number_matches_published_constant() {
        let key = md5(b"");
        let iv = [0u8; 16];
        assert_eq!(hex_lower(&aes_encrypt(&key, &iv, b"1")), FIRST_ORDER);
        // The same through the protocol helper: no IV material, empty key.
        assert_eq!(
            protocol_encrypt(b"", None, b"1"),
            FIRST_ORDER.to_ascii_uppercase()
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
        assert!(aes_decrypt(&key, &iv, &ct[..15]).is_none());
    }

    #[test]
    fn inflation_enforces_input_and_output_budgets_independently() {
        let packed = deflate_raw(&[b'a'; 128]);
        assert!(inflate_with_limits(&packed, packed.len() - 1, 128).is_err());
        assert!(inflate_with_limits(&packed, packed.len(), 127).is_err());
        assert_eq!(
            inflate_with_limits(&packed, packed.len(), 128).unwrap(),
            [b'a'; 128]
        );
    }

    #[test]
    fn inflation_requires_a_complete_stream() {
        let mut packed = deflate_raw(b"{\"data\":{}}");
        assert!(inflate_raw(&packed[..packed.len() - 1]).is_err());
        packed.push(0);
        assert!(inflate_raw(&packed).is_err());
    }

    #[test]
    fn deflate_round_trip() {
        let data = br#"{"session":123,"no":"abc"}"#.repeat(50);
        let packed = deflate_raw(&data);
        assert!(packed.len() < data.len() / 5);
        assert_eq!(inflate_raw(&packed).unwrap(), data);
    }

    #[test]
    fn inflates_a_zlib_made_stream() {
        // zlib 1.(deflate raw, level 6) of the lower-case hex of the JSON text,
        // made outside of this crate.
        let stream = [
            0x4d, 0x8e, 0xeb, 0x11, 0xc3, 0x30, 0x0c, 0x82, 0x67, 0xd2, 0x03, 0x48, 0xc6, 0x49,
            0xec, 0x74, 0xff, 0x11, 0x8a, 0xdd, 0xbb, 0x5c, 0x4f, 0xbf, 0x04, 0x1f, 0x48, 0xba,
            0x33, 0x51, 0x3c, 0x29, 0x3e, 0x0c, 0xb5, 0xa0, 0x24, 0x32, 0xeb, 0x92, 0x1d, 0x7e,
            0xac, 0x8a, 0x83, 0x50, 0x2f, 0xad, 0x8e, 0x3a, 0x34, 0x73, 0xd8, 0xe9, 0x45, 0x33,
            0x5e, 0x72, 0xf0, 0x54, 0x59, 0x01, 0xba, 0xa3, 0x6d, 0x33, 0xac, 0xec, 0x14, 0xee,
            0x45, 0xf4, 0xb3, 0x1b, 0xa2, 0x72, 0xe5, 0x5b, 0xbf, 0x6d, 0x77, 0xfd, 0xb1, 0xfe,
            0x20, 0x05, 0xdf, 0x9b, 0x98, 0xf2, 0x7c, 0x01,
        ];
        let json =
            br#"{"Signature":{"onglet":88},"data":{"listeTAFFait":[{"N":12,"G":1,"fait":true}]}}"#;
        assert_eq!(inflate_raw(&stream).unwrap(), hex_lower(json).as_bytes());
    }

    #[test]
    fn hex_helpers() {
        assert_eq!(hex_upper(&[0xde, 0xad, 0xbe, 0xef]), "DEADBEEF");
        assert_eq!(hex_lower(&[0xde, 0xad, 0xbe, 0xef]), "deadbeef");
        assert_eq!(from_hex("deadBEEF").unwrap(), vec![0xde, 0xad, 0xbe, 0xef]);
        assert!(from_hex("abc").is_none());
        assert!(from_hex("zz").is_none());
    }

    #[test]
    fn base64_helpers() {
        // RFC 4648 test vectors.
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        for text in [
            "", "Zg==", "Zm8=", "Zm9v", "Zm9vYg==", "Zm9vYmE=", "Zm9vYmFy",
        ] {
            assert_eq!(
                base64_decode(text).unwrap(),
                base64_decode(&base64_encode(&base64_decode(text).unwrap())).unwrap()
            );
        }
        assert_eq!(base64_decode("Zm9v\r\nYmFy").unwrap(), b"foobar");
        assert_eq!(base64_decode("Zm9vYg").unwrap(), b"foob");
        assert_eq!(base64_decode("Zm9vYg==").unwrap(), b"foob");
        assert!(base64_decode("Zm9v*").is_err());
    }

    #[test]
    fn base64_rejects_mixed_alphabets_padding_and_nonzero_tail_bits() {
        for malformed in [
            "=Zg", "Z=g=", "Zg=", "Zg===", "A", "Zx==", "Zm9=", "____=", "+_8=", "====",
        ] {
            assert!(base64_decode(malformed).is_err(), "{malformed}");
        }
        assert_eq!(base64_decode("-_8").unwrap(), [251, 255]);
        assert_eq!(base64_decode("+/8=").unwrap(), [251, 255]);
    }

    #[test]
    fn protocol_encrypt_matches_independent_vectors() {
        // Vectors made with the Python `cryptography` package.
        let iv = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let key_material =
            b"demonstration8F77951297FB1E59BB489EE6BB1086C16D88FFB1D481A1D970F685BB605EF0BE";
        let challenge = from_hex("3363DD1D56CC32C85ABBF9A40D353BC6").unwrap();
        let solved = protocol_encrypt(key_material, Some(&iv), &challenge);
        assert_eq!(
            solved,
            "179BE76CC65811CED05B3C46EB586D33852F6B81F91E53B2387417D06CF2F116"
        );
        assert_eq!(
            protocol_decrypt(key_material, Some(&iv), &solved).unwrap(),
            challenge
        );
        // A wrong IV material garbles the first block: the padding of the last
        // block still passes, so the result differs from the plain text.
        assert_ne!(
            protocol_decrypt(key_material, Some(&[9u8; 16]), &solved).unwrap(),
            challenge
        );
        // A wrong key material fails the padding check.
        assert!(protocol_decrypt(b"demonstratioN8F77", Some(&iv), &solved).is_err());
        // UTF-8 text as key material and plain text.
        let uni = protocol_encrypt("élève".as_bytes(), Some(&iv), "héllo wörld".as_bytes());
        assert_eq!(uni, "D8B2EE2E8AD058493462CBE27134148E");
        assert_eq!(
            String::from_utf8(protocol_decrypt("élève".as_bytes(), Some(&iv), &uni).unwrap())
                .unwrap(),
            "héllo wörld"
        );
        // Lower-case input hex is accepted.
        assert!(protocol_decrypt(key_material, Some(&iv), &solved.to_ascii_lowercase()).is_ok());
        assert!(protocol_decrypt(key_material, Some(&iv), "nothex").is_err());
    }

    #[test]
    fn published_modulus_matches_the_decimal_form() {
        let modulus = from_hex(RSA_MODULUS_HEX).unwrap();
        assert_eq!(modulus.len(), 128);
        assert_eq!(modulus[0], 0xB9);
        // Same number as the decimal modulus published with the protocol notes.
        assert_eq!(
            rsa::BigUint::from_bytes_be(&modulus).to_string(),
            "1303378745172860417784450122535143958013414803346689794169209893654645289046181502\
45388048105865059387076357492684573172203245221386376405947824377827224846860699130638566643129\
06773580355508219097726715595727149218368466505035118247650645884358043171720926190304389560501\
4125081521285387341454154194253026277"
        );
    }

    /// A 1024-bit test key generated for these tests, PKCS#8 DER.
    const TEST_KEY_DER: [u8; 635] = [
        48, 130, 2, 119, 2, 1, 0, 48, 13, 6, 9, 42, 134, 72, 134, 247, 13, 1, 1, 1, 5, 0, 4, 130,
        2, 97, 48, 130, 2, 93, 2, 1, 0, 2, 129, 129, 0, 162, 64, 204, 104, 102, 241, 15, 210, 44,
        121, 172, 56, 122, 83, 161, 202, 185, 135, 159, 169, 239, 245, 19, 122, 46, 142, 254, 180,
        87, 107, 80, 242, 236, 124, 151, 160, 249, 15, 31, 253, 224, 241, 244, 120, 209, 18, 91,
        123, 219, 18, 18, 135, 147, 5, 176, 73, 177, 175, 18, 222, 214, 63, 186, 88, 105, 99, 217,
        224, 239, 52, 61, 214, 156, 181, 225, 29, 159, 96, 113, 201, 162, 66, 29, 90, 71, 51, 32,
        68, 92, 118, 13, 213, 233, 40, 176, 244, 50, 186, 254, 142, 210, 222, 183, 175, 113, 243,
        158, 149, 253, 120, 234, 157, 128, 164, 212, 95, 38, 46, 104, 95, 145, 132, 233, 206, 72,
        153, 128, 23, 2, 3, 1, 0, 1, 2, 129, 128, 20, 163, 235, 156, 232, 99, 136, 32, 179, 121,
        178, 247, 232, 79, 213, 72, 37, 187, 228, 10, 201, 52, 195, 10, 138, 251, 179, 217, 27, 57,
        210, 173, 100, 122, 33, 11, 224, 67, 21, 77, 197, 156, 225, 253, 176, 147, 6, 66, 70, 71,
        17, 70, 95, 228, 156, 93, 115, 150, 18, 239, 120, 15, 217, 83, 140, 3, 202, 230, 188, 6,
        144, 96, 63, 37, 21, 36, 191, 185, 184, 18, 76, 158, 170, 122, 177, 116, 225, 93, 112, 77,
        6, 199, 131, 6, 249, 10, 255, 95, 164, 22, 208, 91, 185, 77, 253, 13, 139, 135, 5, 233,
        206, 124, 232, 115, 144, 1, 109, 92, 165, 151, 245, 157, 215, 27, 4, 87, 187, 161, 2, 65,
        0, 213, 132, 253, 232, 237, 142, 24, 160, 31, 253, 205, 225, 245, 42, 89, 239, 106, 242,
        181, 6, 231, 229, 209, 17, 223, 152, 106, 41, 161, 148, 202, 1, 44, 211, 244, 103, 170,
        128, 116, 91, 223, 198, 76, 119, 237, 125, 186, 126, 207, 240, 228, 128, 226, 17, 116, 204,
        39, 99, 32, 72, 7, 181, 183, 135, 2, 65, 0, 194, 136, 179, 13, 50, 55, 174, 137, 191, 71,
        213, 132, 168, 130, 17, 56, 32, 64, 44, 143, 80, 53, 30, 61, 196, 109, 166, 123, 63, 77,
        133, 77, 183, 156, 175, 94, 224, 80, 116, 150, 167, 89, 31, 1, 31, 149, 216, 31, 180, 150,
        145, 74, 228, 243, 143, 124, 26, 22, 24, 184, 137, 116, 246, 241, 2, 65, 0, 193, 237, 220,
        192, 38, 163, 28, 242, 178, 155, 206, 215, 31, 217, 171, 125, 172, 225, 108, 82, 45, 101,
        170, 146, 85, 71, 21, 133, 98, 96, 197, 104, 115, 210, 190, 245, 57, 3, 26, 172, 39, 126,
        240, 13, 45, 3, 56, 211, 221, 1, 170, 72, 245, 11, 109, 205, 207, 40, 85, 53, 150, 235, 17,
        25, 2, 64, 111, 50, 224, 214, 204, 59, 212, 3, 93, 89, 220, 141, 134, 29, 67, 102, 135,
        216, 231, 31, 204, 195, 112, 83, 242, 114, 147, 85, 164, 43, 213, 229, 68, 237, 197, 185,
        64, 19, 253, 113, 24, 155, 243, 3, 27, 96, 246, 55, 185, 108, 208, 4, 181, 183, 27, 239,
        222, 161, 126, 228, 13, 126, 212, 161, 2, 65, 0, 202, 15, 206, 203, 207, 48, 40, 42, 35,
        240, 195, 61, 130, 207, 94, 118, 91, 124, 126, 137, 239, 171, 170, 67, 30, 152, 67, 239,
        246, 221, 118, 225, 174, 135, 17, 233, 116, 22, 86, 200, 232, 109, 245, 25, 215, 138, 50,
        202, 188, 59, 204, 2, 11, 75, 128, 38, 181, 173, 85, 216, 18, 150, 86, 73,
    ];

    #[test]
    fn rsa_pkcs1_v15_round_trips_through_an_independent_key() {
        use rsa::pkcs8::DecodePrivateKey;
        use rsa::{Pkcs1v15Encrypt, RsaPrivateKey, RsaPublicKey};
        let private = RsaPrivateKey::from_pkcs8_der(&TEST_KEY_DER).unwrap();
        let public = RsaPublicKey::from(&private);
        let iv = [
            0x10u8, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
        ];
        let cipher = rsa_encrypt(&public, &iv).unwrap();
        assert_eq!(cipher.len(), 128);
        assert_eq!(private.decrypt(Pkcs1v15Encrypt, &cipher).unwrap(), iv);
        // Random padding: two encryptions differ.
        assert_ne!(rsa_encrypt(&public, &iv).unwrap(), cipher);
        // A cipher text made by Python for the same key decrypts to the same IV.
        let python = base64_decode("VZkpoe571PqsyHsqLizFe9mZAdz4UPZy6sAzE3w5VMbCAqDsAjwPJfeTe5pg+xGeBQt9Gd0TfUqKY5NOWrKO6RDReeNWAcVUDIC2WKGgtQF0m9rIYN/VkLkjmVpbSdiaokvEYo2t6R5Bed5hrmz0SfkHZoOqGhsQQiSDeZogsgo=").unwrap();
        assert_eq!(private.decrypt(Pkcs1v15Encrypt, &python).unwrap(), iv);
    }

    #[test]
    fn session_iv_encryption_has_the_published_key_size() {
        let cipher = rsa_encrypt_session_iv(&[3u8; 16]).unwrap();
        assert_eq!(cipher.len(), 128);
        assert_ne!(rsa_encrypt_session_iv(&[3u8; 16]).unwrap(), cipher);
        assert_eq!(base64_encode(&cipher).len(), 172);
    }

    #[test]
    fn random_bytes_differ() {
        assert_ne!(random_bytes(16), random_bytes(16));
        assert_eq!(random_bytes(0).len(), 0);
    }
}
