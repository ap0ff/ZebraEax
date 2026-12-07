// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include <cmath>
#include <atomic>
#include <algorithm>

namespace mix {

enum Spatial3DMode {
    PAN_MODE_STEREO = 0,    // Standard clean stereo balance / equal power
    PAN_MODE_BINAURAL = 1,  // 3D Binaural with ITD (ear delay) and Head-Shadow HRTF
    PAN_MODE_ORBIT = 2      // 8D continuous 360 degree rotation
};

struct Spatial3D {
    static const int MAX_ITD = 64; // ~1.33 ms at 48kHz (human ITD is ~0.65ms max)
    float dLeft[MAX_ITD] = {0};
    float dRight[MAX_ITD] = {0};
    int pos = 0;

    // 1-pole head-shadow lowpass filters
    float lpLeft = 0.0f, lpRight = 0.0f;
    float alphaShadow = 0.0f;

    // 8D Orbit phase accumulator
    float orbitPhase = 0.0f;
    int sampleRate = 48000;

    void prepare(int fs) {
#ifdef ZEBRA_RUST_HOST
        static_assert(sizeof(Spatial3D) == 536, "Spatial3D Rust ABI mismatch");
        zebra_rs_spatial_prepare(this, fs);
        return;
#endif
        sampleRate = (fs > 0) ? fs : 48000;
        // Head shadow filter cutoff around 2200 Hz
        alphaShadow = expf(-2.0f * 3.14159265f * 2200.0f / (float)sampleRate);
        for (int i = 0; i < MAX_ITD; ++i) {
            dLeft[i] = 0.0f;
            dRight[i] = 0.0f;
        }
        pos = 0;
        lpLeft = lpRight = 0.0f;
        orbitPhase = 0.0f;
    }

    // Process a stereo pair (l, r) with target pan (-100 to +100) and mode
    inline void process(float& l, float& r, int panVal, int mode, float orbitSpeedHz = 0.15f) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_spatial_process(this, &l, &r, panVal, mode, orbitSpeedHz);
        return;
#endif
        // If center and mode 0, pass-through
        if (panVal == 0 && mode == PAN_MODE_STEREO) return;

        float effectivePan = (float)panVal;

        // 8D Orbit Mode: automatically rotate pan from -100 to +100
        if (mode == PAN_MODE_ORBIT) {
            orbitPhase += 2.0f * 3.14159265f * orbitSpeedHz / (float)sampleRate;
            if (orbitPhase >= 2.0f * 3.14159265f) orbitPhase -= 2.0f * 3.14159265f;
            effectivePan = 100.0f * sinf(orbitPhase);
        }

        // Clamp to [-100, 100]
        if (effectivePan < -100.0f) effectivePan = -100.0f;
        if (effectivePan > 100.0f) effectivePan = 100.0f;

        const float p = effectivePan / 100.0f; // -1.0 (Full L) to +1.0 (Full R)

        if (mode == PAN_MODE_BINAURAL || mode == PAN_MODE_ORBIT) {
            // 3D Binaural Mode:
            dLeft[pos] = l;
            dRight[pos] = r;

            const float absP = fabsf(p);
            const int itdSamples = (int)roundf(absP * 28.0f); // ~0.6ms max delay

            if (p < 0.0f) {
                // Sound on the LEFT:
                int rPos = pos - itdSamples;
                if (rPos < 0) rPos += MAX_ITD;
                const float farR = dRight[rPos];

                lpRight += (1.0f - alphaShadow) * (farR - lpRight);

                const float gainFar = std::max(0.0f, 1.0f - absP * 0.96f);
                const float gainNear = 1.0f + absP * 0.15f;

                l = l * gainNear + r * (absP * 0.5f);
                r = lpRight * gainFar;

                if (absP >= 0.98f) r = 0.0f;
            } else if (p > 0.0f) {
                // Sound on the RIGHT:
                int lPos = pos - itdSamples;
                if (lPos < 0) lPos += MAX_ITD;
                const float farL = dLeft[lPos];

                lpLeft += (1.0f - alphaShadow) * (farL - lpLeft);

                const float gainFar = std::max(0.0f, 1.0f - absP * 0.96f);
                const float gainNear = 1.0f + absP * 0.15f;

                r = r * gainNear + l * (absP * 0.5f);
                l = lpLeft * gainFar;

                if (absP >= 0.98f) l = 0.0f;
            }

            if (++pos >= MAX_ITD) pos = 0;
        } else {
            // Standard Clean Pan / Constant-Power Panning:
            // Full left (-1.0): Right is completely 0, Left receives full folded audio
            // Full right (+1.0): Left is completely 0, Right receives full folded audio
            if (p < 0.0f) {
                const float k = -p; // 0.0 to 1.0
                const float inR = r;
                l = l + inR * (k * 0.707f);
                r = inR * (1.0f - k);
                if (k >= 0.98f) r = 0.0f;
            } else if (p > 0.0f) {
                const float k = p; // 0.0 to 1.0
                const float inL = l;
                r = r + inL * (k * 0.707f);
                l = inL * (1.0f - k);
                if (k >= 0.98f) l = 0.0f;
            }
        }
    }

    inline void processBlock(float* l, float* r, int n, int panVal, int mode, float orbitSpeedHz = 0.15f) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_spatial_process_block(this, l, r, n, panVal, mode, orbitSpeedHz);
        return;
#endif
        if (panVal == 0 && mode == PAN_MODE_STEREO) return;
        for (int i = 0; i < n; ++i) process(l[i], r[i], panVal, mode, orbitSpeedHz);
    }

    inline void processInterleaved(float* lr, int n, int panVal, int mode, float orbitSpeedHz = 0.15f) {
#ifdef ZEBRA_RUST_HOST
        zebra_rs_spatial_process_interleaved(this, lr, n, panVal, mode, orbitSpeedHz);
        return;
#endif
        if (panVal == 0 && mode == PAN_MODE_STEREO) return;
        for (int i = 0; i < n; ++i) process(lr[2 * i], lr[2 * i + 1], panVal, mode, orbitSpeedHz);
    }
};

} // namespace mix
