// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

use std::collections::hash_map::RandomState;
use std::env;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "src_rust/zpk_cipher.rs"]
mod zpk_cipher;

use zpk_cipher::{splitmix64_step, KeyStream};

fn generate_asset_key(seed_hash: u64, out_dir: &Path) -> [u8; 32] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x5a45_4252);
    let pid = std::process::id() as u64;
    let mut path_mix = seed_hash ^ nanos ^ pid.rotate_left(19);
    for b in out_dir.to_string_lossy().as_bytes() {
        path_mix = splitmix64_step(path_mix ^ (*b as u64));
    }
    let mut key = [0u8; 32];
    for chunk in key.chunks_exact_mut(8) {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(path_mix);
        path_mix = splitmix64_step(path_mix ^ h.finish());
        chunk.copy_from_slice(&path_mix.to_le_bytes());
    }
    key
}

fn pack_encrypted_assets(manifest_dir: &Path, out_dir: &Path, seed_hash: u64) -> String {
    let entries: &[(u32, &str)] = &[
        (1, "res/Zebra.png"),
        (2, "res/dsaffe.png"),
        (3, "res/zebra_wallpaper.png"),
        (4, "res/Zebra.ico"),
        (5, "res/zebra_discord_icon.png"),
    ];
    let mut plain = Vec::new();
    plain.extend_from_slice(b"ZPK1");
    let count_pos = plain.len();
    plain.extend_from_slice(&0u32.to_le_bytes());

    let mut count = 0u32;
    for &(id, rel) in entries {
        let p = manifest_dir.join(rel);
        println!("cargo:rerun-if-changed={}", p.display());
        if let Ok(bytes) = std::fs::read(&p) {
            plain.extend_from_slice(&id.to_le_bytes());
            plain.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            plain.extend_from_slice(&bytes);
            count += 1;
        }
    }
    assert!(count >= 4, "Missing required bundled assets in res/");
    plain[count_pos..count_pos + 4].copy_from_slice(&count.to_le_bytes());

    let key = generate_asset_key(seed_hash, out_dir);
    KeyStream::new(&key).xor_in_place(&mut plain);

    let pack_path = out_dir.join("assets.zpk");
    std::fs::write(&pack_path, &plain).expect("Failed to write encrypted assets.zpk");

    let mut hex = String::with_capacity(64);
    for b in key {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", b);
    }
    hex
}

fn build_utc_date() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02}", year, m, d)
}

fn find_vcvars64() -> PathBuf {
    let candidates = [
        r"C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return p;
        }
    }
    panic!("vcvars64.bat not found for Visual Studio 2022 x64");
}

fn watch_dir(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                watch_dir(&p);
            } else {
                println!("cargo:rerun-if-changed={}", p.display());
            }
        }
    }
}

fn seed_hash_fnv1a(seed_str: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325u64;
    for b in seed_str.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3u64);
    }
    hash
}

fn write_build_stamp(out_dir: &Path, pkg_ver: &str, build_date: &str, fingerprint: &str, seed_hash: u64) {
    let stamp_h = out_dir.join("build_stamp.h");
    std::fs::write(
        &stamp_h,
        format!(
            "// Copyright (c) AP0F. All rights reserved. Free for personal use.\n#pragma once\n#define ZEBRA_BUILD_VER \"{}\"\n#define ZEBRA_BUILD_DATE \"{}\"\n#define ZEBRA_BUILD_FINGERPRINT \"{}\"\n#define ZEBRA_OBF_SEED_HASH 0x{:016X}ULL\n",
            pkg_ver, build_date, fingerprint, seed_hash
        ),
    )
    .expect("Failed to write build_stamp.h");
}

