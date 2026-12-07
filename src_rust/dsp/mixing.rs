// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

use core::f64::consts::TAU;

use super::biquad_design;

pub const WET_CAL: f32 = 0.855;
pub const WET_EXP: f32 = 0.58;
pub const CASCADE: f32 = 1.30;
pub const CENTRE_CAL: f32 = 0.69;
pub const CENTRE_EXP: f32 = -0.245;
pub const CENTRE_MAX: f32 = 1.45;
pub const CORE_CAL: f32 = 0.404;
pub const RISE_FROM: i32 = 10;
pub const GAP_DB: f32 = 11.0;
pub const GAP_EXP_NEAR: f32 = 0.9;
pub const GAP_EXP_FAR: f32 = 1.25;
pub const CARD_ECHO_POWER: f32 = 0.063;
pub const SLAP_CAL: f32 = 1.77;
pub const SLAP_EXP: f32 = 1.40;
pub const SLAP_MAX: f32 = 0.0765;
pub const SLAP_SEC: f64 = 0.4867;
pub const SLAP_SEC_FULL: f64 = 0.4733;
pub const SLAP_SLIDE_FROM: i32 = 20;

#[inline]
pub fn amount_send(a: f32) -> f32 {
    WET_CAL * a.powf(WET_EXP)
}

#[inline]
pub fn amount_centre(amt: i32) -> f32 {
    if amt <= 0 {
        return 1.0;
    }
    let g = CENTRE_CAL * ((amt as f32) / 100.0).powf(CENTRE_EXP);
    if g > CENTRE_MAX { CENTRE_MAX } else { g }
}

#[inline]
pub fn amount_card_law(amt: i32) -> f32 {
    CORE_CAL * amount_send((amt as f32) / 100.0) * amount_centre(amt)
}

#[inline]
pub fn amount_rise(amt: i32, top: f32, exponent: f32) -> f32 {
    if amt <= RISE_FROM {
        return 0.0;
    }
    top * (((amt - RISE_FROM) as f32) / ((100 - RISE_FROM) as f32)).powf(exponent)
}

#[inline]
pub fn amount_gap_db(amt: i32) -> f32 {
    amount_rise(amt, GAP_DB, GAP_EXP_NEAR) + amount_rise(amt, GAP_DB, GAP_EXP_FAR)
}

#[inline]
pub fn amount_dry_cut_db(amt: i32) -> f32 {
    if amt <= RISE_FROM {
        return 0.0;
    }
    let g = amount_card_law(amt) / amount_card_law(RISE_FROM);
    let own = CARD_ECHO_POWER * g * g;
    let wanted = own * 10.0f32.powf(amount_gap_db(amt) / 10.0);
    10.0 * ((1.0 + wanted) / (1.0 + CARD_ECHO_POWER)).log10()
}

#[inline]
pub fn amount_dry(amt: i32) -> f32 {
    10.0f32.powf(-amount_dry_cut_db(amt) / 20.0)
}

#[inline]
pub fn amount_lift_db(amt: i32) -> f32 {
    amount_gap_db(amt) - amount_dry_cut_db(amt)
}

#[inline]
pub fn amount_lift(amt: i32) -> f32 {
    10.0f32.powf(amount_lift_db(amt) / 20.0)
}

#[inline]
pub fn amount_core(amt: i32) -> f32 {
    if amt <= 0 { 0.0 } else { amount_card_law(amt) * amount_lift(amt) }
}

#[inline]
pub fn amount_slap(amt: i32) -> f32 {
    if amt <= 0 {
        return 0.0;
    }
    let g = SLAP_CAL * ((amt as f32) / 100.0).powf(SLAP_EXP);
    if g > SLAP_MAX { SLAP_MAX } else { g }
}

#[inline]
pub fn amount_slap_seconds(amt: i32) -> f64 {
    let mut t = SLAP_SEC;
    if amt > SLAP_SLIDE_FROM {
        t += (SLAP_SEC_FULL - SLAP_SEC) * ((amt - SLAP_SLIDE_FROM) as f64)
            / ((100 - SLAP_SLIDE_FROM) as f64);
    }
    t
}

#[inline]
pub fn amount_slap_delay(fs: i32, amt: i32) -> i32 {
    (amount_slap_seconds(amt) * (fs as f64) + 0.5) as i32
}

