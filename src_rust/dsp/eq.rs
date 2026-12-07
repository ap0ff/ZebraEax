// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

use super::biquad_design::{self, Coeffs};

pub const EQ_BANDS: usize = 7;
pub const EQ_FREQ: [f64; EQ_BANDS] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
pub const EQ_RANGE: i32 = 12;
pub const EQ_LEVEL_RANGE: i32 = 24;
pub const BASS_FREQ: f64 = 100.0;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsBiquad {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
    pub z1: f64,
    pub z2: f64,
}

impl RsBiquad {
    pub const fn identity_new() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let xd = x as f64;
        let y = self.b0 * xd + self.z1;
        self.z1 = self.b1 * xd - self.a1 * y + self.z2;
        self.z2 = self.b2 * xd - self.a2 * y;
        y as f32
    }
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
    pub fn shape(&mut self, o: &Self) {
        self.b0 = o.b0;
        self.b1 = o.b1;
        self.b2 = o.b2;
        self.a1 = o.a1;
        self.a2 = o.a2;
    }
    pub fn apply_coeffs(&mut self, c: Coeffs) {
        self.b0 = c.b0;
        self.b1 = c.b1;
        self.b2 = c.b2;
        self.a1 = c.a1;
        self.a2 = c.a2;
    }
}

pub fn peaking(q: &mut RsBiquad, fs: f64, f0: f64, db: f64, octaves: f64) {
    q.apply_coeffs(biquad_design::peaking_by_octaves(fs, f0, db, octaves));
}

pub fn low_shelf(q: &mut RsBiquad, fs: f64, f0: f64, db: f64) {
    q.apply_coeffs(biquad_design::low_shelf(fs, f0, db));
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsBassBoost {
    pub l: RsBiquad,
    pub r: RsBiquad,
    pub fs: f64,
    pub db: f64,
}

impl RsBassBoost {
    pub const fn new() -> Self {
        Self { l: RsBiquad::identity_new(), r: RsBiquad::identity_new(), fs: 48000.0, db: 0.0 }
    }
    pub fn prepare(&mut self, fs: f64) {
        self.fs = fs.max(1.0);
        self.l.reset();
        self.r.reset();
        self.set(0.0);
    }
    #[inline]
    pub fn boost_for(mic_gain_db: f64) -> f64 {
        if mic_gain_db <= 0.0 { 0.0 } else { 0.50 * mic_gain_db }
    }
    pub fn set(&mut self, db: f64) {
        if db == self.db && (db != 0.0 || self.l.b0 == 1.0) {
            return;
        }
        if self.db == 0.0 && db != 0.0 {
            self.l.reset();
            self.r.reset();
        }
        self.db = db;
        low_shelf(&mut self.l, self.fs, BASS_FREQ, db);
        let copy = self.l;
        self.r.shape(&copy);
    }
    #[inline]
    pub fn process(&mut self, l: &mut f32, r: &mut f32) {
        if self.db == 0.0 {
            return;
        }
        *l = self.l.run(*l);
        *r = self.r.run(*r);
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        if self.db == 0.0 { x } else { self.l.run(x) }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsGraphicEQ {
    pub l: [RsBiquad; EQ_BANDS],
    pub r: [RsBiquad; EQ_BANDS],
    pub fs: f64,
    pub level_gain: f32,
    pub band_db: [i32; EQ_BANDS],
    pub level_db: i32,
}

impl RsGraphicEQ {
    pub const fn new() -> Self {
        Self {
            l: [RsBiquad::identity_new(); EQ_BANDS],
            r: [RsBiquad::identity_new(); EQ_BANDS],
            fs: 48000.0,
            level_gain: 1.0,
            band_db: [0; EQ_BANDS],
            level_db: 0,
        }
    }
    pub fn prepare(&mut self, fs: f64) {
        self.fs = fs.max(1.0);
        for k in 0..EQ_BANDS {
            self.l[k].reset();
            self.r[k].reset();
        }
        let bands = self.band_db;
        let level = self.level_db;
        self.set(&bands, level);
    }
    pub fn set(&mut self, bands: &[i32; EQ_BANDS], level: i32) {
        for k in 0..EQ_BANDS {
            let d = bands[k].clamp(-EQ_RANGE, EQ_RANGE);
            self.band_db[k] = d;
            peaking(&mut self.l[k], self.fs, EQ_FREQ[k], d as f64, 1.0);
            let copy = self.l[k];
            self.r[k].shape(&copy);
            if d == 0 {
                self.l[k].reset();
                self.r[k].reset();
            }
        }
        self.level_db = level.clamp(0, EQ_LEVEL_RANGE);
        self.level_gain = 10.0f64.powf(-(self.level_db as f64) / 20.0) as f32;
    }
    #[inline]
    pub fn is_flat(&self) -> bool {
        self.level_db == 0 && self.band_db == [0; EQ_BANDS]
    }
    #[inline]
    pub fn process(&mut self, l: &mut f32, r: &mut f32) {
        if self.is_flat() {
            return;
        }
        for k in 0..EQ_BANDS {
            if self.band_db[k] != 0 {
                *l = self.l[k].run(*l);
                *r = self.r[k].run(*r);
            }
        }
        *l *= self.level_gain;
        *r *= self.level_gain;
    }
    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.is_flat() {
            return;
        }
        let n = l.len().min(r.len());
        let l_slice = &mut l[..n];
        let r_slice = &mut r[..n];
        for k in 0..EQ_BANDS {
            if self.band_db[k] == 0 {
                continue;
            }
            let fl = &mut self.l[k];
            let fr = &mut self.r[k];
            for (lv, rv) in l_slice.iter_mut().zip(r_slice.iter_mut()) {
                *lv = fl.run(*lv);
                *rv = fr.run(*rv);
            }
        }
        if self.level_db != 0 {
            let g = self.level_gain;
            for (lv, rv) in l_slice.iter_mut().zip(r_slice.iter_mut()) {
                *lv *= g;
                *rv *= g;
            }
        }
    }
    pub fn process_interleaved(&mut self, lr: &mut [f32]) {
        if self.is_flat() {
            return;
        }
        let pairs = (lr.len() / 2) * 2;
        for k in 0..EQ_BANDS {
            if self.band_db[k] == 0 {
                continue;
            }
            let fl = &mut self.l[k];
            let fr = &mut self.r[k];
            for pair in lr[..pairs].chunks_exact_mut(2) {
                if let [lv, rv] = pair {
                    *lv = fl.run(*lv);
                    *rv = fr.run(*rv);
                }
            }
        }
        if self.level_db != 0 {
            let g = self.level_gain;
            for v in lr[..pairs].iter_mut() {
                *v *= g;
            }
        }
    }
}
