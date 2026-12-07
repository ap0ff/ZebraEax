// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <vector>
#include <string>
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include "partition.hpp"

namespace conv {

class Reverb {
public:
    static const int HEAD_BLOCK = 512;
    static const int TAIL_BLOCK = 4096;
    static const int SPLIT = 8192;

    bool load(const std::wstring& path, int fs, int skip = HEAD_BLOCK) {
        std::vector<float> L, R; int rate = 0;
        if (!readWav(path, L, R, rate)) return false;
        return initFromPcm(std::move(L), std::move(R), rate, fs, skip);
    }
    bool loadFromMemory(const uint8_t* bytes, size_t len, int fs, int skip = HEAD_BLOCK) {
        std::vector<float> L, R; int rate = 0;
        if (!readWavMem(bytes, len, L, R, rate)) return false;
        return initFromPcm(std::move(L), std::move(R), rate, fs, skip);
    }
    void clear() {
        head_.clear();
        if (hasTail_) tail_.clear();
        std::fill(dlL_.begin(), dlL_.end(), 0.f);
        std::fill(dlR_.begin(), dlR_.end(), 0.f);
        dpos_ = 0;
    }
    void process(const float* in, float* outL, float* outR, int n) {
        for (int i = 0; i < n; ++i) {
            float hl, hr; head_.push(in[i], hl, hr);
            if (hasTail_) {
                float tl, tr; tail_.push(in[i], tl, tr);
                const float ol = dlL_[dpos_], orr = dlR_[dpos_];
                dlL_[dpos_] = tl; dlR_[dpos_] = tr;
                if (++dpos_ >= hold_) dpos_ = 0;
                hl += ol; hr += orr;
            }
            outL[i] = hl; outR[i] = hr;
        }
    }

private:
    bool initFromPcm(std::vector<float> L, std::vector<float> R, int rate, int fs, int skip) {
        if (rate != fs || (int)L.size() <= skip) return false;
        if (skip > 0) { L.erase(L.begin(), L.begin() + skip); R.erase(R.begin(), R.begin() + skip); }
        int end = (int)L.size();
        while (end > 1 && fabsf(L[end - 1]) < 1e-5f && fabsf(R[end - 1]) < 1e-5f) --end;
        const int headLen = std::min(end, SPLIT);
        head_.init(HEAD_BLOCK, L.data(), R.data(), headLen);
        hasTail_ = end > SPLIT;
        if (hasTail_) {
            tail_.init(TAIL_BLOCK, L.data() + SPLIT, R.data() + SPLIT, end - SPLIT);
            hold_ = HEAD_BLOCK + SPLIT - TAIL_BLOCK;
            dlL_.assign(hold_, 0.f); dlR_.assign(hold_, 0.f); dpos_ = 0;
        }
        return true;
    }
    static bool readWavMem(const uint8_t* raw, size_t len, std::vector<float>& L, std::vector<float>& R, int& fs) {
        if (!raw || len < 44 || len > (32u << 20)) return false;
#ifdef ZEBRA_RUST_HOST
        size_t frames = 0;
        int rate = 0;
        float* decoded = zebra_rs_parse_wav(raw, len, &frames, &rate);
        if (!decoded || frames == 0 || rate <= 0) {
            if (decoded) zebra_rs_free_f32(decoded, frames * 2);
            return false;
        }
        L.assign(decoded, decoded + frames);
        R.assign(decoded + frames, decoded + frames * 2);
        zebra_rs_free_f32(decoded, frames * 2);
        fs = rate;
        return true;
#else
        if (memcmp(raw, OBFA("RIFF"), 4) != 0 || memcmp(raw + 8, OBFA("WAVE"), 4) != 0) return false;
        size_t pos = 12;
        int ch = 0, bits = 0, fmt = 0; size_t dp = 0, ds = 0; bool hasFmt = false;
        for (int chunks = 0; chunks < 1024 && pos + 8 <= len; ++chunks) {
            const uint8_t* cid = raw + pos;
            uint32_t sz = 0; memcpy(&sz, raw + pos + 4, 4);
            pos += 8;
            if ((size_t)sz > len - pos) return false;
            if (!memcmp(cid, OBFA("fmt "), 4)) {
                if (sz < 16) return false;
                uint16_t a, c, al, bp; uint32_t r, b;
                memcpy(&a, raw + pos, 2); memcpy(&c, raw + pos + 2, 2); memcpy(&r, raw + pos + 4, 4);
                memcpy(&b, raw + pos + 8, 4); memcpy(&al, raw + pos + 12, 2); memcpy(&bp, raw + pos + 14, 2);
                fmt = a; ch = c; fs = (int)r; bits = bp; hasFmt = true;
                if (a == 0xFFFE) {
                    if (sz < 40) return false;
                    fmt = raw[pos + 24] | (raw[pos + 25] << 8);
                }
            } else if (!memcmp(cid, OBFA("data"), 4)) {
                dp = pos; ds = sz; break;
            }
            const size_t pad = ((size_t)sz + 1u) & ~size_t(1);
            pos = (pad <= len - pos) ? (pos + pad) : len;
        }
        const bool okPcm = (fmt == 1 && (bits == 16 || bits == 24 || bits == 32));
        const bool okFlt = (fmt == 3 && (bits == 32 || bits == 64));
        if (!hasFmt || !dp || ch < 1 || ch > 2 || (!okPcm && !okFlt) || fs < 8000 || fs > 384000) return false;
        const size_t bytes = (size_t)bits / 8;
        const size_t n = ds / (bytes * (size_t)ch);
        if (n == 0) return false;
        L.resize(n); R.resize(n);
        for (size_t i = 0; i < n; ++i) {
            for (int c = 0; c < ch; ++c) {
                const unsigned char* q = raw + dp + (i * (size_t)ch + (size_t)c) * bytes;
                double v = 0.0;
                if (fmt == 3 && bits == 32) { float x; memcpy(&x, q, 4); v = std::isfinite(x) ? std::clamp((double)x, -16.0, 16.0) : 0.0; }
                else if (fmt == 3 && bits == 64) { double x; memcpy(&x, q, 8); v = std::isfinite(x) ? std::clamp(x, -16.0, 16.0) : 0.0; }
                else if (bits == 16) { int16_t x; memcpy(&x, q, 2); v = x / 32768.0; }
                else if (bits == 24) {
                    const uint32_t u = ((uint32_t)q[0] << 8) | ((uint32_t)q[1] << 16) | ((uint32_t)q[2] << 24);
                    const int32_t x = (int32_t)u;
                    v = (x >> 8) / 8388608.0;
                }
                else if (bits == 32) { int32_t x; memcpy(&x, q, 4); v = x / 2147483648.0; }
                if (c == 0) L[i] = (float)v;
                if (c == 1 || ch == 1) R[i] = (float)v;
            }
        }
        return true;
#endif
    }
    static bool readWav(const std::wstring& path, std::vector<float>& L,
                        std::vector<float>& R, int& fs) {
        const HANDLE f = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
        if (f == INVALID_HANDLE_VALUE) return false;
        LARGE_INTEGER size{};
        std::vector<uint8_t> buf;
        bool readOk = false;
        if (GetFileSizeEx(f, &size) && size.QuadPart >= 44 && size.QuadPart <= (32LL << 20)) {
            buf.resize((size_t)size.QuadPart);
            size_t total = 0;
            while (total < buf.size()) {
                DWORD got = 0;
                const DWORD want = (DWORD)std::min<size_t>(buf.size() - total, 1u << 20);
                if (!ReadFile(f, buf.data() + total, want, &got, nullptr) || got == 0) break;
                total += got;
            }
            readOk = (total == buf.size());
        }
        CloseHandle(f);
        if (!readOk) return false;
        return readWavMem(buf.data(), buf.size(), L, R, fs);
    }
    Tier head_, tail_;
    bool hasTail_ = false;
    int hold_ = 0, dpos_ = 0;
    std::vector<float> dlL_, dlR_;
};

}
