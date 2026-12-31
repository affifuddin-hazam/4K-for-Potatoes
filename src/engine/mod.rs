pub(crate) mod effects;
pub(crate) mod exposure;
pub(crate) mod photo_view;
pub(crate) mod wet;

use std::sync::atomic::{AtomicUsize, Ordering::*};

use crate::hooks;

/// Hands the view that won to the rest of the game; called from one place only (+0xc6cb20), with the caller's own copy of it.
const PUBLISH: usize = 0xF5_1CB0;
static ENGINES_PUBLISH: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);

extern "system" fn publish(view: usize, b: usize, c: usize, d: usize) -> usize {
    // SAFETY: the caller's copy of the view, on its stack; then what was at this place before, with what the caller gave.
    unsafe {
        photo_view::handed_over(view, BASE.load(Acquire));
        let before: extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(ENGINES_PUBLISH.load(Acquire));
        before(view, b, c, d)
    }
}

/// # Safety
/// The program of this build is mapped at `base`.
pub(crate) unsafe fn install(base: usize) -> Result<(), String> {
    BASE.store(base, Release);
    // SAFETY: by contract.
    unsafe {
        hooks::before(base + PUBLISH, &hooks::hex("56574881ecf8000000c57829bc24e000"), publish as *const () as usize, &ENGINES_PUBLISH, "the camera")?;
        effects::install(base)?;
        exposure::install(base)?;
    }
    photo_view::installed(base);
    wet::installed(base);
    Ok(())
}
