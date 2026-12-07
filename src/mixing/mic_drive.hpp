// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include <cmath>

namespace mix {

struct MicDrive {
    static constexpr float RELEASE = 0.002f;

    float k = 0.0f, bend = 0.0f;

    void set(int fader) {
#ifdef ZEBRA_RUST_HOST
        static_assert(sizeof(MicDrive) == 8, "MicDrive Rust ABI mismatch");
        zebra_rs_micdrive_set(this, fader);
        return;
#endif
        const float amt = fader <= 100 ? 0.0f : (fader - 100) / 900.0f;
        k = amt <= 0.0f ? 0.0f : 1.0f + 6.0f * amt;
        const float want = k <= 0.0f ? 0.0f : tanhf(k);
        if (want >= bend) bend = want;
        else { bend -= RELEASE; if (bend < want) bend = want; }
    }
    float gain() const {
#ifdef ZEBRA_RUST_HOST
        return zebra_rs_micdrive_gain(this);
#else
        return k <= 0.0f ? 1.0f : k / tanhf(k);
#endif
    }
    inline float process(float x) const {
#ifdef ZEBRA_RUST_HOST
        return zebra_rs_micdrive_process(this, x);
#else
        return bend <= 0.0f ? x : tanhf(x * bend) / bend;
#endif
    }
    inline void processInterleaved(float* lr, int n) const {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_micdrive_process_interleaved(this, lr, n);
        return;
#endif
        if (bend <= 0.0f) return;
        for (int i = 0; i < n * 2; ++i) lr[i] = tanhf(lr[i] * bend) / bend;
    }
};

}