pub const SOFTCLIP_KNEE: f32 = 0.97;

#[inline]
pub fn softclip_bend(v: f32) -> f32 {
    let a = v.abs();
    if a <= SOFTCLIP_KNEE {
        return v;
    }
    let y = SOFTCLIP_KNEE + (1.0 - SOFTCLIP_KNEE) * ((a - SOFTCLIP_KNEE) / (1.0 - SOFTCLIP_KNEE)).tanh();
    if v < 0.0 { -y } else { y }
}

pub const CMSS_ITD: usize = 12;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsCmss3D {
    pub dl: [f32; CMSS_ITD],
    pub pos: i32,
    pub lp_x: f32,
    pub lp_s: f32,
    pub a_x: f32,
    pub a_s: f32,
}

impl RsCmss3D {
    pub const fn new() -> Self {
        Self {
            dl: [0.0; CMSS_ITD],
            pos: 0,
            lp_x: 0.0,
            lp_s: 0.0,
            a_x: 0.0,
            a_s: 0.0,
        }
    }

    pub fn prepare(&mut self, fs: i32) {
        let rate = if fs > 0 { fs as f32 } else { 48000.0 };
        self.a_x = (-2.0 * core::f32::consts::PI * 1400.0 / rate).exp();
        self.a_s = (-2.0 * core::f32::consts::PI * 200.0 / rate).exp();
        self.dl = [0.0; CMSS_ITD];
        self.pos = 0;
        self.lp_x = 0.0;
        self.lp_s = 0.0;
    }

