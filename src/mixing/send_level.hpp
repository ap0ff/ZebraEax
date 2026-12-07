// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include <cmath>

namespace mix {

struct SendLevel {
    static constexpr float THRESHOLD_DB = -4.0f, RATIO = 3.0f;
    static constexpr double WINDOW_SEC = 0.200;

    float keep = 0.0f, power = 0.0f, threshold = 0.0f, slope = 0.0f;

    void prepare(int fs, float thresholdDb = THRESHOLD_DB, float ratio = RATIO) {
#ifdef ZEBRA_RUST_HOST
        static_assert(sizeof(SendLevel) == 16, "SendLevel Rust ABI mismatch");
        zebra_rs_sendlevel_prepare(this, fs, thresholdDb, ratio);
        return;
#endif
        keep = (float)std::exp(-1.0 / (WINDOW_SEC * fs));
        threshold = powf(10.0f, thresholdDb / 10.0f);
        slope = 0.5f * (1.0f / ratio - 1.0f);
        power = 0.0f;
    }
    inline float process(float x) {
        power = keep * power + (1.0f - keep) * x * x;
        return power <= threshold ? 1.0f : powf(power / threshold, slope);
    }
    inline void processBlock(const float* in, float* out, int n, bool coreOn) {
#ifdef ZEBRA_RUST_HOST
        static_assert(sizeof(SendLevel) == 16, "SendLevel Rust ABI mismatch");
        zebra_rs_sendlevel_process_block(this, in, out, n, coreOn);
        return;
#endif
        if (coreOn) {
            for (int i = 0; i < n; ++i) out[i] = process(in[i]);
        } else {
            for (int i = 0; i < n; ++i) { (void)process(in[i]); out[i] = 1.0f; }
        }
    }
};

}
