//! Has the game draw every pixel of the window itself for a photo, and as the player has it again.
//!
//! The game asks which upscaler it has (6: its own) and how large to draw whenever it makes its pictures anew (its reset). Launchers put DLSS or FSR in
//! by answering those questions in the game's place. For a photo the last word is ours: its own upscaler, and all of the window. What is wished counts
//! from the reset on; that is asked for with a byte of the game's, on the thread that begins its frames, as the game's settings do. The places and what
//! they mean are from Tequila and Darner (GPL-3.0-or-later).
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::time::{Duration, Instant};

use crate::hooks;

const PICK: usize = 0x7E_93F0;
const SIZE: usize = 0x7E_9440;
const RESET: usize = 0x261_92A0;
const FRAME: usize = 0x248_44D0;
/// The byte that asks for a reset.
const REQUEST: usize = 0x75D_E420;
/// Its own upscaler.
const OWN: u32 = 6;
/// How long a wish stands before the reset: the card holds the old pictures until it is through with them.
const SETTLES: Duration = Duration::from_millis(1200);

static BASE: AtomicUsize = AtomicUsize::new(0);
static ENGINES_PICK: AtomicUsize = AtomicUsize::new(0);
static ENGINES_SIZE: AtomicUsize = AtomicUsize::new(0);
static ENGINES_RESET: AtomicUsize = AtomicUsize::new(0);
static ENGINES_FRAME: AtomicUsize = AtomicUsize::new(0);

/// A photo wants every pixel drawn; and whether that is so since the last reset.
static WISHED: AtomicBool = AtomicBool::new(false);
static TAKEN: AtomicBool = AtomicBool::new(false);
/// Since the last reset: the game was told that it has its own upscaler; how large it draws, the width above.
static TOLD: AtomicBool = AtomicBool::new(false);
static DRAWN: AtomicU64 = AtomicU64::new(0);
static RESETS: AtomicU32 = AtomicU32::new(0);
static SINCE: Mutex<Option<Instant>> = Mutex::new(None);

/// What the engine draws now, for a photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stands {
    /// It is what is wished: no reset is to come.
    pub(crate) as_wished: bool,
    /// Its own upscaler makes the picture, and none that adds what was not drawn.
    pub(crate) own: bool,
    /// How large it draws, by the answer it got; none: not known.
    pub(crate) drawn: Option<[u32; 2]>,
    /// So often it made all its pictures anew.
    pub(crate) resets: u32,
}

pub(crate) fn photo(on: bool) -> Result<(), String> {
    if on && BASE.load(Acquire) == 0 {
        return Err("the game's drawing size cannot be changed here".into());
    }
    WISHED.store(on, Release);
    Ok(())
}

pub(crate) fn stands() -> Stands {
    let (taken, drawn) = (TAKEN.load(Acquire), DRAWN.load(Acquire));
    let own = taken && TOLD.load(Acquire);
    let drawn = (own && drawn != 0).then_some([(drawn >> 32) as u32, drawn as u32]);
    Stands { as_wished: taken == WISHED.load(Acquire), own, drawn, resets: RESETS.load(Acquire) }
}

extern "system" fn pick() -> u32 {
    // SAFETY: what was at this place before.
    let before: extern "system" fn() -> u32 = unsafe { std::mem::transmute(ENGINES_PICK.load(Acquire)) };
    let picked = before();
    if !TAKEN.load(Acquire) {
        return picked;
    }
    TOLD.store(true, Release);
    OWN
}

/// `(upscaler, *width, *height, output's width, output's height)`. The part it draws is at the upscaler's 0x90, the most it makes room for at 0x94.
extern "system" fn size(upscaler: usize, width: *mut i32, height: *mut i32, of_width: i32, of_height: i32) -> i32 {
    // SAFETY: what was at this place before, called as it was; then the two numbers of the upscaler's that the game's own functions write so, and the two
    // answers.
    unsafe {
        let [part, most] = [0x90, 0x94].map(|at| (upscaler + at) as *mut f32);
        let photo = TAKEN.load(Acquire);
        /// Whose they were, and what.
        static ITS: Mutex<Vec<(usize, [f32; 2])>> = Mutex::new(Vec::new());
        let mut its = ITS.lock().unwrap_or_else(|e| e.into_inner());
        match its.iter().position(|&(whose, _)| whose == upscaler) {
            None if photo => its.push((upscaler, [part.read(), most.read()])),
            Some(i) if !photo => {
                let (_, [p, m]) = its.swap_remove(i);
                (part.write(p), most.write(m));
            }
            _ => {}
        }
        let before: extern "system" fn(usize, *mut i32, *mut i32, i32, i32) -> i32 = std::mem::transmute(ENGINES_SIZE.load(Acquire));
        let said = before(upscaler, width, height, of_width, of_height);
        if !photo {
            return said;
        }
        (part.write(1.0), most.write(1.0));
        (width.write(of_width), height.write(of_height));
        DRAWN.store((of_width.max(0) as u64) << 32 | of_height.max(0) as u64, Release);
        of_height
    }
}

