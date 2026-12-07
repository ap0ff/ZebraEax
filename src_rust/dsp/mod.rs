// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

pub mod eq;
pub mod expander_gate;
pub mod mixing;
pub mod spatial_3d;

#[cfg(test)]
pub mod fft;
#[cfg(test)]
pub mod reverb_params;

pub(crate) mod biquad_design {
    use core::f64::consts::{LN_2, SQRT_2, TAU};

    #[derive(Clone, Copy)]
    pub struct Coeffs {
        pub b0: f64,
        pub b1: f64,
        pub b2: f64,
        pub a1: f64,
        pub a2: f64,
    }

    pub const IDENTITY: Coeffs = Coeffs { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    fn peaking_from_alpha(a: f64, cs: f64, alpha: f64) -> Coeffs {
        let a0 = 1.0 + alpha / a;
        Coeffs {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cs) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cs) / a0,
            a2: (1.0 - alpha / a) / a0,
        }
    }

    pub fn peaking_by_octaves(fs: f64, f0: f64, db: f64, octaves: f64) -> Coeffs {
        if db == 0.0 {
            return IDENTITY;
        }
        let a = 10.0f64.powf(db / 40.0);
        let w0 = TAU * f0 / fs.max(1.0);
        let sn = w0.sin();
        let cs = w0.cos();
        let alpha = sn * (LN_2 / 2.0 * octaves * w0 / sn).sinh();
        peaking_from_alpha(a, cs, alpha)
    }

    pub fn peaking_by_q(fs: f64, f0: f64, q: f64, db: f64) -> Coeffs {
        if db == 0.0 {
            return IDENTITY;
        }
        let a = 10.0f64.powf(db / 40.0);
        let w0 = TAU * f0 / fs.max(1.0);
        let cs = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(1e-6));
        peaking_from_alpha(a, cs, alpha)
    }

    pub fn low_shelf(fs: f64, f0: f64, db: f64) -> Coeffs {
        if db == 0.0 {
            return IDENTITY;
        }
        let a = 10.0f64.powf(db / 40.0);
        let w0 = TAU * f0 / fs.max(1.0);
        let sn = w0.sin();
        let cs = w0.cos();
        let alpha = sn / 2.0 * SQRT_2;
        let sq = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) + (a - 1.0) * cs + sq;
        Coeffs {
            b0: (a * ((a + 1.0) - (a - 1.0) * cs + sq)) / a0,
            b1: (2.0 * a * ((a - 1.0) - (a + 1.0) * cs)) / a0,
            b2: (a * ((a + 1.0) - (a - 1.0) * cs - sq)) / a0,
            a1: (-2.0 * ((a - 1.0) + (a + 1.0) * cs)) / a0,
            a2: ((a + 1.0) + (a - 1.0) * cs - sq) / a0,
        }
    }
}