    #[inline]
    pub fn process(&mut self, l: &mut f32, r: &mut f32) {
        let m = 0.5 * (*l + *r);
        let s = 0.5 * (*l - *r);
        let idx = (self.pos as usize) % CMSS_ITD;
        let md = self.dl[idx];
        self.dl[idx] = m;
        self.pos += 1;
        if self.pos >= CMSS_ITD as i32 {
            self.pos = 0;
        }
        self.lp_x += (1.0 - self.a_x) * (md - self.lp_x);
        let x = 0.35 * self.lp_x;
        self.lp_s += (1.0 - self.a_s) * (s - self.lp_s);
        let sw = s + 0.8 * (s - self.lp_s);
        const G: f32 = 0.89;
        *l = G * (m + x + sw);
        *r = G * (m + x - sw);
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsMicDrive {
    pub k: f32,
    pub bend: f32,
}

impl RsMicDrive {
    const RELEASE: f32 = 0.002;
    pub const fn new() -> Self {
        Self { k: 0.0, bend: 0.0 }
    }
    pub fn set(&mut self, fader: i32) {
        let amt = if fader <= 100 { 0.0 } else { ((fader - 100) as f32) / 900.0 };
        self.k = if amt <= 0.0 { 0.0 } else { 1.0 + 6.0 * amt };
        let want = if self.k <= 0.0 { 0.0 } else { self.k.tanh() };
        if want >= self.bend {
            self.bend = want;
        } else {
            self.bend -= Self::RELEASE;
            if self.bend < want {
                self.bend = want;
            }
        }
    }
    pub fn gain(&self) -> f32 {
        if self.k <= 0.0 { 1.0 } else { self.k / self.k.tanh() }
    }
    #[inline]
    pub fn process(&self, x: f32) -> f32 {
        if self.bend <= 0.0 { x } else { (x * self.bend).tanh() / self.bend }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsMicToneBq {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
    pub z1: f64,
    pub z2: f64,
    pub on: u8,
}

impl RsMicToneBq {
    pub const fn new() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
            on: 0,
        }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        if self.on == 0 {
            return x;
        }
        let xd = x as f64;
        let y = self.b0 * xd + self.z1;
        self.z1 = self.b1 * xd - self.a1 * y + self.z2;
        self.z2 = self.b2 * xd - self.a2 * y;
        y as f32
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsMicTone {
    pub low: RsMicToneBq,
    pub dip: RsMicToneBq,
    pub on: u8,
}

impl RsMicTone {
    pub const fn new() -> Self {
        Self {
            low: RsMicToneBq::new(),
            dip: RsMicToneBq::new(),
            on: 1,
        }
    }
    fn apply(s: &mut RsMicToneBq, c: biquad_design::Coeffs) {
        s.b0 = c.b0;
        s.b1 = c.b1;
        s.b2 = c.b2;
        s.a1 = c.a1;
        s.a2 = c.a2;
    }
    pub fn prepare(&mut self, fs: i32, low_db: f64, low_hz: f64, dip_db: f64, dip_hz: f64, dip_q: f64) {
        let rate = (if fs > 0 { fs } else { 48000 }) as f64;
        self.low = RsMicToneBq::new();
        self.dip = RsMicToneBq::new();
        if low_db != 0.0 {
            self.low.on = 1;
            Self::apply(&mut self.low, biquad_design::low_shelf(rate, low_hz, low_db));
        }
        if dip_db != 0.0 {
            self.dip.on = 1;
            Self::apply(&mut self.dip, biquad_design::peaking_by_q(rate, dip_hz, dip_q, dip_db));
        }
    }
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.on == 0 {
            return x;
        }
        let v = self.low.run(x);
        self.dip.run(v)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsSubsonic {
    pub x1: f64,
    pub x2: f64,
    pub y1: f64,
    pub y2: f64,
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl RsSubsonic {
    pub const fn new() -> Self {
        Self {
            x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0,
            b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0,
        }
    }
    pub fn prepare(&mut self, fs: i32) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
        let rate = (if fs > 0 { fs } else { 48000 }) as f64;
        let w = TAU * 20.0 / rate;
        let c = w.cos();
        let sn = w.sin();
        let alpha = sn / (2.0 * core::f64::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 + c) / 2.0) / a0;
        self.b1 = (-(1.0 + c)) / a0;
        self.b2 = self.b0;
        self.a1 = (-2.0 * c) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }
    #[inline]
    pub fn process(&mut self, inp: f32) -> f32 {
        let x = inp as f64;
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y as f32
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsSendLevel {
    pub keep: f32,
    pub power: f32,
    pub threshold: f32,
    pub slope: f32,
}

impl RsSendLevel {
    pub const fn new() -> Self {
        Self { keep: 0.0, power: 0.0, threshold: 0.0, slope: 0.0 }
    }
    pub fn prepare(&mut self, fs: i32, threshold_db: f32, ratio: f32) {
        let rate = (if fs > 0 { fs } else { 48000 }) as f64;
        self.keep = (-1.0 / (0.200 * rate)).exp() as f32;
        self.threshold = 10.0f32.powf(threshold_db / 10.0);
        self.slope = 0.5 * (1.0 / ratio.max(1e-3) - 1.0);
        self.power = 0.0;
    }
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        self.power = self.keep * self.power + (1.0 - self.keep) * x * x;
        if self.power <= self.threshold { 1.0 } else { (self.power / self.threshold).powf(self.slope) }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsStepBack {
    pub held_db: f32,
    pub fall_per_sample: f32,
    pub power: f32,
    pub keep: f32,
    pub floor: f32,
}

impl RsStepBack {
    pub const fn new() -> Self {
        Self { held_db: 0.0, fall_per_sample: 0.0, power: 0.0, keep: 0.0, floor: 0.0 }
    }
    pub fn prepare(&mut self, fs: i32, ring_seconds: f64) {
        let rate = (if fs > 0 { fs } else { 48000 }) as f64;
        self.fall_per_sample = (60.0 / (2.0 * ring_seconds.max(1e-3) * rate)) as f32;
        self.keep = (-1.0 / (0.050 * rate)).exp() as f32;
        self.floor = 10.0f32.powf(-45.0 / 10.0);
        self.reset();
    }
    pub fn reset(&mut self) {
        self.held_db = 0.0;
        self.power = 0.0;
    }
    pub fn idle(&mut self, n: i32) {
        self.power *= self.keep.powf(n as f32);
        self.held_db -= self.fall_per_sample * (n as f32);
        if self.held_db < 0.0 {
            self.held_db = 0.0;
        }
    }
    pub fn cut_db(&mut self, want_db: f32, samples: &[f32]) -> f32 {
        for &s in samples {
            self.power = self.keep * self.power + (1.0 - self.keep) * s * s;
        }
        self.held_db -= self.fall_per_sample * (samples.len() as f32);
        if self.held_db < 0.0 {
            self.held_db = 0.0;
        }
        if self.power > self.floor && want_db > self.held_db {
            self.held_db = want_db;
        }
        if want_db > self.held_db { want_db } else { self.held_db }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsWetBell {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl RsWetBell {
    pub const fn new() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 }
    }
    pub fn set(&mut self, db: f64, hz: f64, q: f64, fs: i32) {
        let rate = (if fs > 0 { fs } else { 48000 }) as f64;
        let c = biquad_design::peaking_by_q(rate, hz, q, db);
        self.b0 = c.b0;
        self.b1 = c.b1;
        self.b2 = c.b2;
        self.a1 = c.a1;
        self.a2 = c.a2;
    }
    #[inline]
    pub fn run(&self, x: f64, z1: &mut f64, z2: &mut f64) -> f64 {
        let y = self.b0 * x + *z1;
        *z1 = self.b1 * x - self.a1 * y + *z2;
        *z2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsWetSide {
    pub h1: f64,
    pub h2: f64,
    pub d1: f64,
    pub d2: f64,
    pub lp: f64,
}

impl RsWetSide {
    pub const fn new() -> Self {
        Self { h1: 0.0, h2: 0.0, d1: 0.0, d2: 0.0, lp: 0.0 }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RsWetPeak {
    pub hi: RsWetBell,
    pub dip: RsWetBell,
    pub mid_bell: RsWetBell,
    pub left: RsWetSide,
    pub right: RsWetSide,
    pub mz1: f64,
    pub mz2: f64,
    pub g: f64,
    pub xk: f64,
    pub cross: f64,
    pub mid: u8,
}

impl RsWetPeak {
    pub const fn new() -> Self {
        Self {
            hi: RsWetBell::new(),
            dip: RsWetBell::new(),
            mid_bell: RsWetBell::new(),
            left: RsWetSide::new(),
            right: RsWetSide::new(),
            mz1: 0.0,
            mz2: 0.0,
            g: 1.0,
            xk: 0.0,
            cross: 0.0,
            mid: 0,
        }
    }
    pub fn prepare_default(&mut self, fs: i32) {
        let rate = if fs > 0 { fs } else { 48000 };
        self.mid = 1;
        self.mid_bell.set(0.12, 427.0, 1.0, rate);
        self.hi.set(3.0, 5000.0, 0.9, rate);
        self.dip.set(-0.6, 500.0, 3.0, rate);
        self.g = 10.0f64.powf(1.2 / 20.0);
        self.xk = 1.0 - (-TAU * 2500.0 / (rate as f64)).exp();
        self.cross = 0.12;
        self.left = RsWetSide::new();
        self.right = RsWetSide::new();
        self.mz1 = 0.0;
        self.mz2 = 0.0;
    }
    #[inline]
    fn one(hi: &RsWetBell, dip: &RsWetBell, g: f64, x: f32, s: &mut RsWetSide) -> f32 {
        let y = hi.run(x as f64, &mut s.h1, &mut s.h2);
        let v = dip.run((y as f32) as f64, &mut s.d1, &mut s.d2) as f32;
        ((v as f64) * g) as f32
    }
    pub fn process(&mut self, l: &mut f32, r: &mut f32) {
        *l = Self::one(&self.hi, &self.dip, self.g, *l, &mut self.left);
        *r = Self::one(&self.hi, &self.dip, self.g, *r, &mut self.right);
        if self.mid != 0 {
            let m = 0.5 * ((*l as f64) + (*r as f64));
            let sd = 0.5 * ((*l as f64) - (*r as f64));
            let y = self.mid_bell.run(m, &mut self.mz1, &mut self.mz2);
            *l = (y + sd) as f32;
            *r = (y - sd) as f32;
        }
        self.left.lp += self.xk * ((*l as f64) - self.left.lp);
        self.right.lp += self.xk * ((*r as f64) - self.right.lp);
        let hl = (*l as f64) - self.left.lp;
        let hr = (*r as f64) - self.right.lp;
        *l = ((*l as f64) + self.cross * hr) as f32;
        *r = ((*r as f64) + self.cross * hl) as f32;
    }
}

#[inline(never)]
pub fn audio_engine_watermark_bytes() -> u32 {
    obfstr::obfstr! {
        let s = concat!(
            "Created by AP0F | AudioEngine ",
            env!("ZEBRA_BUILD_FINGERPRINT")
        );
    }
    let mut acc = 0x4150_3046u32;
    for &b in core::hint::black_box(s.as_bytes()) {
        acc = acc.rotate_left(5) ^ (b as u32);
    }
    core::hint::black_box(acc)
}