/// The reset is about to set its sizes: what is wished counts from here on.
extern "system" fn resetting() {
    let wish = WISHED.load(Acquire);
    DRAWN.store(0, Release);
    TOLD.store(false, Release);
    TAKEN.store(wish, Release);
    RESETS.fetch_add(1, AcqRel);
    // SAFETY: what was at this place before; it takes nothing and answers nothing.
    let before: extern "system" fn() = unsafe { std::mem::transmute(ENGINES_RESET.load(Acquire)) };
    before();
    tracing::info!(photo = wish, "the game makes its pictures anew");
}

/// The thread that draws begins a frame.
extern "system" fn frame(token: u64) -> u64 {
    if WISHED.load(Acquire) == TAKEN.load(Acquire) {
        *SINCE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    } else if SINCE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Instant::now).elapsed() >= SETTLES {
        // SAFETY: a byte of the game's, which its own code sets to 1 for this.
        unsafe { ((BASE.load(Acquire) + REQUEST) as *mut u8).write_volatile(1) };
    }
    // SAFETY: what was at this place before, with what its caller gave.
    let before: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(ENGINES_FRAME.load(Acquire)) };
    before(token)
}

/// # Safety
/// The program of this build is mapped at `base`.
pub(crate) unsafe fn install(base: usize) -> Result<(), String> {
    // SAFETY: by contract; each of ours has the signature of what it stands before.
    unsafe {
        hooks::before(base + PICK, &hex("4883ec28803d6df03a07007509833d68"), pick as *const () as usize, &ENGINES_PICK, "the choice of the upscaler")?;
        hooks::before(base + SIZE, &hex("c5fa108190000000c5fa100d88da7d05"), size as *const () as usize, &ENGINES_SIZE, "the size that is drawn")?;
        hooks::before(base + RESET, &hex("564881ec10020000488d7424284889f1"), resetting as *const () as usize, &ENGINES_RESET, "the reset")?;
        hooks::before(base + FRAME, &hex("4883ec58488b052d9e8604c60546c915"), frame as *const () as usize, &ENGINES_FRAME, "the beginning of a frame")?;
    }
    BASE.store(base, Release);
    Ok(())
}

fn hex(of: &str) -> Vec<u8> {
    hooks::hex(of)
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "system" fn picks() -> u32 {
        7
    }
    /// As a launcher's: it puts its own part back whenever it is asked.
    extern "system" fn sizes(upscaler: usize, w: *mut i32, h: *mut i32, of_w: i32, of_h: i32) -> i32 {
        // SAFETY: this test's.
        unsafe {
            ((upscaler + 0x90) as *mut f32).write(0.5);
            (w.write(of_w / 2), h.write(of_h / 2));
        }
        of_h / 2
    }
    extern "system" fn nothing() {}

    #[test]
    fn a_photo_has_the_last_word_from_the_reset_on_and_leaves_nothing_behind() {
        ENGINES_PICK.store(picks as *const () as usize, Release);
        ENGINES_SIZE.store(sizes as *const () as usize, Release);
        ENGINES_RESET.store(nothing as *const () as usize, Release);
        BASE.store(1, Release);
        let mut of = [0f32; 64];
        (of[0x90 / 4], of[0x94 / 4]) = (0.5, 0.75);
        let at = of.as_mut_ptr() as usize;
        let ask = || {
            let (mut w, mut h) = (0, 0);
            let picked = pick();
            size(at, &mut w, &mut h, 1920, 1080);
            // SAFETY: the room above.
            (picked, [w, h], unsafe { [((at + 0x90) as *const f32).read(), ((at + 0x94) as *const f32).read()] })
        };
        let as_before = (7, [960, 540], [0.5, 0.75]);
        assert_eq!(ask(), as_before);
        photo(true).unwrap();
        // Not before the reset.
        assert_eq!((ask(), stands().as_wished), (as_before, false));
        resetting();
        assert_eq!(stands(), Stands { as_wished: true, own: false, drawn: None, resets: 1 });
        assert_eq!(ask(), (OWN, [1920, 1080], [1.0, 1.0]));
        assert_eq!(stands(), Stands { as_wished: true, own: true, drawn: Some([1920, 1080]), resets: 1 });
        photo(false).unwrap();
        assert!(!stands().as_wished);
        resetting();
        assert_eq!(ask(), as_before);
        assert_eq!(stands(), Stands { as_wished: true, own: false, drawn: None, resets: 2 });
        BASE.store(0, Release);
    }
}
