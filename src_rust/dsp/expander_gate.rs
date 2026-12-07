// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

use core::f64::consts::PI;

use super::biquad_design;

pub const GATE_SLOPE: f64 = 0.95;
pub const GATE_THRESHOLD_MIN_DB: f64 = -66.0;
pub const GATE_THRESHOLD_NORMAL_DB: f64 = -17.0;
pub const GATE_LEVEL_NORMAL: i32 = 50;

#[inline]
pub fn gate_level_threshold_db(level: i32) -> f64 {
    let lv = level.clamp(0, 100);
    if lv >= GATE_LEVEL_NORMAL {
        return GATE_THRESHOLD_NORMAL_DB;
    }
    GATE_THRESHOLD_MIN_DB
        + (lv as f64) * (GATE_THRESHOLD_NORMAL_DB - GATE_THRESHOLD_MIN_DB) / (GATE_LEVEL_NORMAL as f64)
}

#[inline]
pub fn gate_level_slope(level: i32) -> f64 {
    let lv = level.clamp(0, 100);
    if lv <= GATE_LEVEL_NORMAL {
        return GATE_SLOPE;
    }
    GATE_SLOPE * (1.0 + ((lv - GATE_LEVEL_NORMAL) as f64) / ((100 - GATE_LEVEL_NORMAL) as f64))
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsToneBand {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
    pub z1: f64,
    pub z2: f64,
}

impl RsToneBand {
    pub const fn new() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }
    pub fn clear(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let xd = x as f64;
        let y = self.b0 * xd + self.z1;
        self.z1 = self.b1 * xd - self.a1 * y + self.z2;
        self.z2 = self.b2 * xd - self.a2 * y;
        y as f32
    }
    pub fn low_shelf(&mut self, fs: f64, hz: f64, db: f64) {
        let g = 10.0f64.powf(db / 20.0);
        let k = (PI * hz / fs).tan();
        let a0 = 1.0 + k;
        self.b0 = (1.0 + g * k) / a0;
        self.b1 = (g * k - 1.0) / a0;
        self.b2 = 0.0;
        self.a1 = (k - 1.0) / a0;
        self.a2 = 0.0;
    }
    pub fn high_shelf(&mut self, fs: f64, hz: f64, db: f64) {
        let g = 10.0f64.powf(db / 20.0);
        let k = (PI * hz / fs).tan();
        let a0 = 1.0 + k;
        self.b0 = (g + k) / a0;
        self.b1 = (k - g) / a0;
        self.b2 = 0.0;
        self.a1 = (k - 1.0) / a0;
        self.a2 = 0.0;
    }
    pub fn peak(&mut self, fs: f64, hz: f64, q: f64, db: f64) {
        let c = biquad_design::peaking_by_q(fs, hz, q, db);
        self.b0 = c.b0;
        self.b1 = c.b1;
        self.b2 = c.b2;
        self.a1 = c.a1;
        self.a2 = c.a2;
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsGateShape {
    pub gate_on: u8,
    pub threshold_db: f64,
    pub slope: f64,
    pub lo_db: f64,
    pub mid_db: f64,
    pub hi_db: f64,
    pub out_db: f64,
}

impl RsGateShape {
    pub const fn default_shape() -> Self {
        Self {
            gate_on: 1,
            threshold_db: GATE_THRESHOLD_NORMAL_DB,
            slope: GATE_SLOPE,
            lo_db: 12.0,
            mid_db: 12.0,
            hi_db: 12.0,
            out_db: -5.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsExpanderGate {
    pub fs: f64,
    pub shape: RsGateShape,
    pub det_step: f64,
    pub open_step: f64,
    pub close_step: f64,
    pub threshold: f64,
    pub det: f64,
    pub gain: f64,
    pub out_gain: f32,
    pub lo: RsToneBand,
    pub mid: RsToneBand,
    pub hi: RsToneBand,
}

impl RsExpanderGate {
    const LO_HZ: f64 = 60.5;
    const MID_HZ: f64 = 652.0;
    const MID_Q: f64 = 0.17;
    const HI_HZ: f64 = 6310.0;
    const DETECT_SEC: f64 = 0.0015;
    const OPEN_SEC: f64 = 0.001;
    const CLOSE_SEC: f64 = 0.060;

    pub const fn new() -> Self {
        Self {
            fs: 48000.0,
            shape: RsGateShape::default_shape(),
            det_step: 0.0,
            open_step: 0.0,
            close_step: 0.0,
            threshold: 0.1,
            det: 0.0,
            gain: 1.0,
            out_gain: 1.0,
            lo: RsToneBand::new(),
            mid: RsToneBand::new(),
            hi: RsToneBand::new(),
        }
    }

    pub fn prepare(&mut self, rate: f64) {
        self.fs = rate.max(1.0);
        self.det_step = 1.0 - (-1.0 / (Self::DETECT_SEC * self.fs)).exp();
        self.open_step = 1.0 - (-1.0 / (Self::OPEN_SEC * self.fs)).exp();
        self.close_step = 1.0 - (-1.0 / (Self::CLOSE_SEC * self.fs)).exp();
        let sh = self.shape;
        self.configure(&sh);
        self.reset();
    }

    pub fn configure(&mut self, s: &RsGateShape) {
        self.shape = *s;
        self.threshold = 10.0f64.powf(s.threshold_db.clamp(GATE_THRESHOLD_MIN_DB, 0.0) / 20.0);
        self.lo.low_shelf(self.fs, Self::LO_HZ, s.lo_db);
        self.mid.peak(self.fs, Self::MID_HZ, Self::MID_Q, s.mid_db);
        self.hi.high_shelf(self.fs, Self::HI_HZ, s.hi_db);
        self.out_gain = 10.0f64.powf(s.out_db / 20.0) as f32;
    }

    pub fn reset(&mut self) {
        self.det = 0.0;
        self.gain = 1.0;
        self.lo.clear();
        self.mid.clear();
        self.hi.clear();
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let a = (x as f64).abs();
        self.det += self.det_step * (a - self.det);
        let mut target = 1.0;
        if self.shape.gate_on != 0 && self.det < self.threshold {
            target = (self.det.max(1e-9) / self.threshold).powf(self.shape.slope);
        }
        let step = if target > self.gain { self.open_step } else { self.close_step };
        self.gain += step * (target - self.gain);
        let v = self.lo.run(((x as f64) * self.gain) as f32);
        let v = self.mid.run(v);
        self.hi.run(v) * self.out_gain
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        for s in buf.iter_mut() {
            *s = self.run(*s);
        }
    }
}
