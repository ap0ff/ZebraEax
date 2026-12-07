// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include "eq_config.hpp"

namespace eqb {

struct EqPreset { const wchar_t* name; int band[EQ_BANDS]; };
static const EqPreset EQ_PRESETS[] = {
    {OBFW(L"Flat"),      { 0,  0,  0,  0,  0,  0,  0}},
    {OBFW(L"Bass"),      { 8,  6,  3,  0,  0,  0,  0}},
    {OBFW(L"Treble"),    { 0,  0,  0,  0,  3,  6,  8}},
    {OBFW(L"Vocal"),     {-2, -1,  2,  4,  4,  2,  0}},
    {OBFW(L"Rock"),      { 5,  3, -1, -2,  1,  4,  6}},
    {OBFW(L"Pop"),       {-1,  2,  4,  4,  2,  0, -1}},
    {OBFW(L"Jazz"),      { 4,  3,  1,  2, -1,  2,  4}},
    {OBFW(L"Classical"), { 4,  3,  0,  0,  0,  2,  4}},
    {OBFW(L"Dance"),     { 7,  5,  1,  0,  2,  5,  6}},
    {OBFW(L"Acoustic"),  { 4,  3,  1,  1,  2,  3,  3}},
};
static const int NUM_EQ_PRESETS = (int)(sizeof(EQ_PRESETS) / sizeof(EQ_PRESETS[0]));

}
