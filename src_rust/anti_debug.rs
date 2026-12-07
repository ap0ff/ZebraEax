// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.

use core::sync::atomic::{AtomicBool, Ordering};

static CUSTOM_FX_ALLOWED: AtomicBool = AtomicBool::new(true);

#[cfg(feature = "anti-debug")]
mod imp {
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use super::CUSTOM_FX_ALLOWED;

    static BG_STARTED: AtomicBool = AtomicBool::new(false);
    static BG_STOP: AtomicBool = AtomicBool::new(false);
    static STOP_EVENT: AtomicIsize = AtomicIsize::new(0);

    #[link(name = "kernel32", kind = "raw-dylib")]
    extern "system" {
        fn IsDebuggerPresent() -> i32;
        fn CheckRemoteDebuggerPresent(h_process: *mut c_void, pb_debugger_present: *mut i32) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn CreateEventW(lp_attrs: *mut c_void, manual_reset: i32, initial_state: i32, name: *const u16) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
        fn SetEvent(handle: *mut c_void) -> i32;
    }

    pub fn probe_once() -> bool {
        // SAFETY: Win32 FFI; `IsDebuggerPresent` takes no pointers and reads the current thread PEB.
        let mut detected = unsafe { IsDebuggerPresent() != 0 };
        if !detected {
            let mut remote: i32 = 0;
            // SAFETY: Valid current-process pseudo-handle and stack-allocated `i32` output pointer.
            let ok = unsafe { CheckRemoteDebuggerPresent(GetCurrentProcess(), &mut remote) };
            if ok != 0 && remote != 0 {
                detected = true;
            }
        }
        if detected {
            CUSTOM_FX_ALLOWED.store(false, Ordering::Release);
        }
        core::hint::black_box(!detected)
    }

    pub fn start_bg() {
        if BG_STARTED.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
            return;
        }
        // SAFETY: Unnamed manual-reset Win32 event with valid null security and name pointers.
        let evt = unsafe { CreateEventW(core::ptr::null_mut(), 1, 0, core::ptr::null()) };
        STOP_EVENT.store(evt as isize, Ordering::Release);
        let _ = std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(move || {
                loop {
                    let h = STOP_EVENT.load(Ordering::Acquire) as *mut c_void;
                    if !h.is_null() {
                        // SAFETY: `h` is a non-null event handle created above and never closed until exit.
                        unsafe { WaitForSingleObject(h, 2500) };
                    } else {
                        std::thread::sleep(core::time::Duration::from_millis(2500));
                    }
                    if BG_STOP.load(Ordering::Acquire) {
                        break;
                    }
                    probe_once();
                }
            });
    }

    pub fn stop_bg() {
        BG_STOP.store(true, Ordering::Release);
        let h = STOP_EVENT.load(Ordering::Acquire) as *mut c_void;
        if !h.is_null() {
            // SAFETY: `h` is a non-null manual-reset event handle created by `start_bg`.
            unsafe { SetEvent(h) };
        }
    }
}

#[cfg(not(feature = "anti-debug"))]
mod imp {
    pub fn probe_once() -> bool { true }
    pub fn start_bg() {}
    pub fn stop_bg() {}
}

pub fn probe_checkpoint() -> bool {
    let _ = imp::probe_once();
    CUSTOM_FX_ALLOWED.load(Ordering::Acquire)
}

pub fn start_background_monitor() {
    imp::probe_once();
    imp::start_bg();
}

pub fn stop_background_monitor() {
    imp::stop_bg();
}

#[no_mangle]
pub extern "C" fn zebra_rs_probe_guard() -> bool {
    probe_checkpoint()
}

#[no_mangle]
pub extern "C" fn zebra_rs_start_bg_guard() {
    start_background_monitor();
}

#[no_mangle]
pub extern "C" fn zebra_rs_stop_bg_guard() {
    stop_background_monitor();
}

#[no_mangle]
pub extern "C" fn zebra_rs_custom_fx_active() -> bool {
    CUSTOM_FX_ALLOWED.load(Ordering::Acquire)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_probe_guard_no_debugger_allows_custom_fx() {
        assert!(probe_checkpoint());
        assert!(zebra_rs_custom_fx_active());
    }
}
