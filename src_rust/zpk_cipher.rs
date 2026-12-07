// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![forbid(unsafe_code)]

#[inline]
pub fn splitmix64_step(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

pub struct KeyStream {
    k0: u64,
    k1: u64,
    k2: u64,
    k3: u64,
    ctr: u64,
    buf: [u8; 8],
    used: usize,
}

impl KeyStream {
    pub fn new(key: &[u8; 32]) -> Self {
        Self {
            k0: u64::from_le_bytes([key[0], key[1], key[2], key[3], key[4], key[5], key[6], key[7]]),
            k1: u64::from_le_bytes([key[8], key[9], key[10], key[11], key[12], key[13], key[14], key[15]]),
            k2: u64::from_le_bytes([key[16], key[17], key[18], key[19], key[20], key[21], key[22], key[23]]),
            k3: u64::from_le_bytes([key[24], key[25], key[26], key[27], key[28], key[29], key[30], key[31]]),
            ctr: 0,
            buf: [0; 8],
            used: 8,
        }
    }

    #[inline]
    pub fn next_mask(&mut self) -> u8 {
        if self.used >= 8 {
            let mix = splitmix64_step(self.k0 ^ self.ctr)
                ^ splitmix64_step(self.k1.wrapping_add(self.ctr.rotate_left(13)))
                ^ self.k2.rotate_right((self.ctr & 63) as u32)
                ^ self.k3.wrapping_mul(self.ctr | 1);
            self.k0 = self.k0.rotate_left(7) ^ mix;
            self.k1 = self.k1.wrapping_add(0x9e37_79b9_7f4a_7c15);
            self.k2 ^= mix.rotate_right(11);
            self.k3 = self.k3.wrapping_add(mix | 1);
            self.buf = mix.to_le_bytes();
            self.ctr = self.ctr.wrapping_add(1);
            self.used = 0;
        }
        let b = self.buf[self.used];
        self.used += 1;
        b
    }

    pub fn xor_in_place(&mut self, buf: &mut [u8]) {
        for b in buf.iter_mut() {
            *b ^= self.next_mask();
        }
    }
}
