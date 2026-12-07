// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include <algorithm>
#include <atomic>
#include <cstdint>
#include <deque>
#include <vector>
#include "sound_board.hpp"

namespace clip {

class Recorder {
public:
    Recorder() = default;

    void start() {
        on_.store(false, std::memory_order_release);
        while (inFeed_.load(std::memory_order_acquire) != 0) {}
        if (ring_.size() != RING) ring_.assign(RING, 0);
        w_.store(0, std::memory_order_relaxed);
        r_.store(0, std::memory_order_relaxed);
        on_.store(true, std::memory_order_release);
    }

    void stop() {
        on_.store(false, std::memory_order_release);
    }

    void releaseIfIdle() {
        if (on_.load(std::memory_order_acquire) || ring_.empty()) return;
        if (inFeed_.load(std::memory_order_acquire) != 0) return;
        if (w_.load(std::memory_order_acquire) == r_.load(std::memory_order_relaxed)) {
            std::vector<short>().swap(ring_);
            w_.store(0, std::memory_order_relaxed);
            r_.store(0, std::memory_order_relaxed);
        }
    }

    bool on() const { return on_.load(std::memory_order_acquire); }

    void feed(const float* lr, size_t frames) {
        if (!on_.load(std::memory_order_acquire)) return;
        inFeed_.fetch_add(1, std::memory_order_acq_rel);
        struct Guard {
            std::atomic<int>& c;
            ~Guard() { c.fetch_sub(1, std::memory_order_release); }
        } guard{inFeed_};
        if (!on_.load(std::memory_order_acquire) || ring_.empty()) return;
        const size_t w = w_.load(std::memory_order_relaxed), r = r_.load(std::memory_order_acquire);
        const size_t want = frames * 2, n = std::min(want, RING - (w - r));
        for (size_t i = 0; i < n; ++i) ring_[(w + i) & MASK] = toShort(lr[i]);
        w_.store(w + n, std::memory_order_release);
    }

    void drain(std::vector<short>& out, size_t most) {
        if (ring_.empty()) return;
        const size_t w = w_.load(std::memory_order_acquire), r = r_.load(std::memory_order_relaxed);
        const size_t room = most > out.size() ? most - out.size() : 0;
        const size_t n = std::min(w - r, room) & ~(size_t)1;
        for (size_t i = 0; i < n; ++i) out.push_back(ring_[(r + i) & MASK]);
        r_.store(r + n, std::memory_order_release);
        if (!on_.load(std::memory_order_acquire) && w == r + n) releaseIfIdle();
    }

private:
    static const size_t RING = (size_t)1 << 18, MASK = RING - 1;
    std::vector<short> ring_;
    std::atomic<size_t> w_{0}, r_{0};
    std::atomic<bool> on_{false};
    std::atomic<int> inFeed_{0};
};

class Backlog {
public:
    size_t capacity() const { return cap_; }
    size_t frames() const { return std::min(cap_, total_); }

    void clear() {
        chunks_.clear();
        staging_.clear();
        total_ = 0;
    }

    void resize(size_t frames) {
        if (frames == cap_) return;
        if (frames == 0) {
            chunks_.clear();
            std::vector<short>().swap(staging_);
            cap_ = 0;
            total_ = 0;
            return;
        }
        cap_ = frames;
        trimOld();
    }

    void push(const short* lr, size_t frames) {
        if (!cap_ || !frames) return;
        if (frames > cap_) {
            chunks_.clear();
            staging_.clear();
            total_ = 0;
            lr += (frames - cap_) * 2;
            frames = cap_;
        }
        staging_.insert(staging_.end(), lr, lr + frames * 2);
        total_ += frames;
        while (staging_.size() >= BLOCK * 2) {
            encodeBlock(staging_.data(), BLOCK);
            staging_.erase(staging_.begin(), staging_.begin() + BLOCK * 2);
        }
        trimOld();
    }

    std::vector<short> last(size_t want) const {
        const size_t have = frames();
        want = std::min(want, have);
        std::vector<short> out;
        if (!want) return out;
        out.reserve(want * 2);
        const size_t skipTotal = total_ - want;
        size_t pos = 0;
        std::vector<short> tmp;
        for (const Block& b : chunks_) {
            const size_t next = pos + b.frames;
            if (next > skipTotal) {
                const size_t takeFrom = skipTotal > pos ? skipTotal - pos : 0;
                if (b.silent) {
                    out.insert(out.end(), (b.frames - takeFrom) * 2, 0);
                } else {
                    decodeBlock(b, tmp);
                    out.insert(out.end(), tmp.begin() + (std::ptrdiff_t)(takeFrom * 2), tmp.end());
                }
            }
            pos = next;
        }
        const size_t stFrames = staging_.size() / 2;
        if (pos + stFrames > skipTotal) {
            const size_t takeFrom = skipTotal > pos ? skipTotal - pos : 0;
            out.insert(out.end(), staging_.begin() + (std::ptrdiff_t)(takeFrom * 2), staging_.end());
        }
        return out;
    }

private:
    static const size_t BLOCK = 4800;

