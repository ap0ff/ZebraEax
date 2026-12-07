// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include <cmath>

namespace mix {

struct SoftClip {
    static constexpr float KNEE = 0.97f;
    static inline float bend(float v) {
#ifdef ZEBRA_RUST_HOST
        return zebra_rs_softclip_bend(v);
#else
        const float a = fabsf(v);
        if (a <= KNEE) return v;
        const float y = KNEE + (1.0f - KNEE) * tanhf((a - KNEE) / (1.0f - KNEE));
        return v < 0.0f ? -y : y;
#endif
    }
    inline void process(float& l, float& r) { l = bend(l); r = bend(r); }
    inline void processBlock(float* l, float* r, int n) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_softclip_bend_block(l, r, n);
        return;
#endif
        for (int i = 0; i < n; ++i) process(l[i], r[i]);
    }
    inline void processInterleaved(float* lr, int n) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_softclip_bend_interleaved(lr, n);
        return;
#endif
        for (int i = 0; i < n; ++i) process(lr[2 * i], lr[2 * i + 1]);
    }
};

}
