// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include "../equalizer/graphic_equalizer.hpp"
#include "cmss3d.hpp"
#include "soft_clip.hpp"

namespace mix {

struct OutChain {
    eqb::GraphicEQ eq;
    CMSS3D cmss;
    SoftClip clip;

    void prepare(int fs) {
        eq.prepare(fs);
        cmss.prepare(fs);
    }
    inline void process(float& l, float& r, bool eqOn, bool cmssOn) {
        if (eqOn) eq.process(l, r);
        if (cmssOn) cmss.process(l, r);
        clip.process(l, r);
    }
    inline void processBlock(float* l, float* r, int n, bool eqOn, bool cmssOn) {
        if (eqOn) eq.processBlock(l, r, n);
        if (cmssOn) cmss.processBlock(l, r, n);
        clip.processBlock(l, r, n);
    }
    inline void processInterleaved(float* lr, int n, bool eqOn, bool cmssOn) {
        if (eqOn) eq.processInterleaved(lr, n);
        if (cmssOn) cmss.processInterleaved(lr, n);
        clip.processInterleaved(lr, n);
    }
};

}
