// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, Ordering};

static INTEGRITY_CHECKED: AtomicBool = AtomicBool::new(false);
static INTEGRITY_OK: AtomicBool = AtomicBool::new(true);

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
}

mod crypto {
    #![forbid(unsafe_code)]

    use std::fs::OpenOptions;
    use std::io::Write;
    use std::path::PathBuf;

    const SHA256_K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    const SHA256_H0: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];

    fn sha256_compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, slot) in w[..16].iter_mut().enumerate() {
            let j = i * 4;
            *slot = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(SHA256_K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let vals = [a, b, c, d, e, f, g, h];
        for i in 0..8 {
            state[i] = state[i].wrapping_add(vals[i]);
        }
    }

    pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
        let mut state = SHA256_H0;
        let full_chunks = data.chunks_exact(64);
        let rem = full_chunks.remainder();
        for chunk in full_chunks {
            let mut block = [0u8; 64];
            block.copy_from_slice(chunk);
            sha256_compress(&mut state, &block);
        }
        let mut tail = [0u8; 64];
        tail[..rem.len()].copy_from_slice(rem);
        tail[rem.len()] = 0x80;
        if rem.len() >= 56 {
            sha256_compress(&mut state, &tail);
            tail = [0u8; 64];
        }
        let bit_len = (data.len() as u64).wrapping_mul(8);
        tail[56..64].copy_from_slice(&bit_len.to_be_bytes());
        sha256_compress(&mut state, &tail);

        let mut out = [0u8; 32];
        for (i, word) in state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    pub fn digest_to_hex(digest: &[u8; 32]) -> [u8; 64] {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = [0u8; 64];
        for (i, &b) in digest.iter().enumerate() {
            out[i * 2] = HEX[(b >> 4) as usize];
            out[i * 2 + 1] = HEX[(b & 0x0f) as usize];
        }
        out
    }

    pub fn ct_eq_64(a: &[u8; 64], b: &[u8]) -> bool {
        if b.len() != 64 {
            return false;
        }
        let mut diff = 0u8;
        for i in 0..64 {
            diff |= a[i] ^ b[i];
        }
        diff == 0
    }

    pub fn log_integrity_mismatch(computed_hex: &[u8; 64], expected_present: bool) {
        obfstr::obfstr! {
            let env_key = "LOCALAPPDATA";
            let fallback_dir = ".";
            let app_folder = "ZebraEax";
            let log_name = "integrity.log";
            let prefix = "[integrity] Unverified build detected | reason=";
            let r_mismatch = "section_hash_mismatch";
            let r_missing = "missing_section_or_seed";
            let mid = " | observed=";
        }
        let base_dir = std::env::var_os(env_key).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(fallback_dir));
        let dir = base_dir.join(app_folder);
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(log_name);
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            let reason = if expected_present { r_mismatch } else { r_missing };
            let _ = f.write_all(prefix.as_bytes());
            let _ = f.write_all(reason.as_bytes());
            let _ = f.write_all(mid.as_bytes());
            let _ = f.write_all(computed_hex);
            let _ = f.write_all(b"\n");
        }
    }

    pub fn parse_pe_header_meta(hdr: &[u8]) -> Option<(usize, usize, usize)> {
        if hdr.len() < 0x100 {
            return None;
        }
        let magic = u16::from_le_bytes([*hdr.first()?, *hdr.get(1)?]);
        if magic != 0x5A4D {
            return None;
        }
        let lfanew = i32::from_le_bytes([*hdr.get(0x3C)?, *hdr.get(0x3D)?, *hdr.get(0x3E)?, *hdr.get(0x3F)?]);
        if lfanew < 0x40 || lfanew > 0x2000 {
            return None;
        }
        let nt = lfanew as usize;
        if hdr.get(nt..nt.checked_add(4)?)? != b"PE\0\0" {
            return None;
        }
        let num_sections = u16::from_le_bytes([*hdr.get(nt + 6)?, *hdr.get(nt + 7)?]) as usize;
        let opt_size = u16::from_le_bytes([*hdr.get(nt + 20)?, *hdr.get(nt + 21)?]) as usize;
        if num_sections == 0 || num_sections > 96 || opt_size < 60 || opt_size > 0x1000 {
            return None;
        }
        let opt_magic = u16::from_le_bytes([*hdr.get(nt + 24)?, *hdr.get(nt + 25)?]);
        if opt_magic != 0x020B && opt_magic != 0x010B {
            return None;
        }
        let size_of_image = u32::from_le_bytes([
            *hdr.get(nt + 80)?,
            *hdr.get(nt + 81)?,
            *hdr.get(nt + 82)?,
            *hdr.get(nt + 83)?,
        ]) as usize;
        let sec_table_off = nt.checked_add(24)?.checked_add(opt_size)?;
        let sec_table_end = sec_table_off.checked_add(num_sections.checked_mul(40)?)?;
        if sec_table_end > size_of_image {
            return None;
        }
        Some((sec_table_off, num_sections, size_of_image))
    }

    pub fn find_section_bounds(
        hdr: &[u8],
        sec_table_off: usize,
        num_sections: usize,
        image_bound: usize,
        target_name: &[u8],
    ) -> Option<(usize, usize)> {
        if target_name.len() > 8 {
            return None;
        }
        for idx in 0..num_sections {
            let entry_off = sec_table_off.checked_add(idx * 40)?;
            let raw_name = hdr.get(entry_off..entry_off.checked_add(8)?)?;
            let name_len = raw_name.iter().position(|&c| c == 0).unwrap_or(8);
            if &raw_name[..name_len] == target_name {
                let vsize = u32::from_le_bytes([*hdr.get(entry_off + 8)?, *hdr.get(entry_off + 9)?, *hdr.get(entry_off + 10)?, *hdr.get(entry_off + 11)?]) as usize;
                let rva = u32::from_le_bytes([*hdr.get(entry_off + 12)?, *hdr.get(entry_off + 13)?, *hdr.get(entry_off + 14)?, *hdr.get(entry_off + 15)?]) as usize;
                let rsize = u32::from_le_bytes([*hdr.get(entry_off + 16)?, *hdr.get(entry_off + 17)?, *hdr.get(entry_off + 18)?, *hdr.get(entry_off + 19)?]) as usize;
                let hash_len = vsize.min(rsize);
                if hash_len == 0 || rva == 0 || rva.checked_add(hash_len)? > image_bound {
                    return None;
                }
                return Some((rva, hash_len));
            }
        }
        None
    }

    pub fn parse_pe_section_range(pe: &[u8], target_name: &[u8]) -> Option<(usize, usize)> {
        let (sec_table_off, num_sections, size_of_image) = parse_pe_header_meta(pe)?;
        let sec_table_end = sec_table_off.checked_add(num_sections.checked_mul(40)?)?;
        if sec_table_end > pe.len() {
            return None;
        }
        find_section_bounds(pe, sec_table_off, num_sections, size_of_image.min(pe.len()), target_name)
    }
}

