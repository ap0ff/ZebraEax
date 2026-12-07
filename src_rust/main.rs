// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

#![windows_subsystem = "windows"]

use core::ffi::c_void;

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
}

extern "C" {
    fn zebra_cpp_winmain(hi: *mut c_void, n_show: i32) -> i32;
}

#[inline(never)]
fn ui_init_watermark() -> u32 {
    obfstr::obfstr! {
        let seal = concat!(
            "Created by AP0F | UIInit ",
            env!("ZEBRA_BUILD_FINGERPRINT")
        );
    }
    let mut acc = 0x5A45_4252u32;
    for &b in core::hint::black_box(seal.as_bytes()) {
        acc = acc.wrapping_mul(31) ^ (b as u32);
    }
    core::hint::black_box(acc)
}

fn main() {
    // Hardened production panic handler: abort immediately without stack backtrace or literal leaks.
    std::panic::set_hook(Box::new(|_| {
        std::process::abort();
    }));

    // Retain all live DSP FFI kernels in static link graph, decode UI seal, and verify code integrity.
    let _ui_seal = core::hint::black_box(ui_init_watermark());
    let _ad_early = core::hint::black_box(zebra_core::anti_debug::probe_checkpoint());
    let _integrity = core::hint::black_box(zebra_core::integrity::verify_startup_integrity());
    let _kept = zebra_core::retain_ffi_symbols();

    // SAFETY: Invoked once on the primary UI thread; `GetModuleHandleW(null)` returns the host
    // process HINSTANCE and `zebra_cpp_winmain` is the single non-reentrant C++ entry point.
    unsafe {
        let hi = GetModuleHandleW(core::ptr::null());
        // SW_SHOWNORMAL = 1 (equivalent to standard WinMain nShow default when launched normally)
        let code = zebra_cpp_winmain(hi, 1);
        zebra_core::anti_debug::stop_background_monitor();
        std::process::exit(code);
    }
}