    struct Block {
        uint16_t frames = 0;
        bool silent = false;
        int16_t predL = 0, predR = 0;
        uint8_t idxL = 0, idxR = 0;
        std::vector<uint8_t> nibbles;
    };

    static inline int imaStepAt(int idx) {
        static constexpr int16_t STEP_TBL[89] = {
            7,8,9,10,11,12,13,14,16,17,19,21,23,25,28,31,34,37,41,45,50,55,60,66,73,80,88,97,
            107,118,130,143,157,173,190,209,230,253,279,307,337,371,408,449,494,544,598,658,
            724,796,876,963,1060,1166,1282,1411,1552,1707,1878,2066,2272,2499,2749,3024,3327,
            3660,4026,4428,4871,5358,5894,6484,7132,7845,8630,9493,10442,11487,12635,13899,
            15289,16818,18500,20350,22385,24623,27086,29794,32767
        };
        return STEP_TBL[idx];
    }

    static inline void imaAdvance(uint8_t nib, int delta, int& pred, int& idx) {
        static constexpr int8_t IDX_TBL[16] = {-1,-1,-1,-1,2,4,6,8,-1,-1,-1,-1,2,4,6,8};
        pred += (nib & 8) ? -delta : delta;
        pred = std::clamp(pred, -32768, 32767);
        idx = std::clamp(idx + IDX_TBL[nib & 15], 0, 88);
    }

    static inline uint8_t imaEncStep(int sample, int& pred, int& idx) {
        const int step = imaStepAt(idx);
        int diff = sample - pred;
        uint8_t nib = 0;
        if (diff < 0) { nib = 8; diff = -diff; }
        int delta = step >> 3;
        if (diff >= step) { nib |= 4; diff -= step; delta += step; }
        if (diff >= (step >> 1)) { nib |= 2; diff -= (step >> 1); delta += (step >> 1); }
        if (diff >= (step >> 2)) { nib |= 1; delta += (step >> 2); }
        imaAdvance(nib, delta, pred, idx);
        return nib;
    }

    static inline int16_t imaDecStep(uint8_t nib, int& pred, int& idx) {
        const int step = imaStepAt(idx);
        int delta = step >> 3;
        if (nib & 4) delta += step;
        if (nib & 2) delta += (step >> 1);
        if (nib & 1) delta += (step >> 2);
        imaAdvance(nib, delta, pred, idx);
        return (int16_t)pred;
    }

    void encodeBlock(const short* lr, size_t n) {
        Block b;
        b.frames = (uint16_t)n;
        bool quiet = true;
        for (size_t i = 0; i < n * 2; ++i) {
            if (lr[i] != 0) { quiet = false; break; }
        }
        if (quiet) {
            b.silent = true;
            encPredL_ = encPredR_ = 0;
            chunks_.push_back(std::move(b));
            return;
        }
        b.predL = (int16_t)encPredL_;
        b.predR = (int16_t)encPredR_;
        b.idxL = (uint8_t)encIdxL_;
        b.idxR = (uint8_t)encIdxR_;
        b.nibbles.resize(n);
        for (size_t i = 0; i < n; ++i) {
            const uint8_t nl = imaEncStep(lr[2 * i], encPredL_, encIdxL_);
            const uint8_t nr = imaEncStep(lr[2 * i + 1], encPredR_, encIdxR_);
            b.nibbles[i] = (uint8_t)(nl | (nr << 4));
        }
        chunks_.push_back(std::move(b));
    }

    static void decodeBlock(const Block& b, std::vector<short>& out) {
        out.resize((size_t)b.frames * 2);
        int pl = b.predL, pr = b.predR, il = b.idxL, ir = b.idxR;
        for (size_t i = 0; i < b.frames; ++i) {
            const uint8_t byte = b.nibbles[i];
            out[2 * i] = imaDecStep(byte & 0x0F, pl, il);
            out[2 * i + 1] = imaDecStep((byte >> 4) & 0x0F, pr, ir);
        }
    }

    void trimOld() {
        while (!chunks_.empty() && total_ - chunks_.front().frames >= cap_) {
            total_ -= chunks_.front().frames;
            chunks_.pop_front();
        }
        if (total_ > cap_ && chunks_.empty()) {
            const size_t drop = total_ - cap_;
            staging_.erase(staging_.begin(), staging_.begin() + (std::ptrdiff_t)(drop * 2));
            total_ = cap_;
        }
    }

    std::deque<Block> chunks_;
    std::vector<short> staging_;
    size_t cap_ = 0, total_ = 0;
    int encPredL_ = 0, encPredR_ = 0, encIdxL_ = 0, encIdxR_ = 0;
};

}