pub use crypto::parse_pe_section_range;
use crypto::{ct_eq_64, digest_to_hex, find_section_bounds, log_integrity_mismatch, parse_pe_header_meta, sha256_bytes};

/// # Safety
/// `base` must be null or point to the mapped host PE image returned by `GetModuleHandleW(null)`
/// whose memory stays mapped read-only/executable for the `'static` lifetime of the process.
unsafe fn find_pe_section(base: *const u8, target_name: &[u8]) -> Option<&'static [u8]> {
    if base.is_null() || target_name.len() > 8 {
        return None;
    }
    // SAFETY: Every Windows PE image maps at least the initial 4 KiB header page (`0x1000`);
    // if `lfanew + opt_size + sections` extends further, `parse_pe_header_meta` verifies it lies within `size_of_image`.
    const INITIAL_HDR_PAGE: usize = 0x1000;
    let first_page = core::slice::from_raw_parts(base, INITIAL_HDR_PAGE);
    let lfanew = i32::from_le_bytes([first_page[0x3C], first_page[0x3D], first_page[0x3E], first_page[0x3F]]);
    if lfanew < 0x40 || lfanew > 0x2000 {
        return None;
    }
    let nt_off = lfanew as usize;
    let nt_probe_end = nt_off.checked_add(84)?;
    // SAFETY: If `nt_probe_end > INITIAL_HDR_PAGE`, verify `base + nt_off` bounds cleanly up to `0x3000` inside mapped PE headers.
    let meta_hdr = core::slice::from_raw_parts(base, nt_probe_end.max(INITIAL_HDR_PAGE));
    let (sec_table_off, num_sections, size_of_image) = parse_pe_header_meta(meta_hdr)?;
    let sec_table_end = sec_table_off.checked_add(num_sections.checked_mul(40)?)?;
    // SAFETY: `sec_table_end <= size_of_image` was verified by `parse_pe_header_meta`.
    let hdr = core::slice::from_raw_parts(base, sec_table_end);
    let (rva, hash_len) = find_section_bounds(hdr, sec_table_off, num_sections, size_of_image, target_name)?;
    // SAFETY: `[rva .. rva + hash_len)` is verified inside the mapped PE image.
    Some(core::slice::from_raw_parts(base.add(rva), hash_len))
}

