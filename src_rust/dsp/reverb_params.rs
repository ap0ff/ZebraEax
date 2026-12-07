// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

pub const REVERB_DECAY_GAIN: f64 = 0.001;
pub const DENSITY_SCALE: f64 = 1000.0;

#[inline]
pub fn calc_decay_coeff(len: f64, decay: f64) -> f64 {
    REVERB_DECAY_GAIN.powf(len / decay)
}

#[inline]
pub fn calc_decay_length(coeff: f64, decay: f64) -> f64 {
    coeff.max(1e-12).log10() * decay / -3.0
}

#[inline]
pub fn calc_density_gain(a: f64) -> f64 {
    let v = 1.0 - a * a;
    if v < 0.0 { 0.0 } else { v.sqrt() }
}

#[inline]
pub fn calc_delay_length_mult(density: f64) -> f64 {
    let m = (density * DENSITY_SCALE).cbrt();
    if m < 1.0 { 1.0 } else { m }
}

#[inline]
pub fn calc_matrix_coeffs(diffusion: f64) -> (f64, f64) {
    const N: f64 = 1.7320508075688772;
    let t = diffusion * N.atan();
    (t.cos(), t.sin() / N)
}
