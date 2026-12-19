//! The saved HDR calibration at launch (`bootleg_game::hooks::HdrCalibration`).
//!
//! The title loads the saved profile on a thread of its own while its main thread runs the
//! renderer's init. The renderer takes the HDR calibration only from its settings listener, as a
//! change, so a profile that applies before that listener is registered (logged once: 11 ms
//! before stage 2 returned) leaves the calibration at the renderer's defaults until the player
//! changes it in the menu. The title assumes the other order; this makes it hold: until stage 2
//! has returned, the manager's pending apply leaves its block pending (`update` keeps the flag
//! up), and the first update after applies it as the title applies any change.
//!
//! Installed only for a run with HDR on: a held block holds every setting in it, and without HDR
//! there is no calibration to lose.
//!
//! Ported from PengVIn's `crates/pengvin-loader/src/hdr_calibration.rs` (GPL-3.0-or-later). The
//! install returns whether the manager's `update` was hooked here, so a diagnostics build's
//! call counter does not try to detour the same entry twice; this hook does the count instead.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bootleg_game::hooks::HdrCalibration;

/// How long a pending block is held for stage 2 at most, from the first time it was held: should
/// a run never reach stage 2, settings still apply.
const HOLD_LIMIT: Duration = Duration::from_secs(20);

static TABLE: OnceLock<HdrCalibration> = OnceLock::new();
static ORIG_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_PENDING_APPLY: AtomicUsize = AtomicUsize::new(0);
static ORIG_RENDER_INIT: AtomicUsize = AtomicUsize::new(0);
/// Renderer init stage 2 has returned: every listener it registers is in the manager's list.
static LISTENERS_READY: AtomicBool = AtomicBool::new(false);
/// When a pending block was first held back.
static HELD_SINCE: OnceLock<Instant> = OnceLock::new();
/// The pending apply held its block back in the update now running: the update re-raises the
/// flag it cleared.
static HELD_NOW: AtomicBool = AtomicBool::new(false);
/// A held block has been applied (logged once).
static HELD_APPLIED: AtomicBool = AtomicBool::new(false);

/// Whether the fix is left on: on by default, `BOOTLEG_HDR_CALIBRATION_FIX=0` turns it off.
fn enabled() -> bool {
    match std::env::var("BOOTLEG_HDR_CALIBRATION_FIX").ok().as_deref().map(str::trim) {
        Some("0" | "off" | "false" | "no" | "OFF" | "FALSE" | "NO") => false,
        _ => true,
    }
}

fn pending_hdr(manager: usize, c: &HdrCalibration) -> u32 {
    // SAFETY: `manager` is the title's SettingsManager, whose pending block holds the field.
    unsafe {
        ((manager + c.pending_block_at + c.hdr_calibration_at) as *const u32).read_unaligned()
    }
}

extern "system" fn hk_pending_apply(manager: usize) -> u64 {
    // SAFETY: the function as it was, with its own argument.
    let orig: extern "system" fn(usize) -> u64 =
        unsafe { std::mem::transmute(ORIG_PENDING_APPLY.load(Ordering::Acquire)) };
    let Some(c) = TABLE.get() else {
        return orig(manager);
    };
    if manager <= 0x10000 {
        return orig(manager);
    }
    if LISTENERS_READY.load(Ordering::Acquire) {
        if HELD_SINCE.get().is_some() && !HELD_APPLIED.swap(true, Ordering::AcqRel) {
            tracing::info!(
                hdr_calibration = pending_hdr(manager, c),
                "HDR calibration: the held settings apply now, the listeners registered"
            );
        }
        return orig(manager);
    }
    let since = *HELD_SINCE.get_or_init(|| {
        tracing::info!(
            hdr_calibration = pending_hdr(manager, c),
            "HDR calibration: a settings change waits for the renderer's init to register its settings listeners"
        );
        Instant::now()
    });
    if since.elapsed() >= HOLD_LIMIT {
        LISTENERS_READY.store(true, Ordering::Release);
        tracing::warn!("HDR calibration: the renderer's init did not come; held settings apply now");
        return orig(manager);
    }
    HELD_NOW.store(true, Ordering::Release);
    0
}

