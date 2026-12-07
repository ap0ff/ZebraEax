// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include "eq_config.hpp"
#include "biquad.hpp"
#include "filter_design.hpp"

namespace eqb {

struct BassBoost {
    Biquad l, r;
    double fs = 48000.0, dB = 0.0;
    void prepare(double fs_) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_bass_prepare(this, fs_);
        return;
#endif
        fs = fs_; l.reset(); r.reset(); set(0.0);
    }

    static double boostFor(double micGainDb) {
        return micGainDb <= 0.0 ? 0.0 : 0.50 * micGainDb;
    }
    void set(double db) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_bass_set(this, db);
        return;
#endif
        if (db == dB && (db != 0.0 || l.b0 == 1.0)) return;
        if (dB == 0.0 && db != 0.0) { l.reset(); r.reset(); }
        dB = db;
        lowShelf(l, fs, BASS_FREQ, dB);
        r.shape(l);
    }
    inline void process(float& L, float& R) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_bass_process(this, &L, &R);
        return;
#endif
        if (dB == 0.0) return;
        L = l.run(L); R = r.run(R);
    }
    inline void processBlock(float* L, float* R, int n) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_bass_process_block(this, L, R, n);
        return;
#endif
        if (dB == 0.0) return;
        for (int i = 0; i < n; ++i) { L[i] = l.run(L[i]); R[i] = r.run(R[i]); }
    }
    inline void runBlock(float* buf, int n) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_bass_run_block(this, buf, n);
        return;
#endif
        if (dB == 0.0) return;
        for (int i = 0; i < n; ++i) buf[i] = l.run(buf[i]);
    }
    inline float run(float x) {
#ifdef ZEBRA_RUST_HOST
        return zebra_rs_bass_run(this, x);
#else
        return dB == 0.0 ? x : l.run(x);
#endif
    }
};

}
