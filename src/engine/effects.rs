//! What the game lays over the whole picture is left out while the pieces of a photo are drawn: darker corners, darker edges, a texture, the flares in
//! the lens and the shimmer over hot ground. Each piece would have its own. Outside of a photo the game's functions answer as ever. The places are from
//! Tequila; the set of numbers without flares was found by ZiZc3 (VI-Patch), by way of Darner (all GPL-3.0-or-later).
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};

use crate::hooks;

static BARE: AtomicBool = AtomicBool::new(false);

pub(crate) struct Bare(());

impl Bare {
    pub(crate) fn new() -> Bare {
        BARE.store(true, Relaxed);
        Bare(())
    }
}

impl Drop for Bare {
    fn drop(&mut self) {
        BARE.store(false, Relaxed);
    }
}

pub(crate) fn is_bare() -> bool {
    BARE.load(Relaxed)
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static ENGINES_EDGES: AtomicUsize = AtomicUsize::new(0);
static ENGINES_CORNERS: AtomicUsize = AtomicUsize::new(0);
static ENGINES_HAZE: AtomicUsize = AtomicUsize::new(0);
static ENGINES_OVERLAY: AtomicUsize = AtomicUsize::new(0);
static ENGINES_BEFORE: AtomicUsize = AtomicUsize::new(0);

/// What the picture is multiplied with: a colour each for the top, the middle and the bottom, and for the left, the middle and the right; some goes on
/// top of each.
type Edges = [f32; 40];
const COLOURS: [usize; 6] = [0, 4, 8, 17, 21, 25];
const MORE: [usize; 6] = [14, 15, 16, 31, 32, 33];

extern "system" fn edges(settings: usize, out: *mut Edges) {
    // SAFETY: the game's function, with its own arguments; it gives room for all of it.
    let out = unsafe {
        let engine: extern "system" fn(usize, *mut Edges) = std::mem::transmute(ENGINES_EDGES.load(Acquire));
        engine(settings, out);
        &mut *out
    };
    if is_bare() {
        COLOURS.iter().flat_map(|&c| c..c + 3).for_each(|c| out[c] = 1.0);
        MORE.iter().for_each(|&m| out[m] = 0.0);
    }
}

/// A colour and how much there is of it, and which part of its texture.
extern "system" fn overlay(this: usize, out: *mut [f32; 8], settings: usize) {
    // SAFETY: as above.
    unsafe {
        let engine: extern "system" fn(usize, *mut [f32; 8], usize) = std::mem::transmute(ENGINES_OVERLAY.load(Acquire));
        engine(this, out, settings);
        if is_bare() {
            (*out)[3] = 0.0;
        }
    }
}

/// The game has two of them; this is what it knows of the one that is always there.
const ALWAYS: usize = 0x765_9A80;

extern "system" fn corners(which: usize, out: *mut [f32; 16], settings: usize) {
    // SAFETY: as above.
    unsafe {
        let engine: extern "system" fn(usize, *mut [f32; 16], usize) = std::mem::transmute(ENGINES_CORNERS.load(Acquire));
        engine(which, out, settings);
        if is_bare() && which == BASE.load(Relaxed) + ALWAYS {
            (*out)[7] = 0.0;
        }
    }
}

/// Whether a frame has shimmering air.
extern "system" fn haze(settings: usize) -> u8 {
    if is_bare() {
        return 0;
    }
    // SAFETY: as above.
    unsafe {
        let engine: extern "system" fn(usize) -> u8 = std::mem::transmute(ENGINES_HAZE.load(Acquire));
        engine(settings)
    }
}

/// The game changes a frame's picture by named sets of numbers. One of them has no flares in the lens.
const SETS: usize = 0xAB4_68C0;
const FIND: usize = 0x49_4D20;
const APPLY: usize = 0x52A_9890;
const WITHOUT: u32 = 0x17E9_AD94;

/// Every frame, as the game goes through what changes the picture.
extern "system" fn before_sets(of: usize) {
    let base = BASE.load(Relaxed);
    // SAFETY: the game's functions, on the thread and at the point where it calls such ones itself.
    unsafe {
        let engine: extern "system" fn(usize) = std::mem::transmute(ENGINES_BEFORE.load(Acquire));
        engine(of);
        if is_bare() {
            let find: extern "system" fn(usize, u32) -> usize = std::mem::transmute(base + FIND);
            let apply: extern "system" fn(usize, f32, i32) = std::mem::transmute(base + APPLY);
            let set = find(base + SETS, WITHOUT);
            if set != 0 {
                apply(set, 1.0, -1);
            }
        }
    }
}

/// # Safety
/// The program of this build is mapped at `base`.
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    BASE.store(base, Relaxed);
    // SAFETY: by contract; each of ours has the signature of what it stands before.
    unsafe {
        for (rva, entry) in [(FIND, "5685d20f8481000000"), (APPLY, "56574883ec38")] {
            let entry = hooks::hex(entry);
            if std::slice::from_raw_parts((base + rva) as *const u8, entry.len()) != entry {
                return Err(format!("what changes the picture at +{rva:#x} is other code"));
            }
        }
        hooks::before(base + 0x25F_2A60, &hooks::hex("4881ecd8000000c57829bc24c0000000"), edges as *const () as usize, &ENGINES_EDGES, "the darker edges")?;
        hooks::before(base + 0x67_E110, &hooks::hex("5657534881eca0000000c5f829bc2490"), corners as *const () as usize, &ENGINES_CORNERS, "the darker corners")?;
        hooks::before(base + 0xAA_1290, &hooks::hex("564883ec204889ce4883c144e84f0000"), haze as *const () as usize, &ENGINES_HAZE, "the shimmering air")?;
        hooks::before(base + 0x1FB_4190, &hooks::hex("56574883ec3848c702000000004889ce"), overlay as *const () as usize, &ENGINES_OVERLAY, "what is laid over the picture")?;
        hooks::before(base + 0x49_4EB0, &hooks::hex("564883ec30c5f82974242080b98d0100"), before_sets as *const () as usize, &ENGINES_BEFORE, "the lens' flares")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_piece_is_without_them() {
        extern "system" fn engine(_: usize, out: *mut Edges) {
            // SAFETY: this test's.
            unsafe { *out = std::array::from_fn(|i| 10.0 + i as f32) };
        }
        extern "system" fn shimmers(_: usize) -> u8 {
            1
        }
        ENGINES_EDGES.store(engine as *const () as usize, Release);
        ENGINES_HAZE.store(shimmers as *const () as usize, Release);
        let ask = || {
            let mut out = [0.0; 40];
            edges(0, &mut out);
            (out, haze(0))
        };
        let _one = crate::engine::photo_view::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let whole = ask();
        let bare = Bare::new();
        let plain = ask();
        drop(bare);
        assert_eq!((plain.0[0], plain.0[27], plain.0[14], plain.0[3], plain.1), (1.0, 1.0, 0.0, 13.0, 0));
        assert_eq!((ask(), whole.1), (whole, 1));
    }
}
