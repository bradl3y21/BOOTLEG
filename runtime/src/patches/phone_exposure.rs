//! The phone taken out or put away leaves the scene's exposure easing as it does elsewhere
//! (`bootleg_game::hooks::PhoneExposure`).
//!
//! What the title does (retail build, image offsets): the phone's script sets a script timecycle
//! modifier when the phone comes up (`_SET_TIMECYCLE_MODIFIER_BY_HASH` with 0x89fc4a95, through
//! +0x3c23680: the depth of field that blurs the scene behind the phone) and clears it when the
//! phone goes away (`CLEAR_TIMECYCLE_MODIFIER`, +0x3c35f40). Both end in +0x5b7d8f0 with 3, which
//! stores it in a counter (+0x7659800): while it is above 0, +0x55530a0 drops its averaged history
//! and counts it down, one a frame. For those 3 frames the auto exposure takes its target at once
//! instead of easing to it, and with the phone in view the target is about half a stop away: the
//! scene steps brighter or darker on the frame the phone comes up, and back on the frame it goes.
//!
//! So both are hooked: around the phone's set, and around the clear while the phone's modifier is
//! the one set, the counter goes back to what it held before, where the call only wrote its own 3.
//! The modifier and its blur stay; every other set, clear and reset (camera cuts) is the title's.
//!
//! Before anything is written: the set and the clear whole (their writes of the script's modifier
//! and their request of 3), the request, and the counter's reader are checked against the table's
//! FNV-1a region hashes.
//!
//! Ported from PengVIn's `crates/pengvin-loader/src/phone_exposure.rs` (GPL-3.0-or-later).

use std::sync::atomic::Ordering::{Acquire, Relaxed};
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicUsize};
use std::sync::OnceLock;

use bootleg_game::hooks::PhoneExposure;

static TABLE: OnceLock<PhoneExposure> = OnceLock::new();
static ORIG_SET: AtomicUsize = AtomicUsize::new(0);
static ORIG_CLEAR: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The phone's modifier index, once its set has run.
static PHONE_INDEX: AtomicI32 = AtomicI32::new(-1);

/// FNV-1a 64-bit, as used for the region hashes in the hook table.
fn fnv(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// Whether the fix is left on: on by default, `BOOTLEG_PHONE_EXPOSURE_FIX=0` turns it off.
fn enabled() -> bool {
    match std::env::var("BOOTLEG_PHONE_EXPOSURE_FIX").ok().as_deref().map(str::trim) {
        Some("0" | "off" | "false" | "no" | "OFF" | "FALSE" | "NO") => false,
        _ => true,
    }
}

/// Runs `call`; where `phone`, puts back in `counter` what it held before, if what it holds after
/// is the call's own request (a frame that counted it down in between keeps its count).
fn keep_counter(counter: &AtomicU32, phone: bool, request: u32, call: impl FnOnce()) {
    let before = counter.load(Relaxed);
    call();
    if phone {
        let _ = counter.compare_exchange(request, before, Relaxed, Relaxed);
    }
}

/// Whether the modifier `current` is the phone's: `phone` is its index, once known.
fn is_phone(current: i32, phone: i32) -> bool {
    current >= 0 && current == phone
}

fn counter(base: usize, at: usize) -> &'static AtomicU32 {
    // SAFETY: the title's aligned u32 in its mapped data, for the process.
    unsafe { AtomicU32::from_ptr((base + at) as *mut u32) }
}

fn script_modifier(base: usize, at: usize) -> i32 {
    // SAFETY: the title's i32 in its mapped data.
    unsafe { ((base + at) as *const i32).read_volatile() }
}

