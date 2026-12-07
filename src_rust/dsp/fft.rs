// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

use core::f64::consts::TAU;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Cf32 {
    pub re: f32,
    pub im: f32,
}

impl Cf32 {
    #[inline]
    pub const fn new(re: f32, im: f32) -> Self { Self { re, im } }
    #[inline]
    pub fn conj(self) -> Self { Self { re: self.re, im: -self.im } }
    #[inline]
    pub fn add(self, o: Self) -> Self { Self { re: self.re + o.re, im: self.im + o.im } }
    #[inline]
    pub fn sub(self, o: Self) -> Self { Self { re: self.re - o.re, im: self.im - o.im } }
    #[inline]
    pub fn mul(self, o: Self) -> Self {
        Self { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
}

pub struct ConvFft {
    pub n: usize,
    pub log2n: usize,
    pub tw: Vec<Cf32>,
    pub rev: Vec<usize>,
}

impl ConvFft {
    pub fn init(size: usize) -> Self {
        let mut log2n = 0usize;
        while (1usize << log2n) < size {
            log2n += 1;
        }
        let n = 1usize << log2n;
        let half = n / 2;
        let mut tw = Vec::with_capacity(half);
        for k in 0..half {
            let a = -TAU * (k as f64) / (n as f64);
            tw.push(Cf32::new(a.cos() as f32, a.sin() as f32));
        }
        let mut rev = Vec::with_capacity(n);
        for i in 0..n {
            let mut r = 0usize;
            for b in 0..log2n {
                if (i & (1 << b)) != 0 {
                    r |= 1 << (log2n - 1 - b);
                }
            }
            rev.push(r);
        }
        Self { n, log2n, tw, rev }
    }

    pub fn forward(&self, a: &mut [Cf32]) {
        self.run(a, false);
    }

    pub fn inverse(&self, a: &mut [Cf32]) {
        self.run(a, true);
        let s = 1.0f32 / (self.n as f32);
        for c in a.iter_mut().take(self.n) {
            c.re *= s;
            c.im *= s;
        }
    }

    fn run(&self, a: &mut [Cf32], inv: bool) {
        for i in 0..self.n {
            let j = self.rev[i];
            if i < j {
                a.swap(i, j);
            }
        }
        let mut len = 2usize;
        while len <= self.n {
            let half = len >> 1;
            let step = self.n / len;
            for i in (0..self.n).step_by(len) {
                for j in 0..half {
                    let mut w = self.tw[j * step];
                    if inv {
                        w = w.conj();
                    }
                    let u = a[i + j];
                    let v = a[i + j + half].mul(w);
                    a[i + j] = u.add(v);
                    a[i + j + half] = u.sub(v);
                }
            }
            len <<= 1;
        }
    }
}
