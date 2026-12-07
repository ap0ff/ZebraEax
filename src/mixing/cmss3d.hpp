// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include <cmath>

namespace mix {

struct CMSS3D {
    static const int ITD = 12;
    float dl[ITD] = {0}; int pos = 0;
    float lpX = 0.f, lpS = 0.f;
    float aX = 0.f, aS = 0.f;
    void prepare(int fs) {
#ifdef ZEBRA_RUST_HOST
        static_assert(sizeof(CMSS3D) == 68, "CMSS3D Rust ABI mismatch");
        zebra_rs_cmss_prepare(this, fs);
        return;
#endif
        aX = expf(-2.0f * 3.14159265f * 1400.0f / fs);
        aS = expf(-2.0f * 3.14159265f * 200.0f / fs);
        for (int i = 0; i < ITD; ++i) dl[i] = 0.f;
        pos = 0; lpX = lpS = 0.f;
    }
    inline void process(float& l, float& r) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_cmss_process(this, &l, &r);
        return;
#endif
        const float m = 0.5f * (l + r), s = 0.5f * (l - r);

        const float md = dl[pos]; dl[pos] = m; if (++pos >= ITD) pos = 0;
        lpX += (1.0f - aX) * (md - lpX);
        const float x = 0.35f * lpX;

        lpS += (1.0f - aS) * (s - lpS);
        const float sw = s + 0.8f * (s - lpS);
        const float G = 0.89f;
        l = G * (m + x + sw);
        r = G * (m + x - sw);
    }
    inline void processBlock(float* l, float* r, int n) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_cmss_process_block(this, l, r, n);
        return;
#endif
        for (int i = 0; i < n; ++i) process(l[i], r[i]);
    }
    inline void processInterleaved(float* lr, int n) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_cmss_process_interleaved(this, lr, n);
        return;
#endif
        for (int i = 0; i < n; ++i) process(lr[2 * i], lr[2 * i + 1]);
    }
};

}
