// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once

#include <atomic>
#include <cstddef>
#include <cstdint>

#ifdef ZEBRA_RUST_HOST
#include "build_stamp.h"
#endif

#ifndef ZEBRA_OBF_SEED_HASH
#define ZEBRA_OBF_SEED_HASH 0x415030465A656272ULL
#endif

namespace zebra_obf {

constexpr uint64_t splitmix64(uint64_t x) noexcept {
    x += 0x9E3779B97F4A7C15ULL;
    x = (x ^ (x >> 30)) * 0xBF58476D1CE4E5B9ULL;
    x = (x ^ (x >> 27)) * 0x94D049BB133111EBULL;
    return x ^ (x >> 31);
}

constexpr uint64_t strSeed(uint64_t line, uint64_t counter) noexcept {
    const uint64_t base = static_cast<uint64_t>(ZEBRA_OBF_SEED_HASH);
    return splitmix64(base ^ (line * 0x9E3779B97F4A7C15ULL) ^ ((counter + 1ULL) * 0xBF58476D1CE4E5B9ULL));
}

template <typename CharT, typename UnitT, int Shift, size_t N>
struct EncStr {
    uint64_t seed;
    UnitT data[N]{};
    constexpr EncStr(uint64_t s, const CharT (&str)[N]) noexcept : seed(s) {
        uint64_t st = s;
        for (size_t i = 0; i < N; ++i) {
            st = splitmix64(st ^ static_cast<uint64_t>(i));
            const UnitT k = static_cast<UnitT>(st ^ (st >> Shift));
            data[i] = static_cast<UnitT>(static_cast<UnitT>(str[i]) ^ k);
        }
    }
};

template <typename CharT, typename UnitT, int Shift>
__declspec(noinline) inline const CharT* decodeStr(
    std::atomic<uint8_t>& state, CharT* dst, const UnitT* enc, size_t n, uint64_t seed) noexcept {
    uint8_t expected = 0;
    if (state.compare_exchange_strong(expected, 1, std::memory_order_acq_rel)) {
        const volatile UnitT* ve = enc;
        volatile uint64_t vs = seed;
        uint64_t st = vs;
        for (size_t i = 0; i < n; ++i) {
            st = splitmix64(st ^ static_cast<uint64_t>(i));
            const UnitT k = static_cast<UnitT>(st ^ (st >> Shift));
            dst[i] = static_cast<CharT>(ve[i] ^ k);
        }
        state.store(2, std::memory_order_release);
    } else {
        while (state.load(std::memory_order_acquire) != 2) {}
    }
    return dst;
}

} // namespace zebra_obf

#define ZEBRA_OBF_SEED() ::zebra_obf::strSeed(static_cast<uint64_t>(__LINE__), static_cast<uint64_t>(__COUNTER__))

#define OBFA(lit) ([]() -> const char* { \
    static constexpr ::zebra_obf::EncStr<char, uint8_t, 17, sizeof(lit)> _e(ZEBRA_OBF_SEED(), lit); \
    static std::atomic<uint8_t> _s{0}; \
    static char _b[sizeof(lit)]{}; \
    return _s.load(std::memory_order_acquire) == 2 ? _b : ::zebra_obf::decodeStr<char, uint8_t, 17>(_s, _b, _e.data, sizeof(lit), _e.seed); \
}())

#define OBFW(lit) ([]() -> const wchar_t* { \
    static constexpr ::zebra_obf::EncStr<wchar_t, uint16_t, 21, sizeof(lit) / sizeof(wchar_t)> _e(ZEBRA_OBF_SEED(), lit); \
    static std::atomic<uint8_t> _s{0}; \
    static wchar_t _b[sizeof(lit) / sizeof(wchar_t)]{}; \
    return _s.load(std::memory_order_acquire) == 2 ? _b : ::zebra_obf::decodeStr<wchar_t, uint16_t, 21>(_s, _b, _e.data, sizeof(lit) / sizeof(wchar_t), _e.seed); \
}())
