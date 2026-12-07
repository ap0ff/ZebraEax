// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

use core::mem::{align_of, size_of};
use core::ptr;

use crate::assets;
use crate::dsp::{eq, expander_gate, mixing, spatial_3d};
use crate::parsers;

#[inline]
fn ptr_aligned<T>(p: *const T) -> bool {
    !p.is_null() && (p as usize) % align_of::<T>() == 0
}

#[inline]
fn mut_ptr_aligned<T>(p: *mut T) -> bool {
    !p.is_null() && (p as usize) % align_of::<T>() == 0
}

#[inline]
unsafe fn ref_from_ptr<'a, T>(p: *const T) -> Option<&'a T> {
    if ptr_aligned(p) { Some(&*p) } else { None }
}

#[inline]
unsafe fn mut_from_ptr<'a, T>(p: *mut T) -> Option<&'a mut T> {
    if mut_ptr_aligned(p) { Some(&mut *p) } else { None }
}

#[inline]
unsafe fn pair_mut_non_aliasing<'a, T>(l: *mut T, r: *mut T) -> Option<(&'a mut T, &'a mut T)> {
    if mut_ptr_aligned(l) && mut_ptr_aligned(r) && l != r {
        Some((&mut *l, &mut *r))
    } else {
        None
    }
}

#[inline]
fn checked_slice_len<T>(len: i32) -> Option<(usize, usize)> {
    if len <= 0 {
        return None;
    }
    let ulen = len as usize;
    let bytes = ulen.checked_mul(size_of::<T>())?;
    if bytes > (isize::MAX as usize) {
        return None;
    }
    Some((ulen, bytes))
}

#[inline]
unsafe fn slice_from_raw_checked<'a, T>(p: *const T, len: i32) -> Option<&'a [T]> {
    let (ulen, _) = checked_slice_len::<T>(len)?;
    ptr_aligned(p).then(|| core::slice::from_raw_parts(p, ulen))
}

#[inline]
unsafe fn slice_mut_checked<'a, T>(p: *mut T, len: i32) -> Option<&'a mut [T]> {
    let (ulen, _) = checked_slice_len::<T>(len)?;
    mut_ptr_aligned(p).then(|| core::slice::from_raw_parts_mut(p, ulen))
}

#[inline]
unsafe fn map_block_in_or_out(inp: *const f32, out: *mut f32, n: i32, mut f: impl FnMut(f32) -> f32) {
    let Some((_, bytes)) = checked_slice_len::<f32>(n) else { return; };
    if inp as usize == out as usize {
        if let Some(dst) = slice_mut_checked(out, n) {
            for v in dst.iter_mut() {
                *v = f(*v);
            }
        }
    } else if disjoint_ranges(inp as usize, out as usize, bytes) {
        if let (Some(src), Some(dst)) = (slice_from_raw_checked(inp, n), slice_mut_checked(out, n)) {
            for (sv, dv) in src.iter().zip(dst.iter_mut()) {
                *dv = f(*sv);
            }
        }
    }
}

#[inline]
fn disjoint_ranges(a: usize, b: usize, bytes: usize) -> bool {
    match (a.checked_add(bytes), b.checked_add(bytes)) {
        (Some(ae), Some(be)) => ae <= b || be <= a,
        _ => false,
    }
}

#[inline]
unsafe fn slice_pair_mut_checked<'a, T>(l: *mut T, r: *mut T, len: i32) -> Option<(&'a mut [T], &'a mut [T])> {
    if len <= 0 || !mut_ptr_aligned(l) || !mut_ptr_aligned(r) {
        return None;
    }
    let ulen = len as usize;
    let bytes = ulen.checked_mul(size_of::<T>())?;
    if bytes > (isize::MAX as usize) || !disjoint_ranges(l as usize, r as usize, bytes) {
        return None;
    }
    Some((core::slice::from_raw_parts_mut(l, ulen), core::slice::from_raw_parts_mut(r, ulen)))
}

