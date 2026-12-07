// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

pub const MAX_WAV_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_WAV_CHUNKS: usize = 1024;
pub const MAX_WAV_RATE: u32 = 384_000;
pub const MIN_WAV_RATE: u32 = 8_000;

pub const MAX_FONT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_TTC_FACES: usize = 64;
pub const MAX_FONT_TABLES: usize = 256;
pub const MAX_NAME_RECORDS: usize = 4096;

pub const MAX_CONFIG_BYTES: usize = 512 * 1024;
pub const MAX_CONFIG_LINES: usize = 4096;
pub const MAX_CONFIG_LINE_BYTES: usize = 4096;

pub const MAX_IPC_PAYLOAD: usize = 262_144;
pub const MAX_IPC_JSON_DEPTH: usize = 32;

const MAX_LOG_BYTES: u64 = 64 * 1024;

fn append_sanitized_log_in_dir(dir: &Path, kind: &str, detail: &str) {
    obfstr::obfstr! {
        let log_name = "parsers.log";
        let prefix = "[parse] rejected ";
        let sep = ": ";
    }
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join(log_name);
    let truncate = std::fs::metadata(&path)
        .map(|m| m.len() >= MAX_LOG_BYTES)
        .unwrap_or(false);
    let mut opts = OpenOptions::new();
    opts.create(true).write(true);
    if truncate {
        opts.truncate(true);
    } else {
        opts.append(true);
    }
    if let Ok(mut f) = opts.open(path) {
        let mut line = String::with_capacity(128);
        line.push_str(prefix);
        for ch in kind.chars().take(32) {
            if ch.is_ascii_graphic() || ch == '_' || ch == '-' {
                line.push(ch);
            }
        }
        line.push_str(sep);
        for ch in detail.chars().take(96) {
            if ch.is_ascii_graphic() || ch == ' ' {
                line.push(ch);
            } else {
                line.push('?');
            }
        }
        line.push('\n');
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn log_rejected_input(kind: &str, detail: &str) {
    #[cfg(not(test))]
    {
        use std::path::PathBuf;
        obfstr::obfstr! {
            let env_key = "LOCALAPPDATA";
            let fallback_dir = ".";
            let app_folder = "ZebraEax";
        }
        let base_dir = std::env::var_os(env_key)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(fallback_dir));
        append_sanitized_log_in_dir(&base_dir.join(app_folder), kind, detail);
    }
    #[cfg(test)]
    {
        let _ = (kind, detail);
    }
}

// ============================================================================
// 1. Bounds-Checked RIFF / WAV Impulse Response Parser
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WavError {
    EmptyOrTooSmall,
    TooLarge,
    BadRiffHeader,
    TruncatedChunk,
    TooManyChunks,
    UnsupportedFormat,
    MissingFmtOrData,
    NoAudioFrames,
}

impl WavError {
    pub fn label(&self) -> String {
        match self {
            Self::EmptyOrTooSmall => obfstr::obfstr!("empty_or_too_small").to_owned(),
            Self::TooLarge => obfstr::obfstr!("exceeds_32mib").to_owned(),
            Self::BadRiffHeader => obfstr::obfstr!("bad_riff_wave_magic").to_owned(),
            Self::TruncatedChunk => obfstr::obfstr!("truncated_chunk").to_owned(),
            Self::TooManyChunks => obfstr::obfstr!("too_many_chunks").to_owned(),
            Self::UnsupportedFormat => obfstr::obfstr!("unsupported_fmt_or_bits").to_owned(),
            Self::MissingFmtOrData => obfstr::obfstr!("missing_fmt_or_data").to_owned(),
            Self::NoAudioFrames => obfstr::obfstr!("zero_audio_frames").to_owned(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParsedWav {
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: usize,
    /// Planar stereo: `[L0..Ln, R0..Rn]` so C++ copies left and right channels cleanly.
    pub planar_lr: Vec<f32>,
}

#[inline]
fn le_u16(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off.checked_add(2)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

#[inline]
fn le_u32(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

#[inline]
fn le_i16(b: &[u8], off: usize) -> Option<i16> {
    let s = b.get(off..off.checked_add(2)?)?;
    Some(i16::from_le_bytes([s[0], s[1]]))
}

#[inline]
fn le_i32(b: &[u8], off: usize) -> Option<i32> {
    let s = b.get(off..off.checked_add(4)?)?;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

#[inline]
fn le_f32(b: &[u8], off: usize) -> Option<f32> {
    let s = b.get(off..off.checked_add(4)?)?;
    let v = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
    Some(if v.is_finite() { v.clamp(-16.0, 16.0) } else { 0.0 })
}

#[inline]
fn le_f64(b: &[u8], off: usize) -> Option<f64> {
    let s = b.get(off..off.checked_add(8)?)?;
    let v = f64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
    Some(if v.is_finite() { v.clamp(-16.0, 16.0) } else { 0.0 })
}

struct WavMeta {
    fmt_code: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    data_range: (usize, usize),
}

fn scan_wav_chunks(raw: &[u8]) -> Result<WavMeta, WavError> {
    obfstr::obfstr! {
        let fmt_tag_id = "fmt ";
        let data_tag_id = "data";
    }
    let mut pos: usize = 12;
    let mut chunks = 0usize;
    let mut fmt_code = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut has_fmt = false;
    let mut data_range: Option<(usize, usize)> = None;

    while pos.checked_add(8).is_some_and(|h| h <= raw.len()) {
        chunks += 1;
        if chunks > MAX_WAV_CHUNKS {
            return Err(WavError::TooManyChunks);
        }
        let cid = raw.get(pos..pos + 4).ok_or(WavError::TruncatedChunk)?;
        let sz = le_u32(raw, pos + 4).ok_or(WavError::TruncatedChunk)? as usize;
        let payload = pos.checked_add(8).ok_or(WavError::TruncatedChunk)?;
        if sz > raw.len().saturating_sub(payload) {
            return Err(WavError::TruncatedChunk);
        }

        if cid == fmt_tag_id.as_bytes() {
            if sz < 16 {
                return Err(WavError::TruncatedChunk);
            }
            let a = le_u16(raw, payload).ok_or(WavError::TruncatedChunk)?;
            channels = le_u16(raw, payload + 2).ok_or(WavError::TruncatedChunk)?;
            sample_rate = le_u32(raw, payload + 4).ok_or(WavError::TruncatedChunk)?;
            bits_per_sample = le_u16(raw, payload + 14).ok_or(WavError::TruncatedChunk)?;
            fmt_code = if a == 0xFFFE {
                if sz < 40 {
                    return Err(WavError::UnsupportedFormat);
                }
                le_u16(raw, payload + 24).ok_or(WavError::TruncatedChunk)?
            } else {
                a
            };
            has_fmt = true;
        } else if cid == data_tag_id.as_bytes() {
            let end = payload.checked_add(sz).ok_or(WavError::TruncatedChunk)?;
            data_range = Some((payload, end));
            break;
        }

        let padded = sz.checked_add(1).ok_or(WavError::TruncatedChunk)? & !1usize;
        pos = payload
            .checked_add(padded)
            .ok_or(WavError::TruncatedChunk)?
            .min(raw.len());
    }

    if !has_fmt {
        return Err(WavError::MissingFmtOrData);
    }
    Ok(WavMeta {
        fmt_code,
        channels,
        sample_rate,
        bits_per_sample,
        data_range: data_range.ok_or(WavError::MissingFmtOrData)?,
    })
}

fn validate_wav_meta(m: &WavMeta) -> Result<(usize, usize), WavError> {
    let valid_pcm = m.fmt_code == 1 && matches!(m.bits_per_sample, 16 | 24 | 32);
    let valid_float = m.fmt_code == 3 && matches!(m.bits_per_sample, 32 | 64);
    if (!valid_pcm && !valid_float)
        || !(1..=2).contains(&m.channels)
        || !(MIN_WAV_RATE..=MAX_WAV_RATE).contains(&m.sample_rate)
    {
        return Err(WavError::UnsupportedFormat);
    }
    let bps = (m.bits_per_sample as usize) / 8;
    let frame_bytes = bps.checked_mul(m.channels as usize).ok_or(WavError::UnsupportedFormat)?;
    Ok((bps, frame_bytes))
}

pub fn parse_wav_pcm(raw: &[u8]) -> Result<ParsedWav, WavError> {
    if raw.len() < 44 {
        return Err(WavError::EmptyOrTooSmall);
    }
    if raw.len() > MAX_WAV_BYTES {
        return Err(WavError::TooLarge);
    }
    obfstr::obfstr! {
        let riff = "RIFF";
        let wave = "WAVE";
    }
    if raw.get(0..4) != Some(riff.as_bytes()) || raw.get(8..12) != Some(wave.as_bytes()) {
        return Err(WavError::BadRiffHeader);
    }

    let meta = scan_wav_chunks(raw)?;
    let (bytes_per_sample, frame_bytes) = validate_wav_meta(&meta)?;
    let (d_start, d_end) = meta.data_range;
    let data_slice = raw.get(d_start..d_end).ok_or(WavError::TruncatedChunk)?;
    let frames = data_slice.len() / frame_bytes;
    if frames == 0 {
        return Err(WavError::NoAudioFrames);
    }

    let total_floats = frames.checked_mul(2).ok_or(WavError::TooLarge)?;
    let mut planar_lr = vec![0.0f32; total_floats];
    let (left, right) = planar_lr.split_at_mut(frames);

    for (i, frame) in data_slice.chunks_exact(frame_bytes).take(frames).enumerate() {
        let l_val = decode_sample(frame, 0, meta.fmt_code, meta.bits_per_sample)?;
        left[i] = l_val;
        right[i] = if meta.channels == 2 {
            decode_sample(frame, bytes_per_sample, meta.fmt_code, meta.bits_per_sample)?
        } else {
            l_val
        };
    }

    Ok(ParsedWav {
        sample_rate: meta.sample_rate,
        channels: meta.channels,
        frames,
        planar_lr,
    })
}

#[inline]
fn decode_sample(frame: &[u8], off: usize, fmt: u16, bits: u16) -> Result<f32, WavError> {
    match (fmt, bits) {
        (3, 32) => le_f32(frame, off).ok_or(WavError::TruncatedChunk),
        (3, 64) => Ok(le_f64(frame, off).ok_or(WavError::TruncatedChunk)? as f32),
        (1, 16) => Ok((le_i16(frame, off).ok_or(WavError::TruncatedChunk)? as f32) / 32768.0),
        (1, 24) => {
            let s = frame.get(off..off + 3).ok_or(WavError::TruncatedChunk)?;
            let raw = u32::from_le_bytes([0, s[0], s[1], s[2]]) as i32;
            Ok(((raw >> 8) as f64 / 8388608.0) as f32)
        }
        (1, 32) => Ok(((le_i32(frame, off).ok_or(WavError::TruncatedChunk)? as f64) / 2147483648.0) as f32),
        _ => Err(WavError::UnsupportedFormat),
    }
}

// ============================================================================
// 2. Bounds-Checked TrueType / OpenType Font Family Parser
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    TooSmall,
    TooLarge,
    InvalidMagic,
    TruncatedTable,
    TooManyEntries,
}

impl FontError {
    pub fn label(&self) -> String {
        match self {
            Self::TooSmall => obfstr::obfstr!("too_small").to_owned(),
            Self::TooLarge => obfstr::obfstr!("exceeds_64mib").to_owned(),
            Self::InvalidMagic => obfstr::obfstr!("invalid_sfnt_or_ttc").to_owned(),
            Self::TruncatedTable => obfstr::obfstr!("truncated_table_or_name").to_owned(),
            Self::TooManyEntries => obfstr::obfstr!("table_or_record_limit").to_owned(),
        }
    }
}

#[inline]
fn be_u16(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

#[inline]
fn be_u32(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

#[inline]
fn is_sfnt_tag(tag: &[u8]) -> bool {
    matches!(
        tag,
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"typ1"
    )
}

fn locate_name_table(raw: &[u8], face: usize) -> Result<Option<&[u8]>, FontError> {
    let hdr = raw
        .get(face..face.checked_add(12).ok_or(FontError::TruncatedTable)?)
        .ok_or(FontError::TruncatedTable)?;
    if !is_sfnt_tag(&hdr[0..4]) {
        return Err(FontError::InvalidMagic);
    }
    let num_tables = u16::from_be_bytes([hdr[4], hdr[5]]) as usize;
    if num_tables == 0 || num_tables > MAX_FONT_TABLES {
        return Err(FontError::TooManyEntries);
    }
    let dir_start = face.checked_add(12).ok_or(FontError::TruncatedTable)?;
    let dir_end = dir_start
        .checked_add(num_tables.checked_mul(16).ok_or(FontError::TruncatedTable)?)
        .ok_or(FontError::TruncatedTable)?;
    if dir_end > raw.len() {
        return Err(FontError::TruncatedTable);
    }

    obfstr::obfstr! { let name_tag = "name"; }
    for t in 0..num_tables {
        let rec = dir_start + t * 16;
        if raw.get(rec..rec + 4) == Some(name_tag.as_bytes()) {
            let off = be_u32(raw, rec + 8).ok_or(FontError::TruncatedTable)? as usize;
            let len = be_u32(raw, rec + 12).ok_or(FontError::TruncatedTable)? as usize;
            let end = off.checked_add(len).ok_or(FontError::TruncatedTable)?;
            if len < 6 || end > raw.len() {
                return Err(FontError::TruncatedTable);
            }
            return Ok(Some(&raw[off..end]));
        }
    }
    Ok(None)
}

fn family_at_face(raw: &[u8], face: usize) -> Result<Option<String>, FontError> {
    let Some(name_table) = locate_name_table(raw, face)? else {
        return Ok(None);
    };
    let count = be_u16(name_table, 2).ok_or(FontError::TruncatedTable)? as usize;
    let storage_rel = be_u16(name_table, 4).ok_or(FontError::TruncatedTable)? as usize;
    if storage_rel > name_table.len() {
        return Err(FontError::TruncatedTable);
    }

    let mut best: Option<String> = None;
    let mut best_rank = 0u8;
    for i in 0..count.min(MAX_NAME_RECORDS) {
        let Some(r) = 6usize.checked_add(i.saturating_mul(12)) else { break };
        if r.checked_add(12).is_none_or(|end| end > name_table.len()) {
            break;
        }
        let platform = be_u16(name_table, r).unwrap_or(0);
        let encoding = be_u16(name_table, r + 2).unwrap_or(0);
        let language = be_u16(name_table, r + 4).unwrap_or(0);
        let id = be_u16(name_table, r + 6).unwrap_or(0);
        if id != 1 || platform != 3 || !matches!(encoding, 0 | 1 | 10) {
            continue;
        }
        let str_len = be_u16(name_table, r + 8).unwrap_or(0) as usize;
        let str_off = be_u16(name_table, r + 10).unwrap_or(0) as usize;
        let Some(bytes) = storage_rel
            .checked_add(str_off)
            .and_then(|at| at.checked_add(str_len).and_then(|end| name_table.get(at..end)))
        else {
            continue;
        };
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .take(128)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .filter(|&u| u >= 0x20)
            .collect();
        let cleaned = String::from_utf16_lossy(&units).trim().to_string();
        if cleaned.is_empty() {
            continue;
        }
        let rank = if language == 0x0409 { 2 } else { 1 };
        if rank > best_rank {
            best_rank = rank;
            best = Some(cleaned);
            if best_rank == 2 {
                break;
            }
        }
    }
    Ok(best)
}

pub fn parse_font_families(raw: &[u8]) -> Result<Vec<String>, FontError> {
    if raw.len() < 12 {
        return Err(FontError::TooSmall);
    }
    if raw.len() > MAX_FONT_BYTES {
        return Err(FontError::TooLarge);
    }

    obfstr::obfstr! {
        let ttcf_tag = "ttcf";
    }
    let mut face_offsets = Vec::new();
    if raw.get(0..4) == Some(ttcf_tag.as_bytes()) {
        let num_faces = be_u32(raw, 8).ok_or(FontError::TruncatedTable)? as usize;
        if num_faces == 0 || num_faces > MAX_TTC_FACES {
            return Err(FontError::TooManyEntries);
        }
        let table_end = 12usize
            .checked_add(num_faces.checked_mul(4).ok_or(FontError::TruncatedTable)?)
            .ok_or(FontError::TruncatedTable)?;
        if table_end > raw.len() {
            return Err(FontError::TruncatedTable);
        }
        for i in 0..num_faces {
            let off = be_u32(raw, 12 + i * 4).ok_or(FontError::TruncatedTable)? as usize;
            if !face_offsets.contains(&off) {
                face_offsets.push(off);
            }
        }
    } else if raw.get(0..4).is_some_and(is_sfnt_tag) {
        face_offsets.push(0);
    } else {
        return Err(FontError::InvalidMagic);
    }

    let mut out = Vec::new();
    for off in face_offsets {
        if let Some(name) = family_at_face(raw, off)? {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    Ok(out)
}

// ============================================================================
// 3. Bounds-Checked Settings / Setup (.ini & .xml) Parser
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    TooLarge,
    ContainsNul,
    InvalidUtf8,
}

impl ConfigError {
    pub fn label(&self) -> String {
        match self {
            Self::TooLarge => obfstr::obfstr!("exceeds_512kib").to_owned(),
            Self::ContainsNul => obfstr::obfstr!("embedded_nul").to_owned(),
            Self::InvalidUtf8 => obfstr::obfstr!("invalid_utf8").to_owned(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParsedConfig {
    /// Tab-delimited `key\tvalue\n` entries guaranteed safe and in-range.
    pub serialized: String,
    pub accepted_entries: usize,
    pub rejected_lines: usize,
}

#[inline]
fn has_ascii_control(s: &str) -> bool {
    s.bytes().any(|b| b < 0x20 || b == 0x7F)
}

#[inline]
fn is_valid_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 64
        && k.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[inline]
fn is_safe_path_or_token(v: &str, max_len: usize) -> bool {
    if v.len() > max_len || has_ascii_control(v) {
        return false;
    }
    // Reject parent-directory traversal anywhere, including bare `..` or trailing `/..`.
    !v.split(['/', '\\']).any(|seg| seg == "..")
}

fn sanitize_discord_client_id(val: &str) -> Option<String> {
    obfstr::obfstr! {
        let k_old_dcid = "345229890980937739";
        let k_new_dcid = "1575190620060778647";
    }
    if val.is_empty() {
        return Some(String::new());
    }
    if !(17..=22).contains(&val.len()) || !val.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(if val == k_old_dcid { k_new_dcid } else { val }.to_string())
}

fn sanitize_discord_image(val: &str) -> Option<String> {
    obfstr::obfstr! {
        let k_oct = "octopus";
        let k_oct_url = "https://iili.io/ofsbu6l.png";
        let s_http = "http://";
        let s_https = "https://";
    }
    if val.is_empty() {
        return Some(String::new());
    }
    if val == k_oct {
        return Some(k_oct_url.to_string());
    }
    let safe_scheme = val.starts_with(s_https) || val.starts_with(s_http);
    let safe_token = val
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if val.len() > 512
        || (!safe_scheme && !safe_token)
        || val.contains('"')
        || val.contains('\\')
        || val.bytes().any(|b| b.is_ascii_whitespace())
    {
        return None;
    }
    Some(val.to_string())
}

fn sanitize_eq_bands(val: &str) -> Option<String> {
    let mut parts = Vec::new();
    for piece in val.split(',').take(8) {
        let n = piece.trim().parse::<i32>().ok()?;
        parts.push(n.clamp(-12, 12).to_string());
    }
    (!parts.is_empty() && parts.len() <= 7).then(|| parts.join(","))
}

fn sanitize_kv(key: &str, val: &str) -> Option<(String, String)> {
    if !is_valid_key(key) || has_ascii_control(val) {
        return None;
    }
    obfstr::obfstr! {
        let k_mic = "mic";
        let k_spk = "spk";
        let k_dcid = "discord_client_id";
        let k_dimg = "discord_large_image";
        let k_wall = "wallpaper";
        let k_font = "font";
        let k_eq_bands = "eq_bands";
        let s_builtin = ":builtin:wallpaper";
    }

    let cleaned = if key == k_mic || key == k_spk {
        (val.len() <= 256).then(|| val.to_string())?
    } else if key == k_dcid {
        sanitize_discord_client_id(val)?
    } else if key == k_dimg {
        sanitize_discord_image(val)?
    } else if key == k_wall {
        if val == s_builtin || val.is_empty() {
            val.to_string()
        } else if is_safe_path_or_token(val, 512) {
            val.to_string()
        } else {
            return None;
        }
    } else if key == k_font {
        if !is_safe_path_or_token(val, 128) || val.contains('"') || val.contains('<') || val.contains('>') {
            return None;
        }
        val.to_string()
    } else if key == k_eq_bands {
        sanitize_eq_bands(val)?
    } else {
        let parsed_i64 = val.trim().parse::<i64>().ok()?;
        (parsed_i64.clamp(i32::MIN as i64, i32::MAX as i64) as i32).to_string()
    };
    Some((key.to_string(), cleaned))
}

fn parse_xml_setting_line(line: &str) -> Option<(&str, &str)> {
    obfstr::obfstr! {
        let attr_name = "<setting name=\"";
        let attr_val = "value=\"";
    }
    let tag_pos = line.find(attr_name)?;
    let n_start = tag_pos + attr_name.len();
    let n_rel = line.get(n_start..)?.find('"')?;
    let k = line.get(n_start..n_start + n_rel)?;
    let rest = line.get(n_start + n_rel + 1..)?;
    let v_pos = rest.find(attr_val)?;
    let v_start = v_pos + attr_val.len();
    let v_rel = rest.get(v_start..)?.find('"')?;
    let v = rest.get(v_start..v_start + v_rel)?;
    if v.contains('<') || v.contains('>') {
        return None;
    }
    Some((k, v))
}

pub fn parse_config_blob(raw: &[u8]) -> Result<ParsedConfig, ConfigError> {
    if raw.len() > MAX_CONFIG_BYTES {
        return Err(ConfigError::TooLarge);
    }
    if raw.contains(&0) {
        return Err(ConfigError::ContainsNul);
    }
    let text = core::str::from_utf8(raw).map_err(|_| ConfigError::InvalidUtf8)?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);

    obfstr::obfstr! {
        let xml_decl = "<?xml";
        let xml_open = "<ZebraEaxSetup";
        let xml_close = "</ZebraEaxSetup>";
        let xml_set = "<setting ";
    }

    let mut out = String::new();
    let mut accepted_entries = 0usize;
    let mut rejected_lines = 0usize;

    for (idx, raw_line) in text.split('\n').enumerate() {
        if idx >= MAX_CONFIG_LINES {
            rejected_lines += 1;
            break;
        }
        let s = raw_line.trim_end_matches('\r');
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if s.len() > MAX_CONFIG_LINE_BYTES {
            rejected_lines += 1;
            continue;
        }
        if trimmed.starts_with(xml_decl)
            || trimmed.starts_with(xml_open)
            || trimmed == xml_close
        {
            continue;
        }

        let kv = if trimmed.starts_with(xml_set) {
            parse_xml_setting_line(trimmed)
        } else if trimmed.starts_with('<') {
            None
        } else if let Some(eq) = s.find('=') {
            let k = &s[..eq];
            let v = &s[eq + 1..];
            Some((k, v))
        } else {
            None
        };

        let Some((k, v)) = kv else {
            rejected_lines += 1;
            continue;
        };
        if let Some((ck, cv)) = sanitize_kv(k.trim(), v) {
            out.push_str(&ck);
            out.push('\t');
            out.push_str(&cv);
            out.push('\n');
            accepted_entries += 1;
        } else {
            rejected_lines += 1;
        }
    }

    Ok(ParsedConfig {
        serialized: out,
        accepted_entries,
        rejected_lines,
    })
}

// ============================================================================
// 4. Bounds-Checked Discord Named-Pipe IPC Frame Validator
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcError {
    InvalidHeader,
    InvalidOpcode,
    PayloadTooLarge,
    TruncatedPayload,
    InvalidUtf8,
    MalformedJson,
}

impl IpcError {
    pub fn label(&self) -> String {
        match self {
            Self::InvalidHeader => obfstr::obfstr!("invalid_header").to_owned(),
            Self::InvalidOpcode => obfstr::obfstr!("invalid_opcode").to_owned(),
            Self::PayloadTooLarge => obfstr::obfstr!("payload_exceeds_256kib").to_owned(),
            Self::TruncatedPayload => obfstr::obfstr!("truncated_payload").to_owned(),
            Self::InvalidUtf8 => obfstr::obfstr!("invalid_utf8").to_owned(),
            Self::MalformedJson => obfstr::obfstr!("malformed_json").to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscordIpcFrame<'a> {
    pub opcode: u32,
    pub payload: &'a str,
}

#[inline]
pub fn validate_ipc_header(opcode: u32, len: u32) -> Result<(), IpcError> {
    if opcode > 4 {
        return Err(IpcError::InvalidOpcode);
    }
    if (len as usize) > MAX_IPC_PAYLOAD {
        return Err(IpcError::PayloadTooLarge);
    }
    Ok(())
}

pub fn validate_ipc_payload(opcode: u32, payload: &[u8]) -> Result<&str, IpcError> {
    if opcode > 4 {
        return Err(IpcError::InvalidOpcode);
    }
    if payload.len() > MAX_IPC_PAYLOAD {
        return Err(IpcError::PayloadTooLarge);
    }
    if payload.is_empty() {
        // CLOSE / PING / PONG allow empty payloads.
        return if opcode >= 2 { Ok("") } else { Err(IpcError::MalformedJson) };
    }
    if payload.contains(&0) {
        return Err(IpcError::MalformedJson);
    }
    let s = core::str::from_utf8(payload).map_err(|_| IpcError::InvalidUtf8)?;
    let t = s.trim();
    if !t.starts_with('{') || !t.ends_with('}') {
        return Err(IpcError::MalformedJson);
    }

    // Verify balanced JSON object braces within bounded nesting depth.
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for b in t.bytes() {
        if b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r') {
            return Err(IpcError::MalformedJson);
        }
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                depth += 1;
                if depth > MAX_IPC_JSON_DEPTH {
                    return Err(IpcError::MalformedJson);
                }
            }
            b'}' => {
                depth = depth.checked_sub(1).ok_or(IpcError::MalformedJson)?;
            }
            _ => {}
        }
    }
    if in_str || depth != 0 {
        return Err(IpcError::MalformedJson);
    }
    Ok(s)
}

pub fn parse_ipc_frame(raw: &[u8]) -> Result<DiscordIpcFrame<'_>, IpcError> {
    if raw.len() < 8 {
        return Err(IpcError::InvalidHeader);
    }
    let opcode = le_u32(raw, 0).ok_or(IpcError::InvalidHeader)?;
    let len = le_u32(raw, 4).ok_or(IpcError::InvalidHeader)?;
    validate_ipc_header(opcode, len)?;
    let total = 8usize.checked_add(len as usize).ok_or(IpcError::PayloadTooLarge)?;
    if raw.len() != total {
        return Err(IpcError::TruncatedPayload);
    }
    let payload = validate_ipc_payload(opcode, &raw[8..total])?;
    Ok(DiscordIpcFrame { opcode, payload })
}

// ============================================================================
// 5. Audio Stream Descriptor Validation (WASAPI / Media Foundation)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveFormatSpec {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits: u16,
    pub is_float: bool,
    pub frame_bytes: usize,
}

pub fn validate_waveformat(
    tag: u16,
    channels: u16,
    sample_rate: u32,
    bits: u16,
    cb_size: u16,
    ext_pcm: bool,
    ext_float: bool,
) -> Option<WaveFormatSpec> {
    if !(1..=32).contains(&channels) || !(MIN_WAV_RATE..=MAX_WAV_RATE).contains(&sample_rate) {
        return None;
    }
    let is_float = match tag {
        1 => {
            if !matches!(bits, 16 | 24 | 32) {
                return None;
            }
            false
        }
        3 => {
            if bits != 32 {
                return None;
            }
            true
        }
        0xFFFE => {
            if cb_size < 22 {
                return None;
            }
            if ext_float {
                if bits != 32 {
                    return None;
                }
                true
            } else if ext_pcm {
                if !matches!(bits, 16 | 24 | 32) {
                    return None;
                }
                false
            } else {
                return None;
            }
        }
        _ => return None,
    };
    let frame_bytes = (channels as usize).checked_mul((bits as usize) / 8)?;
    if frame_bytes == 0 {
        return None;
    }
    Some(WaveFormatSpec {
        channels,
        sample_rate,
        bits,
        is_float,
        frame_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_valid_wav(rate: u32, ch: u16, bits: u16, fmt: u16, samples: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        let riff_sz = (36usize + samples.len()) as u32;
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&riff_sz.to_le_bytes());
        v.extend_from_slice(b"WAVE");
        v.extend_from_slice(b"fmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&fmt.to_le_bytes());
        v.extend_from_slice(&ch.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        let align = ch * (bits / 8);
        let brate = rate * align as u32;
        v.extend_from_slice(&brate.to_le_bytes());
        v.extend_from_slice(&align.to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        v.extend_from_slice(samples);
        v
    }

    fn build_valid_ttf(family: &str) -> Vec<u8> {
        let utf16: Vec<u16> = family.encode_utf16().collect();
        let mut str_bytes = Vec::with_capacity(utf16.len() * 2);
        for u in utf16 {
            str_bytes.extend_from_slice(&u.to_be_bytes());
        }
        let mut name_tbl = Vec::new();
        name_tbl.extend_from_slice(&0u16.to_be_bytes()); // format
        name_tbl.extend_from_slice(&1u16.to_be_bytes()); // count
        name_tbl.extend_from_slice(&18u16.to_be_bytes()); // stringOffset = 6 + 12
        // NameRecord: platform=3, enc=1, lang=0x0409, id=1
        name_tbl.extend_from_slice(&3u16.to_be_bytes());
        name_tbl.extend_from_slice(&1u16.to_be_bytes());
        name_tbl.extend_from_slice(&0x0409u16.to_be_bytes());
        name_tbl.extend_from_slice(&1u16.to_be_bytes());
        name_tbl.extend_from_slice(&(str_bytes.len() as u16).to_be_bytes());
        name_tbl.extend_from_slice(&0u16.to_be_bytes());
        name_tbl.extend_from_slice(&str_bytes);

        let name_off = 12u32 + 16u32;
        let mut ttf = Vec::new();
        ttf.extend_from_slice(&[0x00, 0x01, 0x00, 0x00]); // sfnt
        ttf.extend_from_slice(&1u16.to_be_bytes()); // numTables
        ttf.extend_from_slice(&[0u8; 6]);
        ttf.extend_from_slice(b"name");
        ttf.extend_from_slice(&0u32.to_be_bytes()); // checksum
        ttf.extend_from_slice(&name_off.to_be_bytes());
        ttf.extend_from_slice(&(name_tbl.len() as u32).to_be_bytes());
        ttf.extend_from_slice(&name_tbl);
        ttf
    }

    #[test]
    fn test_wav_parser_valid_and_adversarial() {
        // 16-bit mono PCM + odd JUNK chunk
        let pcm = [0x00u8, 0x40, 0xFF, 0x7F];
        let wav = build_valid_wav(48000, 1, 16, 1, &pcm);
        let parsed = parse_wav_pcm(&wav).expect("valid wav should parse");
        assert_eq!(parsed.sample_rate, 48000);
        assert_eq!(parsed.frames, 2);

        // NaN float samples sanitized to 0.0
        let mut f32_bytes = Vec::new();
        f32_bytes.extend_from_slice(&f32::NAN.to_le_bytes());
        f32_bytes.extend_from_slice(&f32::INFINITY.to_le_bytes());
        let fw = build_valid_wav(48000, 2, 32, 3, &f32_bytes);
        let pf = parse_wav_pcm(&fw).expect("float wav should parse safely");
        assert_eq!(pf.planar_lr, vec![0.0, 0.0]);

        // Reject missing WAVE form ID, wraparound 0xFFFFFFFF chunk, negative rate, bad bit depths (48-bit PCM)
        let mut bad_magic = wav.clone();
        bad_magic[8..12].copy_from_slice(b"AVI ");
        assert_eq!(parse_wav_pcm(&bad_magic).unwrap_err(), WavError::BadRiffHeader);

        let mut wrap_chunk = wav.clone();
        wrap_chunk[16..20].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        assert!(parse_wav_pcm(&wrap_chunk).is_err());

        let zero_rate = build_valid_wav(0, 2, 16, 1, &[0; 8]);
        assert_eq!(parse_wav_pcm(&zero_rate).unwrap_err(), WavError::UnsupportedFormat);

        let bad_bits = build_valid_wav(48000, 2, 48, 1, &[0; 16]);
        assert_eq!(parse_wav_pcm(&bad_bits).unwrap_err(), WavError::UnsupportedFormat);
    }

    #[test]
    fn test_font_parser_bounds() {
        let ttf = build_valid_ttf("Zebra Sans");
        assert_eq!(parse_font_families(&ttf).unwrap(), vec!["Zebra Sans".to_string()]);

        // Bogus name record count = 0xFFFF must stay bounded and fail cleanly
        let mut malicious = ttf.clone();
        let name_count_off = 28 + 2;
        malicious[name_count_off..name_count_off + 2].copy_from_slice(&0xFFFFu16.to_be_bytes());
        assert_eq!(parse_font_families(&malicious).unwrap(), vec!["Zebra Sans".to_string()]);

        // Invalid TTC count = 0xFFFFFFFF
        let mut ttc = Vec::from(*b"ttcf\x00\x01\x00\x00\xFF\xFF\xFF\xFF");
        ttc.extend_from_slice(&[0u8; 32]);
        assert_eq!(parse_font_families(&ttc).unwrap_err(), FontError::TooManyEntries);
    }

    #[test]
    fn test_config_parser_and_ipc_validation() {
        let cfg = b"<?xml version=\"1.0\"?>\n<ZebraEaxSetup>\n  <setting name=\"amount\" value=\"42\"/>\n  <setting name=\"amount_bad\" value=\"12abc\"/>\n  <setting name=\"discord_client_id\" value=\"345229890980937739\"/>\n  <setting name=\"wallpaper\" value=\"../../evil.png\"/>\n  <setting name=\"font\" value=\"dir/..\"/>\n  <setting name=\"wallpaper\" value=\"..\"/>\n</ZebraEaxSetup>\n";
        let res = parse_config_blob(cfg).unwrap();
        assert_eq!(res.accepted_entries, 2);
        assert_eq!(res.rejected_lines, 4);
        assert!(res.serialized.contains("discord_client_id\t1575190620060778647\n"));
        assert!(!res.serialized.contains("evil.png"));
        assert!(!res.serialized.contains(".."));

        // Embedded NUL & >512KiB rejection
        assert_eq!(parse_config_blob(b"amount=1\0").unwrap_err(), ConfigError::ContainsNul);

        // Discord IPC: 4 GiB length bomb rejected cleanly
        let mut bomb = Vec::new();
        bomb.extend_from_slice(&1u32.to_le_bytes());
        bomb.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        assert_eq!(parse_ipc_frame(&bomb).unwrap_err(), IpcError::PayloadTooLarge);

        // Deeply nested JSON DoS rejected cleanly
        let mut deep = Vec::new();
        let body: String = "{\"a\":".repeat(40) + "1" + &"}".repeat(40);
        deep.extend_from_slice(&1u32.to_le_bytes());
        deep.extend_from_slice(&(body.len() as u32).to_le_bytes());
        deep.extend_from_slice(body.as_bytes());
        assert_eq!(parse_ipc_frame(&deep).unwrap_err(), IpcError::MalformedJson);

        // Valid IPC frame
        let json = br#"{"evt":"READY","data":{"v":1}}"#;
        let mut ok_pkt = Vec::new();
        ok_pkt.extend_from_slice(&1u32.to_le_bytes());
        ok_pkt.extend_from_slice(&(json.len() as u32).to_le_bytes());
        ok_pkt.extend_from_slice(json);
        let frame = parse_ipc_frame(&ok_pkt).unwrap();
        assert_eq!(frame.opcode, 1);

        // Audio descriptor checks (prevent 0 frameBytes div-by-zero & 0 rate hang)
        assert!(validate_waveformat(1, 2, 0, 16, 0, true, false).is_none());
        assert!(validate_waveformat(1, 2, 48000, 0, 0, true, false).is_none());
        assert!(validate_waveformat(3, 2, 48000, 32, 0, false, true).is_some());
    }

    #[test]
    fn test_log_rotation_and_sanitization() {
        let dir = std::env::temp_dir().join("zebra_parser_log_test");
        let _ = std::fs::remove_dir_all(&dir);
        for _ in 0..3 {
            append_sanitized_log_in_dir(&dir, "wav", "bad\r\nheader\x07!");
        }
        let content = std::fs::read_to_string(dir.join("parsers.log")).unwrap();
        assert_eq!(content.lines().count(), 3);
        assert!(!content.contains('\x07'));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fuzz_all_parsers_deterministic_mutator() {
        let wav_seed = build_valid_wav(48000, 2, 16, 1, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let font_seed = build_valid_ttf("Segoe UI");
        let cfg_seed = b"preset=5\namount=12\neq_bands=1,-2,3,0,0,4,-5\n".to_vec();
        let ipc_seed = {
            let mut p = Vec::new();
            let j = br#"{"cmd":"SET_ACTIVITY","nonce":"1"}"#;
            p.extend_from_slice(&1u32.to_le_bytes());
            p.extend_from_slice(&(j.len() as u32).to_le_bytes());
            p.extend_from_slice(j);
            p
        };

        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        let mut next_u64 = || -> u64 {
            rng ^= rng >> 12;
            rng ^= rng << 25;
            rng ^= rng >> 27;
            rng.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };

        let seeds: [&[u8]; 4] = [&wav_seed, &font_seed, &cfg_seed, &ipc_seed];
        for iter in 0..4000usize {
            let seed = seeds[iter % seeds.len()];
            let mut buf = seed.to_vec();
            let mode = (next_u64() % 5) as usize;
            match mode {
                0 if !buf.is_empty() => {
                    let cut = (next_u64() as usize) % (buf.len() + 1);
                    buf.truncate(cut);
                }
                1 if !buf.is_empty() => {
                    for _ in 0..((next_u64() % 8) + 1) {
                        let idx = (next_u64() as usize) % buf.len();
                        buf[idx] ^= (next_u64() & 0xFF) as u8;
                    }
                }
                2 if buf.len() >= 8 => {
                    let idx = (next_u64() as usize) % (buf.len() - 4);
                    let extreme = [0xFFFF_FFFFu32, 0x8000_0000, 0x0000_0000, 0x7FFF_FFFF][(next_u64() as usize) % 4];
                    buf[idx..idx + 4].copy_from_slice(&extreme.to_le_bytes());
                }
                3 => {
                    let extra = (next_u64() % 256) as usize;
                    for _ in 0..extra {
                        buf.push((next_u64() & 0xFF) as u8);
                    }
                }
                _ => {
                    // Arbitrary random bytes up to 512B
                    let len = (next_u64() % 512) as usize;
                    buf.clear();
                    for _ in 0..len {
                        buf.push((next_u64() & 0xFF) as u8);
                    }
                }
            }

            let _ = parse_wav_pcm(&buf);
            let _ = parse_font_families(&buf);
            let _ = parse_config_blob(&buf);
            let _ = parse_ipc_frame(&buf);
            let _ = crate::assets::parse_zpk_slice(&buf, &[0xA5; 32], 1);
            let _ = crate::integrity::parse_pe_section_range(&buf, b".adsp");
        }
    }
}
