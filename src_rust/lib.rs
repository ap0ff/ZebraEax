// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

pub mod anti_debug;
pub mod assets;
pub mod dsp;
pub mod ffi;
pub mod integrity;
pub mod parsers;
pub mod zpk_cipher;

#[no_mangle]
#[inline(never)]
pub extern "C" fn zebra_rs_ui_init_watermark() -> u32 {
    obfstr::obfstr! {
        let s = concat!(
            "Created by AP0F | UiPanel ",
            env!("ZEBRA_BUILD_FINGERPRINT")
        );
    }
    let mut acc = 0x4150_3046u32;
    for &b in core::hint::black_box(s.as_bytes()) {
        acc = acc.wrapping_mul(33) ^ (b as u32);
    }
    core::hint::black_box(acc)
}

pub fn retain_ffi_symbols() -> usize {
    let syms: &[*const ()] = &[
        ffi::zebra_rs_spatial_prepare as *const (),
        ffi::zebra_rs_spatial_process as *const (),
        ffi::zebra_rs_spatial_process_block as *const (),
        ffi::zebra_rs_spatial_process_interleaved as *const (),
        ffi::zebra_rs_softclip_bend as *const (),
        ffi::zebra_rs_softclip_bend_block as *const (),
        ffi::zebra_rs_softclip_bend_interleaved as *const (),
        ffi::zebra_rs_amount_core as *const (),
        ffi::zebra_rs_amount_dry as *const (),
        ffi::zebra_rs_amount_dry_cut_db as *const (),
        ffi::zebra_rs_amount_slap as *const (),
        ffi::zebra_rs_amount_slap_delay as *const (),
        ffi::zebra_rs_cmss_prepare as *const (),
        ffi::zebra_rs_cmss_process as *const (),
        ffi::zebra_rs_cmss_process_block as *const (),
        ffi::zebra_rs_cmss_process_interleaved as *const (),
        ffi::zebra_rs_micdrive_set as *const (),
        ffi::zebra_rs_micdrive_gain as *const (),
        ffi::zebra_rs_micdrive_process as *const (),
        ffi::zebra_rs_micdrive_process_interleaved as *const (),
        ffi::zebra_rs_mictone_prepare as *const (),
        ffi::zebra_rs_mictone_process as *const (),
        ffi::zebra_rs_mictone_process_block as *const (),
        ffi::zebra_rs_subsonic_prepare as *const (),
        ffi::zebra_rs_subsonic_process as *const (),
        ffi::zebra_rs_subsonic_process_block as *const (),
        ffi::zebra_rs_sendlevel_prepare as *const (),
        ffi::zebra_rs_sendlevel_process as *const (),
        ffi::zebra_rs_sendlevel_process_block as *const (),
        ffi::zebra_rs_stepback_prepare as *const (),
        ffi::zebra_rs_stepback_reset as *const (),
        ffi::zebra_rs_stepback_idle as *const (),
        ffi::zebra_rs_stepback_cut_db as *const (),
        ffi::zebra_rs_wetpeak_prepare_default as *const (),
        ffi::zebra_rs_wetpeak_process as *const (),
        ffi::zebra_rs_wetpeak_process_block as *const (),
        ffi::zebra_rs_bass_boost_for as *const (),
        ffi::zebra_rs_bass_prepare as *const (),
        ffi::zebra_rs_bass_set as *const (),
        ffi::zebra_rs_bass_process as *const (),
        ffi::zebra_rs_bass_run as *const (),
        ffi::zebra_rs_bass_run_block as *const (),
        ffi::zebra_rs_bass_process_block as *const (),
        ffi::zebra_rs_eq_prepare as *const (),
        ffi::zebra_rs_eq_set as *const (),
        ffi::zebra_rs_eq_process as *const (),
        ffi::zebra_rs_eq_process_block as *const (),
        ffi::zebra_rs_eq_process_interleaved as *const (),
        ffi::zebra_rs_gate_level_threshold_db as *const (),
        ffi::zebra_rs_gate_level_slope as *const (),
        ffi::zebra_rs_gate_prepare as *const (),
        ffi::zebra_rs_gate_configure as *const (),
        ffi::zebra_rs_gate_reset as *const (),
        ffi::zebra_rs_gate_process as *const (),
        ffi::zebra_rs_audio_engine_watermark as *const (),
        zebra_rs_ui_init_watermark as *const (),
        integrity::zebra_rs_integrity_ok as *const (),
        anti_debug::zebra_rs_probe_guard as *const (),
        anti_debug::zebra_rs_start_bg_guard as *const (),
        anti_debug::zebra_rs_stop_bg_guard as *const (),
        anti_debug::zebra_rs_custom_fx_active as *const (),
        ffi::zebra_rs_unpack_asset as *const (),
        ffi::zebra_rs_free_asset as *const (),
        ffi::zebra_rs_parse_wav as *const (),
        ffi::zebra_rs_free_f32 as *const (),
        ffi::zebra_rs_extract_font_families as *const (),
        ffi::zebra_rs_free_bytes as *const (),
        ffi::zebra_rs_parse_config as *const (),
        ffi::zebra_rs_ipc_check_header as *const (),
        ffi::zebra_rs_ipc_check_payload as *const (),
        ffi::zebra_rs_validate_waveformat as *const (),
    ];
    core::hint::black_box(syms).len()
}