pub fn verify_startup_integrity() -> bool {
    obfstr::obfstr! {
        let expected = env!("ZEBRA_ADSP_HASH");
        let sec_name = ".adsp";
    }
    let exp_bytes = expected.as_bytes();
    let placeholder = exp_bytes.iter().all(|&c| c == b'0');

    let mut ok = false;
    let mut computed_hex = [b'0'; 64];

    // SAFETY: `GetModuleHandleW(null)` returns the host executable base address mapped for process lifetime.
    unsafe {
        let base = GetModuleHandleW(core::ptr::null()) as *const u8;
        if let Some(bytes) = find_pe_section(base, sec_name.as_bytes()) {
            let digest = sha256_bytes(bytes);
            computed_hex = digest_to_hex(&digest);
            if !placeholder && ct_eq_64(&computed_hex, exp_bytes) {
                ok = true;
            }
        }
    }

    if !ok {
        log_integrity_mismatch(&computed_hex, !placeholder);
    }

    INTEGRITY_OK.store(ok, Ordering::Release);
    INTEGRITY_CHECKED.store(true, Ordering::Release);
    core::hint::black_box(ok)
}

#[no_mangle]
pub extern "C" fn zebra_rs_integrity_ok() -> bool {
    if !INTEGRITY_CHECKED.load(Ordering::Acquire) {
        return verify_startup_integrity();
    }
    INTEGRITY_OK.load(Ordering::Acquire)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_nist_vectors_and_ct_compare() {
        let h_empty = digest_to_hex(&sha256_bytes(b""));
        assert_eq!(
            &h_empty,
            b"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let h_abc = digest_to_hex(&sha256_bytes(b"abc"));
        let exp_abc = b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(ct_eq_64(&h_abc, exp_abc));
        let mut altered = *exp_abc;
        altered[0] ^= 1;
        assert!(!ct_eq_64(&h_abc, &altered));
    }

    #[test]
    fn test_live_pe_section_lookup() {
        // SAFETY: Test binary itself is a mapped Win32 PE module returned by `GetModuleHandleW(null)`.
        unsafe {
            let base = GetModuleHandleW(core::ptr::null()) as *const u8;
            let txt = find_pe_section(base, b".text");
            assert!(txt.is_some());
            assert!(!txt.unwrap().is_empty());
        }
    }
}