fn compile_cpp_engine(src_dir: &Path, out_dir: &Path, is_release: bool) -> PathBuf {
    let vcvars = find_vcvars64();
    let res_file = out_dir.join("app.res");
    let obj_file = out_dir.join("app.obj");
    let lib_file = out_dir.join("ZebraCppEngine.lib");
    let rc_src = src_dir.join("app.rc");
    let cpp_src = src_dir.join("app.cpp");

    let rc_flags = format!("/nologo /dZEBRA_HAS_BUILD_STAMP=1 /i \"{}\"", out_dir.display());
    let opt = if is_release { "/O2 /Ob2 /Oi /Ot /Gy /Gw /GF /Zc:inline /DNDEBUG" } else { "/Od" };
    let cl_opt = format!(
        "/nologo {} /MT /EHsc /std:c++17 /utf-8 /DNOMINMAX /D_CRT_SECURE_NO_WARNINGS /DZEBRA_RUST_HOST=1 /I \"{}\"",
        opt,
        out_dir.display()
    );

    let bat_file = out_dir.join("build_cpp.cmd");
    let script = format!(
        "@echo off\r\ncall \"{}\" >nul\r\nif errorlevel 1 exit /b 1\r\ncd /d \"{}\"\r\nrc {} /fo \"{}\" \"{}\"\r\nif errorlevel 1 exit /b 1\r\ncl {} /c \"{}\" /Fo\"{}\"\r\nif errorlevel 1 exit /b 1\r\nlib /nologo /OUT:\"{}\" \"{}\"\r\nexit /b %ERRORLEVEL%\r\n",
        vcvars.display(), src_dir.display(), rc_flags, res_file.display(), rc_src.display(),
        cl_opt, cpp_src.display(), obj_file.display(), lib_file.display(), obj_file.display()
    );
    std::fs::write(&bat_file, script).expect("Failed to write build_cpp.cmd");

    let status = Command::new("cmd")
        .args(["/C", &bat_file.to_string_lossy()])
        .status()
        .expect("Failed to invoke MSVC build pipeline");
    assert!(status.success(), "MSVC C++ engine compilation failed");
    res_file
}

fn emit_link_directives(out_dir: &Path, res_file: &Path) {
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=ZebraCppEngine");
    println!("cargo:rustc-link-arg-bins={}", res_file.display());

    let win_libs = [
        "ole32", "uuid", "comctl32", "shell32", "advapi32", "gdi32", "gdiplus",
        "msimg32", "uxtheme", "mf", "mfplat", "mfreadwrite", "mfuuid",
        "urlmon", "wininet", "winmm", "comdlg32", "avrt", "delayimp", "user32",
    ];
    for l in win_libs {
        println!("cargo:rustc-link-lib={}", l);
    }
    for dll in ["mf.dll", "mfplat.dll", "mfreadwrite.dll"] {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{}", dll);
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let src_dir = manifest_dir.join("src");
    watch_dir(&src_dir);
    println!("cargo:rerun-if-changed={}", manifest_dir.join("res").display());
    println!("cargo:rerun-if-changed={}", manifest_dir.join(".cargo/config.toml").display());
    println!("cargo:rerun-if-changed={}", manifest_dir.join("src_rust/zpk_cipher.rs").display());

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let is_release = env::var("PROFILE").unwrap_or_else(|_| "debug".to_string()) == "release";
    let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".to_string());
    let build_date = build_utc_date();
    let fingerprint = format!("v{} ({})", pkg_ver, build_date);
    let seed_str = env::var("OBFSTR_SEED").unwrap_or_else(|_| "AP0F-ZebraEax-Watermark-2026".to_string());
    let seed_hash = seed_hash_fnv1a(&seed_str);

    println!("cargo:rustc-env=ZEBRA_BUILD_DATE={}", build_date);
    println!("cargo:rustc-env=ZEBRA_BUILD_FINGERPRINT={}", fingerprint);
    let asset_key_hex = pack_encrypted_assets(&manifest_dir, &out_dir, seed_hash);
    println!("cargo:rustc-env=ZEBRA_ASSET_KEY={}", asset_key_hex);
    println!("cargo:rerun-if-env-changed=ZEBRA_ADSP_HASH");
    let adsp_hash = env::var("ZEBRA_ADSP_HASH")
        .unwrap_or_else(|_| "0000000000000000000000000000000000000000000000000000000000000000".to_string());
    println!("cargo:rustc-env=ZEBRA_ADSP_HASH={}", adsp_hash);

    write_build_stamp(&out_dir, &pkg_ver, &build_date, &fingerprint, seed_hash);
    let res_file = compile_cpp_engine(&src_dir, &out_dir, is_release);
    emit_link_directives(&out_dir, &res_file);
}