extern "system" fn hk_update(manager: usize) -> u64 {
    #[cfg(feature = "diagnostics")]
    // SAFETY: the manager is at its update's entry (diagnostics build call counter).
    unsafe {
        bootleg_hle::settings::updating(manager)
    };
    // SAFETY: the function as it was, with its own argument.
    let orig: extern "system" fn(usize) -> u64 =
        unsafe { std::mem::transmute(ORIG_UPDATE.load(Ordering::Acquire)) };
    let result = orig(manager);
    if HELD_NOW.swap(false, Ordering::AcqRel) {
        if let Some(c) = TABLE.get() {
            // SAFETY: `manager` is the title's SettingsManager (the pending apply checked it), its
            // pending flag a byte in it.
            unsafe { ((manager + c.pending_flag_at) as *mut u8).write_volatile(1) };
        }
    }
    result
}

extern "system" fn hk_render_init(stage: u32) -> u64 {
    // SAFETY: the function as it was, with its own argument.
    let orig: extern "system" fn(u32) -> u64 =
        unsafe { std::mem::transmute(ORIG_RENDER_INIT.load(Ordering::Acquire)) };
    let result = orig(stage);
    let listeners = TABLE.get().map_or(2, |c| c.listeners_stage);
    if stage == listeners && !LISTENERS_READY.swap(true, Ordering::AcqRel) {
        tracing::info!(
            held = HELD_SINCE.get().is_some(),
            "HDR calibration: the renderer's init has registered its settings listeners; held settings apply at the next update"
        );
    }
    result
}

/// Installs the HDR calibration hold for a run with HDR on. Returns whether the manager's
/// `update` hook was placed by this call (so a diagnostics build does not hook it again).
/// Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) -> bool {
    if !enabled() || !bootleg_gpu::hdr::hdr_enabled() {
        return false;
    }
    let Some(c) = bootleg_game::hooks::hooks(blake3_hex).and_then(|h| h.hdr_calibration) else {
        tracing::warn!("HDR calibration: none for this build, a saved calibration may wait for a change in the menu");
        return false;
    };
    if TABLE.set(c).is_err() {
        return true;
    }
    // The update before the pending apply, so a block is never held with no one to keep its flag
    // up; both before the init, without which holding would only wait out HOLD_LIMIT.
    let hooks: [(&str, bootleg_game::hooks::Function, usize, &AtomicUsize); 3] = [
        ("SettingsManager::update", c.update, hk_update as *const () as usize, &ORIG_UPDATE),
        (
            "SettingsManager pending apply",
            c.pending_apply,
            hk_pending_apply as *const () as usize,
            &ORIG_PENDING_APPLY,
        ),
        ("renderer init", c.render_init, hk_render_init as *const () as usize, &ORIG_RENDER_INIT),
    ];
    let mut update_hooked = false;
    for (name, f, hook, original) in hooks {
        // SAFETY: whole instructions of a function inside the mapped image, which has yet to run.
        let placed =
            unsafe { bootleg_loader::detour(base + f.rva, f.entry, f.rip_relative, hook, original) };
        match placed {
            Ok(()) => {
                if name == "SettingsManager::update" {
                    update_hooked = true;
                }
            }
            Err(error) => {
                // Whatever is hooked by now passes everything through.
                LISTENERS_READY.store(true, Ordering::Release);
                tracing::warn!(
                    name,
                    %error,
                    "HDR calibration: not hooked; a saved calibration may wait for a change in the menu"
                );
                return update_hooked;
            }
        }
    }
    tracing::info!("HDR calibration: a saved profile waits for the renderer's settings listeners");
    update_hooked
}