#[cfg(test)]
mod tests {
    use super::dsp::{eq, expander_gate, fft, mixing, reverb_params, spatial_3d};
    use super::retain_ffi_symbols;
    use core::mem::size_of;

    #[test]
    fn test_spatial_3d_pan_and_binaural() {
        let mut s = spatial_3d::RsSpatial3D::new();
        s.prepare(48000);
        let mut l = 0.5f32;
        let mut r = 0.5f32;
        s.process(&mut l, &mut r, -100, spatial_3d::PAN_MODE_STEREO, 0.15);
        assert_eq!(r, 0.0);
        assert!(l > 0.8);

        s.prepare(48000);
        let mut ol = 0.25f32;
        let mut or = 0.25f32;
        for _ in 0..480 {
            ol = 0.25;
            or = 0.25;
            s.process(&mut ol, &mut or, 0, spatial_3d::PAN_MODE_ORBIT, 0.5);
        }
        assert!((ol - or).abs() > 1e-4);
    }

    #[test]
    fn test_softclip_and_amount_law() {
        assert_eq!(mixing::softclip_bend(0.5), 0.5);
        let y1 = mixing::softclip_bend(0.985);
        assert!(y1 > 0.97 && y1 < 0.99);
        let y2 = mixing::softclip_bend(2.0);
        assert!(y2 > 0.97 && y2 <= 1.0);
        assert_eq!(mixing::amount_core(0), 0.0);
        assert!(mixing::amount_core(100) > 0.0);
        assert!(mixing::amount_slap_delay(48000, 50) > 20000);
    }

    #[test]
    fn test_eq_and_bass_boost() {
        let mut eq = eq::RsGraphicEQ::new();
        eq.prepare(48000.0);
        eq.set(&[6, 0, 0, 0, 0, -6, 0], 6);
        let mut l = 0.5f32;
        let mut r = -0.5f32;
        eq.process(&mut l, &mut r);
        assert!((l + r).abs() < 1e-5);
        assert_eq!(eq::RsBassBoost::boost_for(12.0), 6.0);

        let mut eq1 = eq::RsGraphicEQ::new();
        let mut eq2 = eq::RsGraphicEQ::new();
        eq1.prepare(48000.0);
        eq2.prepare(48000.0);
        eq1.set(&[4, 0, -2, 0, 3, 0, -5], 2);
        eq2.set(&[4, 0, -2, 0, 3, 0, -5], 2);
        let mut l1 = [0.2f32, -0.3, 0.4, -0.1];
        let mut r1 = [-0.25f32, 0.15, -0.35, 0.25];
        let mut l2 = l1;
        let mut r2 = r1;
        for i in 0..4 {
            eq1.process(&mut l1[i], &mut r1[i]);
        }
        eq2.process_block(&mut l2, &mut r2);
        for i in 0..4 {
            assert!((l1[i] - l2[i]).abs() < 1e-6);
            assert!((r1[i] - r2[i]).abs() < 1e-6);
        }
        eq1.set(&[0; eq::EQ_BANDS], 0);
        assert!(eq1.is_flat());
    }

    #[test]
    fn test_expander_gate_and_fft() {
        let mut gate = expander_gate::RsExpanderGate::new();
        gate.prepare(48000.0);
        let out = gate.run(0.2);
        assert!(out.is_finite());

        let f = fft::ConvFft::init(8);
        let orig = [1.0f32, 0.5, -0.25, 0.125, -0.5, 0.75, -0.1, 0.2];
        let mut buf: Vec<fft::Cf32> = orig.iter().map(|&v| fft::Cf32::new(v, 0.0)).collect();
        f.forward(&mut buf);
        f.inverse(&mut buf);
        for (a, b) in orig.iter().zip(buf.iter()) {
            assert!((a - b.re).abs() < 1e-5);
            assert!(b.im.abs() < 1e-5);
        }

        let (x, y) = reverb_params::calc_matrix_coeffs(1.0);
        assert!((x * x + 3.0 * y * y - 1.0).abs() < 1e-12);
    }

    #[test]
    fn test_abi_sizes_nonzero() {
        assert_eq!(retain_ffi_symbols(), 71);
        assert_eq!(size_of::<spatial_3d::RsSpatial3D>(), 536);
        assert_eq!(size_of::<mixing::RsCmss3D>(), 68);
        assert_eq!(size_of::<mixing::RsMicDrive>(), 8);
        assert_eq!(size_of::<mixing::RsMicTone>(), 136);
        assert_eq!(size_of::<mixing::RsSendLevel>(), 16);
        assert_eq!(size_of::<mixing::RsWetPeak>(), 248);
        assert!(size_of::<eq::RsGraphicEQ>() > 0);
        assert!(size_of::<expander_gate::RsExpanderGate>() > 0);
        assert_ne!(mixing::audio_engine_watermark_bytes(), 0);
        assert_ne!(super::zebra_rs_ui_init_watermark(), 0);
    }
}
