// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>

namespace fontfile {

using Bytes = std::vector<unsigned char>;

inline uint16_t be16(const Bytes& b, size_t at) { return at + 2 <= b.size() ? (uint16_t)(b[at] << 8 | b[at + 1]) : 0; }
inline uint32_t be32(const Bytes& b, size_t at) { return at + 4 <= b.size() ? (uint32_t)be16(b, at) << 16 | be16(b, at + 2) : 0; }

inline bool inBounds(size_t base, size_t len, size_t total) {
    return base <= total && len <= total - base;
}

inline std::wstring familyAt(const Bytes& b, size_t face) {
    if (!inBounds(face, 12, b.size())) return L"";
    const uint16_t tables = std::min<uint16_t>(be16(b, face + 4), 256);
    if (!inBounds(face + 12, 16 * (size_t)tables, b.size())) return L"";
    for (uint16_t t = 0; t < tables; ++t) {
        const size_t rec = face + 12 + 16 * (size_t)t;
        if (memcmp(&b[rec], OBFA("name"), 4) != 0) continue;
        const size_t name = be32(b, rec + 8);
        if (!inBounds(name, 6, b.size())) return L"";
        const size_t strRel = be16(b, name + 4);
        if (!inBounds(name, strRel, b.size())) return L"";
        const size_t strings = name + strRel;
        const uint16_t count = std::min<uint16_t>(be16(b, name + 2), 4096);
        std::wstring best;
        int bestRank = 0;
        size_t budget = 1 << 16;
        for (uint16_t i = 0; i < count && bestRank < 2 && budget; ++i) {
            const size_t r = name + 6 + 12 * (size_t)i;
            if (!inBounds(r, 12, b.size())) break;
            const uint16_t platform = be16(b, r), encoding = be16(b, r + 2), language = be16(b, r + 4), id = be16(b, r + 6);
            const size_t len = be16(b, r + 8), rel = be16(b, r + 10);
            if (id != 1 || platform != 3 || (encoding != 0 && encoding != 1 && encoding != 10)) continue;
            if (!inBounds(strings, rel, b.size()) || !inBounds(strings + rel, len, b.size())) continue;
            const size_t at = strings + rel;
            std::wstring s;
            const size_t take = std::min(len, std::min<size_t>(512, budget));
            budget -= take;
            for (size_t k = 0; k + 1 < take; k += 2)
                if (const wchar_t c = (wchar_t)be16(b, at + k)) s.push_back(c);
            const int rank = language == 0x0409 ? 2 : 1;
            if (!s.empty() && rank > bestRank) {
                best = s;
                bestRank = rank;
            }
        }
        return best;
    }
    return L"";
}

inline std::vector<std::wstring> families(const std::wstring& path) {
    std::vector<std::wstring> out;
    const HANDLE f = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE) return out;
    LARGE_INTEGER size{};
    Bytes b;
    if (GetFileSizeEx(f, &size) && size.QuadPart >= 12 && size.QuadPart <= (64LL << 20)) {
        b.resize((size_t)size.QuadPart);
        size_t total = 0;
        while (total < b.size()) {
            DWORD got = 0;
            const DWORD want = (DWORD)std::min<size_t>(b.size() - total, 1u << 20);
            if (!ReadFile(f, b.data() + total, want, &got, nullptr) || got == 0) break;
            total += got;
        }
        if (total != b.size()) b.clear();
    }
    CloseHandle(f);
    if (b.size() < 12) return out;
#ifdef ZEBRA_RUST_HOST
    size_t jlen = 0;
    uint8_t* rawNames = zebra_rs_extract_font_families(b.data(), b.size(), &jlen);
    if (!rawNames || jlen == 0) {
        if (rawNames) zebra_rs_free_bytes(rawNames, jlen);
        return out;
    }
    const std::string joined((const char*)rawNames, jlen);
    zebra_rs_free_bytes(rawNames, jlen);
    size_t p = 0;
    while (p < joined.size()) {
        size_t nl = joined.find('\n', p);
        if (nl == std::string::npos) nl = joined.size();
        const std::string seg = joined.substr(p, nl - p);
        if (!seg.empty()) {
            const int wn = MultiByteToWideChar(CP_UTF8, 0, seg.data(), (int)seg.size(), nullptr, 0);
            if (wn > 0) {
                std::wstring w(wn, L'\0');
                MultiByteToWideChar(CP_UTF8, 0, seg.data(), (int)seg.size(), &w[0], wn);
                if (std::find(out.begin(), out.end(), w) == out.end()) out.push_back(std::move(w));
            }
        }
        p = nl + 1;
    }
    return out;
#else
    std::vector<size_t> faces;
    if (memcmp(b.data(), OBFA("ttcf"), 4) == 0) {
        for (uint32_t i = 0, n = std::min<uint32_t>(be32(b, 8), 64); i < n; ++i) faces.push_back(be32(b, 12 + 4 * (size_t)i));
    } else {
        faces.push_back(0);
    }
    for (size_t i = 0; i < faces.size(); ++i) {
        const size_t face = faces[i];
        if (std::find(faces.begin(), faces.begin() + (std::ptrdiff_t)i, face) != faces.begin() + (std::ptrdiff_t)i) continue;
        const std::wstring name = familyAt(b, face);
        if (!name.empty() && std::find(out.begin(), out.end(), name) == out.end()) out.push_back(name);
    }
    return out;
#endif
}

}