extern "system" fn set(hash: u32) -> u64 {
    // SAFETY: set to the checked function before the hook was placed.
    let title: extern "system" fn(u32) -> u64 =
        unsafe { std::mem::transmute(ORIG_SET.load(Acquire)) };
    let Some(t) = TABLE.get() else {
        return title(hash);
    };
    let base = BASE.load(Relaxed);
    let mut made = 0;
    // SAFETY: the title's own call and argument.
    keep_counter(counter(base, t.counter), hash == t.phone, t.request, || {
        made = title(hash);
    });
    if hash == t.phone {
        PHONE_INDEX.store(script_modifier(base, t.script_modifier), Relaxed);
    }
    made
}

extern "system" fn clear() -> u64 {
    // SAFETY: set to the checked function before the hook was placed.
    let title: extern "system" fn() -> u64 =
        unsafe { std::mem::transmute(ORIG_CLEAR.load(Acquire)) };
    let Some(t) = TABLE.get() else {
        return title();
    };
    let base = BASE.load(Relaxed);
    let phone = is_phone(script_modifier(base, t.script_modifier), PHONE_INDEX.load(Relaxed));
    let mut made = 0;
    // SAFETY: the title's own call.
    keep_counter(counter(base, t.counter), phone, t.request, || made = title());
    made
}

/// Installs the phone-exposure fix in the image at `base` (`size` bytes mapped) if it is a build
/// we have the offsets for and the region hashes match. Call before the title runs.
///
/// # Safety
/// `base` maps the supported image of `size` bytes, whose entry point has not run.
pub unsafe fn install(blake3_hex: &str, base: usize, size: usize) {
    if !enabled() {
        tracing::info!("phone exposure: disabled by BOOTLEG_PHONE_EXPOSURE_FIX");
        return;
    }
    let Some(t) = bootleg_game::hooks::hooks(blake3_hex).and_then(|h| h.phone_exposure) else {
        tracing::info!("phone exposure: none for this build, the phone's exposure reset left as it is");
        return;
    };
    for (at, len, hash) in t.regions {
        // SAFETY: inside the mapped image (checked first).
        if at + len > size
            || fnv(unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) }) != hash
        {
            tracing::info!(
                "phone exposure: another title build, the phone's exposure reset left as it is"
            );
            return;
        }
    }
    if TABLE.set(t).is_err() {
        return;
    }
    BASE.store(base, Relaxed);
    let hooks: [(&str, bootleg_game::hooks::Function, usize, &AtomicUsize); 2] = [
        ("set", t.set, set as *const () as usize, &ORIG_SET),
        ("clear", t.clear, clear as *const () as usize, &ORIG_CLEAR),
    ];
    for (name, f, hook, original) in hooks {
        // SAFETY: whole instructions checked by the region hashes, in code yet to run.
        let placed =
            unsafe { bootleg_loader::detour(base + f.rva, f.entry, f.rip_relative, hook, original) };
        if let Err(error) = placed {
            tracing::warn!(
                name,
                %error,
                "phone exposure: not hooked; the phone may still step the scene's exposure"
            );
            return;
        }
    }
    tracing::info!("phone exposure: the phone's modifier leaves the exposure easing");
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQUEST: u32 = 3;

    #[test]
    fn the_phone_s_request_gives_the_counter_back_what_it_held() {
        let cases = [
            ("nothing pending", true, 0, REQUEST, 0),
            ("a cut's reset pending", true, 2, REQUEST, 2),
            ("another modifier", false, 0, REQUEST, REQUEST),
            ("a frame counted it down", true, 0, 2, 2),
        ];
        for (name, phone, before, after, want) in cases {
            let counter = AtomicU32::new(before);
            keep_counter(&counter, phone, REQUEST, || counter.store(after, Relaxed));
            assert_eq!(counter.load(Relaxed), want, "{name}");
        }
    }

    #[test]
    fn only_the_phone_s_modifier_set_is_the_phone_s() {
        assert!(is_phone(3553, 3553));
        assert!(!is_phone(63, 3553), "another modifier");
        assert!(!is_phone(-1, -1), "none set and the phone's never set");
    }
}