// --- Spatial 3D FFI ---
#[no_mangle]
pub unsafe extern "C" fn zebra_rs_spatial_prepare(s: *mut spatial_3d::RsSpatial3D, fs: i32) {
    // SAFETY: `mut_from_ptr` enforces non-null and alignment on `s`.
    if let Some(st) = mut_from_ptr(s) {
        st.prepare(fs);
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_spatial_process(
    s: *mut spatial_3d::RsSpatial3D,
    l: *mut f32,
    r: *mut f32,
    pan_val: i32,
    mode: i32,
    orbit_speed_hz: f32,
) {
    // SAFETY: Enforces distinct non-null aligned pointers for `s`, `l`, and `r`.
    if let (Some(st), Some((lv, rv))) = (mut_from_ptr(s), pair_mut_non_aliasing(l, r)) {
        st.process(lv, rv, pan_val, mode, orbit_speed_hz);
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_spatial_process_block(
    s: *mut spatial_3d::RsSpatial3D,
    l: *mut f32,
    r: *mut f32,
    n: i32,
    pan_val: i32,
    mode: i32,
    orbit_speed_hz: f32,
) {
    if pan_val == 0 && mode == spatial_3d::PAN_MODE_STEREO {
        return;
    }
    // SAFETY: Enforces non-null aligned `s` and disjoint non-overlapping `l`/`r` buffers.
    if let (Some(st), Some((ls, rs))) = (mut_from_ptr(s), slice_pair_mut_checked(l, r, n)) {
        for (lv, rv) in ls.iter_mut().zip(rs.iter_mut()) {
            st.process(lv, rv, pan_val, mode, orbit_speed_hz);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_spatial_process_interleaved(
    s: *mut spatial_3d::RsSpatial3D,
    lr: *mut f32,
    n: i32,
    pan_val: i32,
    mode: i32,
    orbit_speed_hz: f32,
) {
    if pan_val == 0 && mode == spatial_3d::PAN_MODE_STEREO {
        return;
    }
    let Some(total) = n.checked_mul(2) else { return; };
    // SAFETY: Enforces valid interleaved buffer length `2 * n` with zero integer overflow.
    if let (Some(st), Some(sl)) = (mut_from_ptr(s), slice_mut_checked(lr, total)) {
        for pair in sl.chunks_exact_mut(2) {
            if let [lv, rv] = pair {
                st.process(lv, rv, pan_val, mode, orbit_speed_hz);
            }
        }
    }
}

// --- Mixing & Dynamics FFI ---
#[no_mangle] pub extern "C" fn zebra_rs_softclip_bend(v: f32) -> f32 { mixing::softclip_bend(v) }
#[no_mangle] pub extern "C" fn zebra_rs_amount_core(amt: i32) -> f32 { mixing::amount_core(amt) }
#[no_mangle] pub extern "C" fn zebra_rs_amount_dry(amt: i32) -> f32 { mixing::amount_dry(amt) }
#[no_mangle] pub extern "C" fn zebra_rs_amount_dry_cut_db(amt: i32) -> f32 { mixing::amount_dry_cut_db(amt) }
#[no_mangle] pub extern "C" fn zebra_rs_amount_slap(amt: i32) -> f32 { mixing::amount_slap(amt) }
#[no_mangle] pub extern "C" fn zebra_rs_amount_slap_delay(fs: i32, amt: i32) -> i32 { mixing::amount_slap_delay(fs, amt) }
#[no_mangle] pub extern "C" fn zebra_rs_audio_engine_watermark() -> u32 { mixing::audio_engine_watermark_bytes() }

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_cmss_prepare(c: *mut mixing::RsCmss3D, fs: i32) {
    // SAFETY: `mut_from_ptr` checks non-null and struct alignment.
    if let Some(st) = mut_from_ptr(c) { st.prepare(fs); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_cmss_process(c: *mut mixing::RsCmss3D, l: *mut f32, r: *mut f32) {
    // SAFETY: Checks aligned `c` and non-aliasing mutable `l`, `r`.
    if let (Some(st), Some((lv, rv))) = (mut_from_ptr(c), pair_mut_non_aliasing(l, r)) { st.process(lv, rv); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_micdrive_set(d: *mut mixing::RsMicDrive, fader: i32) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(d) { st.set(fader); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_micdrive_gain(d: *const mixing::RsMicDrive) -> f32 {
    // SAFETY: `ref_from_ptr` checks non-null and alignment.
    if let Some(st) = ref_from_ptr(d) { st.gain() } else { 1.0 }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_micdrive_process(d: *const mixing::RsMicDrive, x: f32) -> f32 {
    // SAFETY: `ref_from_ptr` checks non-null and alignment.
    if let Some(st) = ref_from_ptr(d) { st.process(x) } else { x }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_mictone_prepare(
    t: *mut mixing::RsMicTone, fs: i32, low_db: f64, low_hz: f64, dip_db: f64, dip_hz: f64, dip_q: f64,
) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(t) { st.prepare(fs, low_db, low_hz, dip_db, dip_hz, dip_q); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_mictone_process(t: *mut mixing::RsMicTone, x: f32) -> f32 {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(t) { st.process(x) } else { x }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_subsonic_prepare(s: *mut mixing::RsSubsonic, fs: i32) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(s) { st.prepare(fs); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_subsonic_process(s: *mut mixing::RsSubsonic, x: f32) -> f32 {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(s) { st.process(x) } else { x }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_sendlevel_prepare(s: *mut mixing::RsSendLevel, fs: i32, th_db: f32, ratio: f32) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(s) { st.prepare(fs, th_db, ratio); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_sendlevel_process(s: *mut mixing::RsSendLevel, x: f32) -> f32 {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(s) { st.process(x) } else { 1.0 }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_stepback_prepare(s: *mut mixing::RsStepBack, fs: i32, ring_sec: f64) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(s) { st.prepare(fs, ring_sec); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_stepback_reset(s: *mut mixing::RsStepBack) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(s) { st.reset(); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_stepback_idle(s: *mut mixing::RsStepBack, n: i32) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(s) { st.idle(n); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_stepback_cut_db(s: *mut mixing::RsStepBack, want_db: f32, samples: *const f32, n: i32) -> f32 {
    // SAFETY: `mut_from_ptr` and `slice_from_raw_checked` guarantee non-null, aligned, bounded slice.
    if let Some(st) = mut_from_ptr(s) {
        if let Some(sl) = slice_from_raw_checked(samples, n) {
            return st.cut_db(want_db, sl);
        }
        return st.cut_db(want_db, &[]);
    }
    want_db
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_wetpeak_prepare_default(w: *mut mixing::RsWetPeak, fs: i32) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(w) { st.prepare_default(fs); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_wetpeak_process(w: *mut mixing::RsWetPeak, l: *mut f32, r: *mut f32) {
    // SAFETY: Checks aligned `w` and distinct non-null aligned `l`, `r`.
    if let (Some(st), Some((lv, rv))) = (mut_from_ptr(w), pair_mut_non_aliasing(l, r)) { st.process(lv, rv); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_softclip_bend_block(l: *mut f32, r: *mut f32, n: i32) {
    // SAFETY: Checks disjoint non-null aligned slices of size `n`.
    if let Some((ls, rs)) = slice_pair_mut_checked(l, r, n) {
        for (lv, rv) in ls.iter_mut().zip(rs.iter_mut()) {
            *lv = mixing::softclip_bend(*lv);
            *rv = mixing::softclip_bend(*rv);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_softclip_bend_interleaved(lr: *mut f32, n: i32) {
    let Some(total) = n.checked_mul(2) else { return; };
    // SAFETY: Checks aligned slice `2 * n` without overflow.
    if let Some(sl) = slice_mut_checked(lr, total) {
        for v in sl.iter_mut() {
            *v = mixing::softclip_bend(*v);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_cmss_process_block(c: *mut mixing::RsCmss3D, l: *mut f32, r: *mut f32, n: i32) {
    // SAFETY: Checks aligned `c` and disjoint slices `ls`/`rs`.
    if let (Some(st), Some((ls, rs))) = (mut_from_ptr(c), slice_pair_mut_checked(l, r, n)) {
        for (lv, rv) in ls.iter_mut().zip(rs.iter_mut()) {
            st.process(lv, rv);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_cmss_process_interleaved(c: *mut mixing::RsCmss3D, lr: *mut f32, n: i32) {
    let Some(total) = n.checked_mul(2) else { return; };
    // SAFETY: Checks aligned `c` and slice `2 * n`.
    if let (Some(st), Some(sl)) = (mut_from_ptr(c), slice_mut_checked(lr, total)) {
        for pair in sl.chunks_exact_mut(2) {
            if let [lv, rv] = pair {
                st.process(lv, rv);
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_micdrive_process_interleaved(d: *const mixing::RsMicDrive, lr: *mut f32, n: i32) {
    let Some(total) = n.checked_mul(2) else { return; };
    // SAFETY: Checks aligned `d` and slice `2 * n`.
    if let Some(st) = ref_from_ptr(d) {
        if st.bend <= 0.0 {
            return;
        }
        if let Some(sl) = slice_mut_checked(lr, total) {
            for v in sl.iter_mut() {
                *v = (*v * st.bend).tanh() / st.bend;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_mictone_process_block(t: *mut mixing::RsMicTone, buf: *mut f32, n: i32) {
    // SAFETY: Checks aligned `t` and slice `buf` of length `n`.
    if let Some(st) = mut_from_ptr(t) {
        if st.on == 0 || (st.low.on == 0 && st.dip.on == 0) {
            return;
        }
        if let Some(sl) = slice_mut_checked(buf, n) {
            for v in sl.iter_mut() {
                *v = st.process(*v);
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_subsonic_process_block(s: *mut mixing::RsSubsonic, inp: *const f32, out: *mut f32, n: i32) {
    // SAFETY: `map_block_in_or_out` verifies in-place equality or disjoint non-aliasing slices.
    if let Some(st) = mut_from_ptr(s) {
        map_block_in_or_out(inp, out, n, |v| st.process(v));
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_sendlevel_process_block(s: *mut mixing::RsSendLevel, inp: *const f32, out: *mut f32, n: i32, core_on: bool) {
    // SAFETY: `map_block_in_or_out` verifies in-place equality or disjoint non-aliasing slices.
    if let Some(st) = mut_from_ptr(s) {
        map_block_in_or_out(inp, out, n, |v| {
            let y = st.process(v);
            if core_on { y } else { 1.0 }
        });
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_wetpeak_process_block(w: *mut mixing::RsWetPeak, l: *mut f32, r: *mut f32, n: i32) {
    // SAFETY: Enforces aligned `w` and disjoint non-null slices `l`, `r`.
    if let (Some(st), Some((ls, rs))) = (mut_from_ptr(w), slice_pair_mut_checked(l, r, n)) {
        for (lv, rv) in ls.iter_mut().zip(rs.iter_mut()) {
            st.process(lv, rv);
        }
    }
}

// --- EQ & BassBoost FFI (core runtime integrity .adsp block) ---
#[no_mangle] pub extern "C" fn zebra_rs_bass_boost_for(mic_gain_db: f64) -> f64 { eq::RsBassBoost::boost_for(mic_gain_db) }

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_bass_prepare(b: *mut eq::RsBassBoost, fs: f64) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(b) { st.prepare(fs); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_bass_set(b: *mut eq::RsBassBoost, db: f64) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(b) { st.set(db); }
}

#[no_mangle]
#[inline(never)]
#[link_section = ".adsp"]
pub unsafe extern "C" fn zebra_rs_bass_process(b: *mut eq::RsBassBoost, l: *mut f32, r: *mut f32) {
    // SAFETY: Enforces aligned `b` and non-aliasing `l`, `r` inside pure-math `.adsp` section.
    if let (Some(st), Some((lv, rv))) = (mut_from_ptr(b), pair_mut_non_aliasing(l, r)) {
        st.process(lv, rv);
    }
}

#[no_mangle]
#[inline(never)]
#[link_section = ".adsp"]
pub unsafe extern "C" fn zebra_rs_bass_run(b: *mut eq::RsBassBoost, x: f32) -> f32 {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(b) { st.run(x) } else { x }
}

#[no_mangle]
#[inline(never)]
#[link_section = ".adsp"]
pub unsafe extern "C" fn zebra_rs_bass_run_block(b: *mut eq::RsBassBoost, buf: *mut f32, n: i32) {
    // SAFETY: Checks aligned `b` and bounded `buf` slice of length `n`.
    if let Some(st) = mut_from_ptr(b) {
        if st.db == 0.0 {
            return;
        }
        if let Some(sl) = slice_mut_checked(buf, n) {
            for v in sl.iter_mut() {
                *v = st.l.run(*v);
            }
        }
    }
}

#[no_mangle]
#[inline(never)]
#[link_section = ".adsp"]
pub unsafe extern "C" fn zebra_rs_bass_process_block(b: *mut eq::RsBassBoost, l: *mut f32, r: *mut f32, n: i32) {
    // SAFETY: Checks aligned `b` and disjoint `l`, `r` slices of length `n`.
    if let Some(st) = mut_from_ptr(b) {
        if st.db == 0.0 {
            return;
        }
        if let Some((ls, rs)) = slice_pair_mut_checked(l, r, n) {
            for (lv, rv) in ls.iter_mut().zip(rs.iter_mut()) {
                *lv = st.l.run(*lv);
                *rv = st.r.run(*rv);
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_eq_prepare(eqp: *mut eq::RsGraphicEQ, fs: f64) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(eqp) { st.prepare(fs); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_eq_set(eqp: *mut eq::RsGraphicEQ, bands: *const i32, level: i32) {
    // SAFETY: Checks aligned `eqp` and valid 7-element aligned `bands` slice before indexing.
    if let Some(st) = mut_from_ptr(eqp) {
        if let Some(sl) = slice_from_raw_checked(bands, eq::EQ_BANDS as i32) {
            if let [b0, b1, b2, b3, b4, b5, b6] = *sl {
                st.set(&[b0, b1, b2, b3, b4, b5, b6], level);
            }
        }
    }
}

#[no_mangle]
#[inline(never)]
#[link_section = ".adsp"]
pub unsafe extern "C" fn zebra_rs_eq_process(eqp: *mut eq::RsGraphicEQ, l: *mut f32, r: *mut f32) {
    // SAFETY: Enforces aligned `eqp` and non-aliasing `l`, `r`.
    if let (Some(st), Some((lv, rv))) = (mut_from_ptr(eqp), pair_mut_non_aliasing(l, r)) {
        st.process(lv, rv);
    }
}

#[no_mangle]
#[inline(never)]
#[link_section = ".adsp"]
pub unsafe extern "C" fn zebra_rs_eq_process_block(eqp: *mut eq::RsGraphicEQ, l: *mut f32, r: *mut f32, n: i32) {
    // SAFETY: Checks aligned `eqp` and disjoint `l`, `r` slices of length `n`.
    if let Some(st) = mut_from_ptr(eqp) {
        if st.is_flat() {
            return;
        }
        if let Some((ls, rs)) = slice_pair_mut_checked(l, r, n) {
            st.process_block(ls, rs);
        }
    }
}

#[no_mangle]
#[inline(never)]
#[link_section = ".adsp"]
pub unsafe extern "C" fn zebra_rs_eq_process_interleaved(eqp: *mut eq::RsGraphicEQ, lr: *mut f32, n: i32) {
    let Some(total) = n.checked_mul(2) else { return; };
    // SAFETY: Checks aligned `eqp` and slice `2 * n` without overflow.
    if let Some(st) = mut_from_ptr(eqp) {
        if st.is_flat() {
            return;
        }
        if let Some(sl) = slice_mut_checked(lr, total) {
            st.process_interleaved(sl);
        }
    }
}

// --- Expander / Gate FFI ---
#[no_mangle] pub extern "C" fn zebra_rs_gate_level_threshold_db(level: i32) -> f64 { expander_gate::gate_level_threshold_db(level) }
#[no_mangle] pub extern "C" fn zebra_rs_gate_level_slope(level: i32) -> f64 { expander_gate::gate_level_slope(level) }

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_gate_prepare(g: *mut expander_gate::RsExpanderGate, rate: f64) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(g) { st.prepare(rate); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_gate_configure(g: *mut expander_gate::RsExpanderGate, s: *const expander_gate::RsGateShape) {
    // SAFETY: `mut_from_ptr` and `ref_from_ptr` check non-null and alignment.
    if let (Some(st), Some(sh)) = (mut_from_ptr(g), ref_from_ptr(s)) { st.configure(sh); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_gate_reset(g: *mut expander_gate::RsExpanderGate) {
    // SAFETY: `mut_from_ptr` checks non-null and alignment.
    if let Some(st) = mut_from_ptr(g) { st.reset(); }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_gate_process(g: *mut expander_gate::RsExpanderGate, buf: *mut f32, n: i32) {
    // SAFETY: `mut_from_ptr` and `slice_mut_checked` verify valid buffer length `n`.
    if let (Some(st), Some(sl)) = (mut_from_ptr(g), slice_mut_checked(buf, n)) {
        st.process(sl);
    }
}

// --- Encrypted Asset Unpack FFI ---
#[no_mangle]
pub unsafe extern "C" fn zebra_rs_unpack_asset(id: u32, out_len: *mut usize) -> *mut u8 {
    // SAFETY: Requires valid aligned `out_len` before allocating so C++ always receives the byte count to free.
    if !mut_ptr_aligned(out_len) {
        return ptr::null_mut();
    }
    *out_len = 0;
    let Some(data) = assets::unpack_asset_to_vec(id) else {
        return ptr::null_mut();
    };
    let len = data.len();
    if len == 0 {
        return ptr::null_mut();
    }
    let raw_ptr = Box::into_raw(data.into_boxed_slice()) as *mut u8;
    *out_len = len;
    raw_ptr
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_free_asset(ptr_buf: *mut u8, len: usize) {
    if ptr_buf.is_null() || len == 0 {
        return;
    }
    // SAFETY: `ptr_buf` and `len` originate strictly from `zebra_rs_unpack_asset`; scrubs memory before drop.
    let slice = core::slice::from_raw_parts_mut(ptr_buf, len);
    for b in slice.iter_mut() {
        ptr::write_volatile(b, 0);
    }
    let _ = Box::from_raw(core::ptr::slice_from_raw_parts_mut(ptr_buf, len));
}

#[inline]
unsafe fn slice_bytes_checked<'a>(p: *const u8, len: usize) -> Option<&'a [u8]> {
    if p.is_null() || len == 0 || len > (isize::MAX as usize) {
        return None;
    }
    Some(core::slice::from_raw_parts(p, len))
}

// --- Untrusted Input Parsers FFI ---
#[no_mangle]
pub unsafe extern "C" fn zebra_rs_parse_wav(
    bytes: *const u8,
    len: usize,
    out_frames: *mut usize,
    out_rate: *mut i32,
) -> *mut f32 {
    // SAFETY: Requires aligned output pointers up front so callers never receive an unowned allocation without its length.
    if mut_ptr_aligned(out_frames) {
        *out_frames = 0;
    } else {
        return ptr::null_mut();
    }
    if mut_ptr_aligned(out_rate) {
        *out_rate = 0;
    } else {
        return ptr::null_mut();
    }
    let Some(raw) = slice_bytes_checked(bytes, len) else {
        obfstr::obfstr! { let k = "wav"; let d = "null_or_empty"; }
        parsers::log_rejected_input(k, d);
        return ptr::null_mut();
    };
    match parsers::parse_wav_pcm(raw) {
        Ok(wav) => {
            *out_frames = wav.frames;
            *out_rate = wav.sample_rate as i32;
            Box::into_raw(wav.planar_lr.into_boxed_slice()) as *mut f32
        }
        Err(e) => {
            obfstr::obfstr! { let k = "wav"; }
            let d = e.label();
            parsers::log_rejected_input(k, &d);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_free_f32(ptr_buf: *mut f32, count: usize) {
    if !mut_ptr_aligned(ptr_buf) || count == 0 || count > (isize::MAX as usize / size_of::<f32>()) {
        return;
    }
    // SAFETY: `ptr_buf` and `count` originate strictly from `zebra_rs_parse_wav`.
    let _ = Box::from_raw(core::ptr::slice_from_raw_parts_mut(ptr_buf, count));
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_extract_font_families(
    bytes: *const u8,
    len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    // SAFETY: Requires valid aligned `out_len` before allocating returned buffer.
    if !mut_ptr_aligned(out_len) {
        return ptr::null_mut();
    }
    *out_len = 0;
    let Some(raw) = slice_bytes_checked(bytes, len) else {
        obfstr::obfstr! { let k = "font"; let d = "null_or_empty"; }
        parsers::log_rejected_input(k, d);
        return ptr::null_mut();
    };
    match parsers::parse_font_families(raw) {
        Ok(list) => {
            if list.is_empty() {
                return ptr::null_mut();
            }
            let joined = list.join("\n").into_bytes();
            *out_len = joined.len();
            Box::into_raw(joined.into_boxed_slice()) as *mut u8
        }
        Err(e) => {
            obfstr::obfstr! { let k = "font"; }
            let d = e.label();
            parsers::log_rejected_input(k, &d);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_free_bytes(ptr_buf: *mut u8, len: usize) {
    if ptr_buf.is_null() || len == 0 || len > (isize::MAX as usize) {
        return;
    }
    // SAFETY: `ptr_buf` and `len` originate from `zebra_rs_extract_font_families` or `zebra_rs_parse_config`.
    let _ = Box::from_raw(core::ptr::slice_from_raw_parts_mut(ptr_buf, len));
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_parse_config(
    bytes: *const u8,
    len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    // SAFETY: Requires valid aligned `out_len` before allocating serialized buffer.
    if !mut_ptr_aligned(out_len) {
        return ptr::null_mut();
    }
    *out_len = 0;
    let Some(raw) = slice_bytes_checked(bytes, len) else {
        return ptr::null_mut();
    };
    match parsers::parse_config_blob(raw) {
        Ok(cfg) => {
            if cfg.rejected_lines > 0 {
                obfstr::obfstr! { let k = "config_lines"; let d = "skipped_malformed_lines"; }
                parsers::log_rejected_input(k, d);
            }
            if cfg.serialized.is_empty() {
                return ptr::null_mut();
            }
            let data = cfg.serialized.into_bytes();
            *out_len = data.len();
            Box::into_raw(data.into_boxed_slice()) as *mut u8
        }
        Err(e) => {
            obfstr::obfstr! { let k = "config"; }
            let d = e.label();
            parsers::log_rejected_input(k, &d);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn zebra_rs_ipc_check_header(opcode: u32, len: u32) -> bool {
    match parsers::validate_ipc_header(opcode, len) {
        Ok(()) => true,
        Err(e) => {
            obfstr::obfstr! { let k = "discord_ipc"; }
            let d = e.label();
            parsers::log_rejected_input(k, &d);
            false
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn zebra_rs_ipc_check_payload(opcode: u32, bytes: *const u8, len: usize) -> bool {
    // SAFETY: Allows empty slice when `len == 0` (checked by `validate_ipc_payload` for CLOSE/PING/PONG).
    let slice = if len == 0 {
        &[][..]
    } else if let Some(s) = slice_bytes_checked(bytes, len) {
        s
    } else {
        obfstr::obfstr! { let k = "discord_ipc"; let d = "null_payload"; }
        parsers::log_rejected_input(k, d);
        return false;
    };
    match parsers::validate_ipc_payload(opcode, slice) {
        Ok(_) => true,
        Err(e) => {
            obfstr::obfstr! { let k = "discord_ipc"; }
            let d = e.label();
            parsers::log_rejected_input(k, &d);
            false
        }
    }
}

#[no_mangle]
pub extern "C" fn zebra_rs_validate_waveformat(
    tag: u16,
    channels: u16,
    sample_rate: u32,
    bits: u16,
    cb_size: u16,
    ext_pcm: bool,
    ext_float: bool,
) -> bool {
    if parsers::validate_waveformat(tag, channels, sample_rate, bits, cb_size, ext_pcm, ext_float).is_some() {
        true
    } else {
        obfstr::obfstr! { let k = "wavefmt"; let d = "invalid_stream_descriptor"; }
        parsers::log_rejected_input(k, d);
        false
    }
}
