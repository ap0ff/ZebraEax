// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

use crate::zpk_cipher::KeyStream;

static PACKED_ASSETS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/assets.zpk"));

fn hex_nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn runtime_asset_key() -> Option<[u8; 32]> {
    obfstr::obfstr! {
        let key_hex = env!("ZEBRA_ASSET_KEY");
    }
    let bytes = key_hex.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut key = [0u8; 32];
    for i in 0..32 {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        key[i] = (hi << 4) | lo;
    }
    Some(key)
}

fn dec_u32(blob: &[u8], pos: &mut usize, ks: &mut KeyStream) -> Option<u32> {
    if *pos + 4 > blob.len() {
        return None;
    }
    let b0 = blob[*pos] ^ ks.next_mask();
    let b1 = blob[*pos + 1] ^ ks.next_mask();
    let b2 = blob[*pos + 2] ^ ks.next_mask();
    let b3 = blob[*pos + 3] ^ ks.next_mask();
    *pos += 4;
    Some(u32::from_le_bytes([b0, b1, b2, b3]))
}

const MAX_ZPK_ASSETS: u32 = 256;

pub fn parse_zpk_slice(blob: &[u8], key: &[u8; 32], target_id: u32) -> Option<Vec<u8>> {
    let mut ks = KeyStream::new(key);
    if blob.len() < 8 {
        return None;
    }
    let mut pos = 0usize;

    obfstr::obfstr! {
        let magic_str = "ZPK1";
    }
    let m = magic_str.as_bytes();
    let expected_magic = u32::from_le_bytes([m[0], m[1], m[2], m[3]]);
    if dec_u32(blob, &mut pos, &mut ks)? != expected_magic {
        return None;
    }
    let count = dec_u32(blob, &mut pos, &mut ks)?;
    if count > MAX_ZPK_ASSETS {
        return None;
    }
    for _ in 0..count {
        let id = dec_u32(blob, &mut pos, &mut ks)?;
        let raw_len = dec_u32(blob, &mut pos, &mut ks)? as usize;
        let end = pos.checked_add(raw_len)?;
        if end > blob.len() {
            return None;
        }
        if id == target_id {
            let mut out = Vec::with_capacity(raw_len);
            for &enc in &blob[pos..end] {
                out.push(enc ^ ks.next_mask());
            }
            return Some(out);
        } else {
            for _ in 0..raw_len {
                let _ = ks.next_mask();
            }
            pos = end;
        }
    }
    None
}

pub fn unpack_asset_to_vec(target_id: u32) -> Option<Vec<u8>> {
    let mut key = runtime_asset_key()?;
    let res = parse_zpk_slice(PACKED_ASSETS, &key, target_id);
    key.fill(0);
    core::hint::black_box(&key);
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_packed_assets_encrypted_and_roundtrip() {
        assert!(!PACKED_ASSETS.windows(4).any(|w| w == b"ZPK1"));
        assert!(!PACKED_ASSETS.windows(4).any(|w| w == b"\x89PNG"));

        let logo = unpack_asset_to_vec(1).expect("logo asset missing");
        assert!(logo.starts_with(b"\x89PNG"));

        let art = unpack_asset_to_vec(2).expect("art asset missing");
        assert!(art.starts_with(b"\x89PNG"));

        let wall = unpack_asset_to_vec(3).expect("wallpaper asset missing");
        assert!(wall.starts_with(b"\x89PNG"));

        let ico = unpack_asset_to_vec(4).expect("icon asset missing");
        assert!(ico.starts_with(b"\x00\x00\x01\x00"));

        assert!(unpack_asset_to_vec(9999).is_none());
    }
}
