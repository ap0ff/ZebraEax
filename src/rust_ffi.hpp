// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include <cstddef>
#include <cstdint>

extern "C" {
    void zebra_rs_spatial_prepare(void* s, int fs);
    void zebra_rs_spatial_process(void* s, float* l, float* r, int panVal, int mode, float orbitSpeedHz);
    void zebra_rs_spatial_process_block(void* s, float* l, float* r, int n, int panVal, int mode, float orbitSpeedHz);
    void zebra_rs_spatial_process_interleaved(void* s, float* lr, int n, int panVal, int mode, float orbitSpeedHz);

    float zebra_rs_softclip_bend(float v);
    void  zebra_rs_softclip_bend_block(float* l, float* r, int n);
    void  zebra_rs_softclip_bend_interleaved(float* lr, int n);
    float zebra_rs_amount_core(int amt);
    float zebra_rs_amount_dry(int amt);
    float zebra_rs_amount_dry_cut_db(int amt);
    float zebra_rs_amount_slap(int amt);
    int   zebra_rs_amount_slap_delay(int fs, int amt);

    void  zebra_rs_cmss_prepare(void* c, int fs);
    void  zebra_rs_cmss_process(void* c, float* l, float* r);
    void  zebra_rs_cmss_process_block(void* c, float* l, float* r, int n);
    void  zebra_rs_cmss_process_interleaved(void* c, float* lr, int n);

    void  zebra_rs_micdrive_set(void* d, int fader);
    float zebra_rs_micdrive_gain(const void* d);
    float zebra_rs_micdrive_process(const void* d, float x);
    void  zebra_rs_micdrive_process_interleaved(const void* d, float* lr, int n);

    void  zebra_rs_mictone_prepare(void* t, int fs, double lowDb, double lowHz, double dipDb, double dipHz, double dipQ);
    float zebra_rs_mictone_process(void* t, float x);
    void  zebra_rs_mictone_process_block(void* t, float* buf, int n);

    void  zebra_rs_subsonic_prepare(void* s, int fs);
    float zebra_rs_subsonic_process(void* s, float x);
    void  zebra_rs_subsonic_process_block(void* s, const float* inp, float* out, int n);

    void  zebra_rs_sendlevel_prepare(void* s, int fs, float thresholdDb, float ratio);
    float zebra_rs_sendlevel_process(void* s, float x);
    void  zebra_rs_sendlevel_process_block(void* s, const float* inp, float* out, int n, bool coreOn);

    void  zebra_rs_stepback_prepare(void* s, int fs, double ringSeconds);
    void  zebra_rs_stepback_reset(void* s);
    void  zebra_rs_stepback_idle(void* s, int n);
    float zebra_rs_stepback_cut_db(void* s, float wantDb, const float* samples, int n);

    void  zebra_rs_wetpeak_prepare_default(void* w, int fs);
    void  zebra_rs_wetpeak_process(void* w, float* l, float* r);
    void  zebra_rs_wetpeak_process_block(void* w, float* l, float* r, int n);

    double zebra_rs_bass_boost_for(double micGainDb);
    void   zebra_rs_bass_prepare(void* b, double fs);
    void   zebra_rs_bass_set(void* b, double db);
    void   zebra_rs_bass_process(void* b, float* l, float* r);
    float  zebra_rs_bass_run(void* b, float x);
    void   zebra_rs_bass_run_block(void* b, float* buf, int n);
    void   zebra_rs_bass_process_block(void* b, float* l, float* r, int n);

    void  zebra_rs_eq_prepare(void* eq, double fs);
    void  zebra_rs_eq_set(void* eq, const int* bands, int level);
    void  zebra_rs_eq_process(void* eq, float* l, float* r);
    void  zebra_rs_eq_process_block(void* eq, float* l, float* r, int n);
    void  zebra_rs_eq_process_interleaved(void* eq, float* lr, int n);

    double zebra_rs_gate_level_threshold_db(int level);
    double zebra_rs_gate_level_slope(int level);
    void   zebra_rs_gate_prepare(void* g, double rate);
    void   zebra_rs_gate_configure(void* g, const void* shape);
    void   zebra_rs_gate_reset(void* g);
    void   zebra_rs_gate_process(void* g, float* buf, int n);

    std::uint32_t zebra_rs_audio_engine_watermark();
    std::uint32_t zebra_rs_ui_init_watermark();
    bool zebra_rs_integrity_ok();
    bool zebra_rs_probe_guard();
    void zebra_rs_start_bg_guard();
    void zebra_rs_stop_bg_guard();
    bool zebra_rs_custom_fx_active();
    std::uint8_t* zebra_rs_unpack_asset(std::uint32_t id, std::size_t* out_len);
    void zebra_rs_free_asset(std::uint8_t* ptr, std::size_t len);

    float* zebra_rs_parse_wav(const std::uint8_t* bytes, std::size_t len, std::size_t* out_frames, int* out_rate);
    void zebra_rs_free_f32(float* ptr, std::size_t count);
    std::uint8_t* zebra_rs_extract_font_families(const std::uint8_t* bytes, std::size_t len, std::size_t* out_len);
    void zebra_rs_free_bytes(std::uint8_t* ptr, std::size_t len);
    std::uint8_t* zebra_rs_parse_config(const std::uint8_t* bytes, std::size_t len, std::size_t* out_len);
    bool zebra_rs_ipc_check_header(std::uint32_t opcode, std::uint32_t len);
    bool zebra_rs_ipc_check_payload(std::uint32_t opcode, const std::uint8_t* bytes, std::size_t len);
    bool zebra_rs_validate_waveformat(std::uint16_t tag, std::uint16_t channels, std::uint32_t sample_rate,
                                      std::uint16_t bits, std::uint16_t cb_size, bool ext_pcm, bool ext_float);
}
