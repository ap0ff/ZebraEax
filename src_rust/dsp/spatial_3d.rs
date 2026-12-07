// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

use core::f32::consts::TAU;

pub const PAN_MODE_STEREO: i32 = 0;
pub const PAN_MODE_BINAURAL: i32 = 1;
pub const PAN_MODE_ORBIT: i32 = 2;
pub const MAX_ITD: usize = 64;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsSpatial3D {
    pub d_left: [f32; MAX_ITD],
    pub d_right: [f32; MAX_ITD],
    pub pos: i32,
    pub lp_left: f32,
    pub lp_right: f32,
    pub alpha_shadow: f32,
    pub orbit_phase: f32,
    pub sample_rate: i32,
}

impl Default for RsSpatial3D {
    fn default() -> Self {
        Self::new()
    }
}

impl RsSpatial3D {
    pub const fn new() -> Self {
        Self {
            d_left: [0.0; MAX_ITD],
            d_right: [0.0; MAX_ITD],
            pos: 0,
            lp_left: 0.0,
            lp_right: 0.0,
            alpha_shadow: 0.0,
            orbit_phase: 0.0,
            sample_rate: 48000,
        }
    }

    pub fn prepare(&mut self, fs: i32) {
        self.sample_rate = if fs > 0 { fs } else { 48000 };
        self.alpha_shadow = (-TAU * 2200.0 / (self.sample_rate as f32)).exp();
        self.d_left = [0.0; MAX_ITD];
        self.d_right = [0.0; MAX_ITD];
        self.pos = 0;
        self.lp_left = 0.0;
        self.lp_right = 0.0;
        self.orbit_phase = 0.0;
    }

    #[inline]
    pub fn process(&mut self, l: &mut f32, r: &mut f32, pan_val: i32, mode: i32, orbit_speed_hz: f32) {
        if pan_val == 0 && mode == PAN_MODE_STEREO {
            return;
        }
        let mut effective_pan = pan_val as f32;
        if mode == PAN_MODE_ORBIT {
            self.orbit_phase += TAU * orbit_speed_hz / (self.sample_rate as f32);
            if self.orbit_phase >= TAU {
                self.orbit_phase -= TAU;
            }
            effective_pan = 100.0 * self.orbit_phase.sin();
        }
        effective_pan = effective_pan.clamp(-100.0, 100.0);
        let p = effective_pan / 100.0;

        if mode == PAN_MODE_BINAURAL || mode == PAN_MODE_ORBIT {
            let pos = (self.pos as usize).min(MAX_ITD - 1);
            self.d_left[pos] = *l;
            self.d_right[pos] = *r;

            let abs_p = p.abs();
            let itd_samples = (abs_p * 28.0).round() as i32;

            if p < 0.0 {
                let mut r_pos = self.pos - itd_samples;
                if r_pos < 0 {
                    r_pos += MAX_ITD as i32;
                }
                let far_r = self.d_right[(r_pos as usize) % MAX_ITD];
                self.lp_right += (1.0 - self.alpha_shadow) * (far_r - self.lp_right);

                let gain_far = (1.0 - abs_p * 0.96).max(0.0);
                let gain_near = 1.0 + abs_p * 0.15;

                *l = *l * gain_near + *r * (abs_p * 0.5);
                *r = self.lp_right * gain_far;
                if abs_p >= 0.98 {
                    *r = 0.0;
                }
            } else if p > 0.0 {
                let mut l_pos = self.pos - itd_samples;
                if l_pos < 0 {
                    l_pos += MAX_ITD as i32;
                }
                let far_l = self.d_left[(l_pos as usize) % MAX_ITD];
                self.lp_left += (1.0 - self.alpha_shadow) * (far_l - self.lp_left);

                let gain_far = (1.0 - abs_p * 0.96).max(0.0);
                let gain_near = 1.0 + abs_p * 0.15;

                *r = *r * gain_near + *l * (abs_p * 0.5);
                *l = self.lp_left * gain_far;
                if abs_p >= 0.98 {
                    *l = 0.0;
                }
            }

            self.pos += 1;
            if self.pos >= MAX_ITD as i32 {
                self.pos = 0;
            }
        } else if p < 0.0 {
            let k = -p;
            let in_r = *r;
            *l += in_r * (k * 0.707);
            *r = if k >= 0.98 { 0.0 } else { in_r * (1.0 - k) };
        } else if p > 0.0 {
            let k = p;
            let in_l = *l;
            *r += in_l * (k * 0.707);
            *l = if k >= 0.98 { 0.0 } else { in_l * (1.0 - k) };
        }
    }
}
