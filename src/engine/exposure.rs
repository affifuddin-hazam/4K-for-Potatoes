//! Keeps the engine's eye as wide open as it is while a photo in pieces is taken ([`crate::player::photo_4k`]): what it is used to is lost whenever the
//! engine makes its pictures anew, which such a photo does twice, and it does not always find back to it: one at night stayed nearly black.
//!
//! Read in the program of build 1.0.2.1: how dark the picture is made is counted in stops (a picture is multiplied with 2 to the power of minus that).
//! The value on the screen is read back from the card into one of two places in turn (+0x765980c; which is written now: +0x7659808). A frame's numbers
//! have the darkest and the brightest it may become at +0x170 and +0x174; +0x28f8850 finishes them, once a frame, right before they are used. Between
//! two that are next to each other the eye cannot move. (That it can be held there was found by the makers of Photo Studio PLUS; this is our own code.)
//!
//! Nobody has to put anything back: whenever the engine comes along with a range as narrow as only ours is, it gets its own again first.
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Mutex, MutexGuard, PoisonError};

const FINISH: usize = 0x28F_8850;
const ENTRY: [u8; 16] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0xC5, 0xF8, 0x29, 0x74, 0x24, 0x20, 0xC5, 0xFA, 0x10];

/// In the program: how often a frame still has to do without what was before it, which of the two places is written, and the two; what the picture is
/// multiplied with before it is drawn, for each of them.
const WITHOUT_HISTORY: usize = 0x765_9800;
const WRITTEN: usize = 0x765_9808;
const SHOWN: usize = 0x765_980C;
const BEFOREHAND: usize = 0x765_9960;

/// In a frame's numbers: the range; what is added to the measured value; whether the last value itself is used, and not the average, and that.
const RANGE: usize = 0x170;
const ADDED: usize = 0x188;
const ITSELF: usize = 0x244;
const AVERAGE: usize = 0x248;

type Range = [f32; 2];

/// So far from the middle our range goes: no eye sees it, and the engine divides by the width.
const HALF: f32 = 0.001;
/// Nothing the game wants is as narrow as this.
const NARROW: f32 = 0.004;

fn is_ours(range: Range) -> bool {
    (range[1] - range[0]).abs() < NARROW
}

/// Every so many frames it is looked whether the eye stands, and where.
const LOOKED_AT: u64 = 30;
/// It stands if it changed by less meanwhile, so many times on end (right after its pictures were made anew the card may say nothing for a while); and it
/// is right if it is no farther off. (In stops.)
const STANDS: f32 = 0.0025;
const ON_END: u32 = 3;
const RIGHT: f32 = 0.05;
/// No farther than this the range goes from what is wanted.
const FARTHEST: f32 = 6.0;

/// What there is to say about the engine's eye, for the log.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct Sight {
    /// What it shall be, where the range is for that, and what the screen shows, in stops; the last is the older one.
    pub(crate) wanted: Option<f32>,
    pub(crate) held_at: Option<f32>,
    pub(crate) shown: [f32; 2],
    /// The game's own range.
    pub(crate) range: Range,
    pub(crate) without_history: i32,
    /// What it adds to the measured value, and what else there was of its numbers: of the last frame that was held.
    pub(crate) added: f32,
    pub(crate) itself: bool,
    pub(crate) average: f32,
    pub(crate) beforehand: [f32; 2],
    /// So many frames it was held, so often the range was moved, and so often the engine came along with ours still in its numbers.
    pub(crate) frames: u64,
    pub(crate) moved: u32,
    pub(crate) gave_up: bool,
    pub(crate) kept: u64,
}

#[derive(Clone, Copy)]
struct Held {
    wanted: f32,
    at: f32,
    /// What was shown when it was last looked at.
    before: f32,
    stood: u32,
    frames: u64,
    moved: u32,
    /// What was shown when the range moved last, and by how much it did.
    went: Option<[f32; 2]>,
    /// The eye did not follow: the range stays at what is wanted.
    gave_up: bool,
    kept: u64,
}

struct State {
    held: Option<Held>,
    /// Of the last frame.
    added: f32,
    itself: bool,
    average: f32,
}

static STATE: Mutex<State> = Mutex::new(State { held: None, added: 0.0, itself: false, average: 0.0 });
/// Else a frame costs two looks at numbers.
static ON: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static ENGINES: AtomicUsize = AtomicUsize::new(0);
/// The game's own range, the bits of it; nought: none yet.
static ITS: AtomicU64 = AtomicU64::new(0);

fn bits([low, high]: Range) -> u64 {
    u64::from(low.to_bits()) << 32 | u64::from(high.to_bits())
}

fn range(of: u64) -> Range {
    [f32::from_bits((of >> 32) as u32), f32::from_bits(of as u32)]
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the screen shows, the newer one first.
///
/// # Safety
/// The program lies at `base`.
unsafe fn shown(base: usize) -> [f32; 2] {
    // SAFETY: by contract; numbers of the program's.
    unsafe {
        let written = ((base + WRITTEN) as *const u32).read_volatile() as usize & 1;
        let at = |slot: usize| ((base + SHOWN + 4 * slot) as *const f32).read_volatile();
        [at(written ^ 1), at(written)]
    }
}

/// In place of the engine's, for the numbers of a frame.
extern "system" fn finish(frame: usize) {
    let its = (frame + RANGE) as *mut Range;
    // SAFETY: the engine's own numbers, on the thread that works them out.
    let was_ours = unsafe {
        let found = its.read();
        let ours = is_ours(found) && ITS.load(Relaxed) != 0;
        if ours {
            its.write(range(ITS.load(Relaxed)));
        } else {
            ITS.store(bits(found), Relaxed);
        }
        let engine: extern "system" fn(usize) = std::mem::transmute(ENGINES.load(Acquire));
        engine(frame);
        ours
    };
    if !ON.load(Acquire) {
        return;
    }
    let base = BASE.load(Relaxed);
    let mut s = state();
    // SAFETY: as above.
    unsafe {
        s.added = ((frame + ADDED) as *const f32).read();
        s.itself = ((frame + ITSELF) as *const u8).read() != 0;
        s.average = ((frame + AVERAGE) as *const f32).read();
        let Some(held) = &mut s.held else { return };
        held.frames += 1;
        held.kept += u64::from(was_ours);
        held.look(shown(base)[0]);
        its.write([held.at - HALF, held.at + HALF]);
    }
}

impl Held {
    /// What the game adds may come on top of the range, not only within it: where the eye stands, but not where it shall, the range moves.
    fn look(&mut self, shown: f32) {
        if !self.frames.is_multiple_of(LOOKED_AT) {
            return;
        }
        let off = self.wanted - shown;
        self.stood = if (shown - self.before).abs() < STANDS { self.stood + 1 } else { 0 };
        if self.stood >= ON_END && off.abs() > RIGHT && !self.gave_up {
            self.stood = 0;
            // (If what is shown did not go at least half the way, it is not the eye that is wrong but what the card says of it.)
            if self.went.is_some_and(|[from, by]| (shown - from) * by < 0.5 * by * by) {
                (self.at, self.gave_up) = (self.wanted, true);
                tracing::warn!(shown, wanted = self.wanted, "the engine's eye: it does not follow; it is held where it was, whatever is shown");
            } else {
                let to = (self.at + off).clamp(self.wanted - FARTHEST, self.wanted + FARTHEST);
                (self.went, self.at) = (Some([shown, to - self.at]), to);
                self.moved += 1;
            }
        }
        self.before = shown;
    }
}

/// The engine's eye stays as it is as long as this lives; then it is its own again.
pub(crate) struct Steady(());

/// None: the engine's code is not the one it should be, or what it says about its eye makes no sense. (Then all goes on as without.)
pub(crate) fn hold() -> Option<Steady> {
    let base = BASE.load(Acquire);
    if base == 0 || ITS.load(Relaxed) == 0 {
        tracing::info!("the engine's eye: nothing is known of it, it is not held");
        return None;
    }
    // SAFETY: only set where the program lies.
    let shown = unsafe { shown(base) };
    let its = range(ITS.load(Relaxed));
    let wanted = shown[0];
    // (Exactly nought is what stands there before the card ever said something.)
    let makes_sense = wanted != 0.0 && its[0] < its[1] && wanted >= its[0] - FARTHEST && wanted <= its[1] + FARTHEST && its.iter().all(|x| x.abs() < 100.0);
    if !makes_sense || ON.swap(true, AcqRel) {
        tracing::warn!(?shown, range = ?its, "the engine's eye: it is not held");
        return None;
    }
    state().held = Some(Held { wanted, at: wanted, before: wanted, stood: 0, frames: 0, moved: 0, went: None, gave_up: false, kept: 0 });
    tracing::info!(stops = wanted, range = ?its, "the engine's eye: held");
    Some(Steady(()))
}

impl Drop for Steady {
    fn drop(&mut self) {
        tracing::info!(sight = ?sight(), "the engine's eye: its own again");
        ON.store(false, Release);
        state().held = None;
    }
}

/// None: nothing is known of it.
pub(crate) fn sight() -> Option<Sight> {
    let base = BASE.load(Acquire);
    if base == 0 || ITS.load(Relaxed) == 0 {
        return None;
    }
    let s = state();
    // SAFETY: only set where the program lies; its numbers.
    let (shown, without_history, beforehand) =
        unsafe { (shown(base), ((base + WITHOUT_HISTORY) as *const i32).read_volatile(), ((base + BEFOREHAND) as *const [f32; 2]).read_volatile()) };
    Some(Sight {
        wanted: s.held.map(|h| h.wanted),
        held_at: s.held.map(|h| h.at),
        shown,
        range: range(ITS.load(Relaxed)),
        added: s.added,
        without_history,
        itself: s.itself,
        average: s.average,
        beforehand,
        frames: s.held.map_or(0, |h| h.frames),
        moved: s.held.map_or(0, |h| h.moved),
        gave_up: s.held.is_some_and(|h| h.gave_up),
        kept: s.held.map_or(0, |h| h.kept),
    })
}

/// Only photos need it: the game starts without.
///
/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    // SAFETY: by contract.
    unsafe { crate::hooks::before(base + FINISH, &ENTRY, finish as *const () as usize, &ENGINES, "its eye") }?;
    BASE.store(base, Release);
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// (There is one engine.)
    pub(crate) static ONE: Mutex<()> = Mutex::new(());
    /// The range the engine's own function was given last.
    static GIVEN: AtomicU64 = AtomicU64::new(0);

    extern "system" fn engines(frame: usize) {
        // SAFETY: this test's numbers.
        GIVEN.store(bits(unsafe { ((frame + RANGE) as *const Range).read() }), Relaxed);
    }

    const ITS_OWN: Range = [-6.0, 14.0];

    /// A stand-in for the engine, its card and the scene.
    pub(crate) struct Engine {
        numbers: Vec<u64>,
        frame: Vec<u32>,
        /// What the measured value would be; what the player has added to it, and whether that goes on top of the range.
        measured: f32,
        added: f32,
        on_top: bool,
        /// It gives each frame its range anew.
        anew: bool,
        /// So many frames nothing comes back from the card.
        silent: usize,
        stuck: f32,
        pub(crate) eye: f32,
        /// This part of the way to where it shall be it goes with each frame.
        pub(crate) speed: f32,
        n: usize,
    }

    impl Engine {
        pub(crate) fn new(eye: f32, added: f32, on_top: bool, anew: bool) -> Engine {
            // (The pages nobody touches cost nothing.)
            let it = Engine { numbers: vec![0; 0x766_0000 / 8], frame: vec![0; 0x300 / 4], measured: eye - added, added, on_top, anew, silent: 0, stuck: 0.0, eye, speed: 0.01, n: 0 };
            ENGINES.store(engines as *const () as usize, Release);
            ITS.store(0, Relaxed);
            BASE.store(it.numbers.as_ptr() as usize, Release);
            it
        }

        fn put(&mut self, at: usize, value: u32) {
            // SAFETY: within the numbers.
            unsafe { ((self.numbers.as_mut_ptr() as usize + at) as *mut u32).write_volatile(value) };
        }

        pub(crate) fn draws(&mut self, frames: usize) {
            for _ in 0..frames {
                let slot = self.n & 1;
                self.put(WRITTEN, slot as u32);
                let shown = if self.silent > 0 { self.stuck } else { self.eye };
                self.silent = self.silent.saturating_sub(1);
                self.put(SHOWN + 4 * (slot ^ 1), f32::to_bits(shown));
                if self.anew || self.n == 0 {
                    self.frame[RANGE / 4..][..2].copy_from_slice(&ITS_OWN.map(f32::to_bits));
                }
                self.frame[ADDED / 4] = self.added.to_bits();
                finish(self.frame.as_ptr() as usize);
                assert_eq!(range(GIVEN.load(Relaxed)), ITS_OWN, "the engine's function has the game's range at any time");
                let [low, high] = self.range();
                let to = if self.on_top { self.measured.clamp(low, high) + self.added } else { (self.measured + self.added).clamp(low, high) };
                // (As fast as in the game: a tenth of it is left after some 10 s at 24 a second.)
                self.eye += (to - self.eye) * self.speed;
                self.n += 1;
            }
        }

        fn range(&self) -> Range {
            [self.frame[RANGE / 4], self.frame[RANGE / 4 + 1]].map(f32::from_bits)
        }

        /// It makes its pictures anew: the eye begins at nought, and sees nothing from then on.
        pub(crate) fn makes_its_pictures_anew(&mut self) {
            (self.eye, self.silent) = (0.0, 40);
            self.measured = -self.added;
        }
    }

    impl Drop for Engine {
        fn drop(&mut self) {
            BASE.store(0, Release);
        }
    }

    /// Nothing is known of the engine.
    pub(crate) fn forget() {
        BASE.store(0, Release);
    }

    #[test]
    fn the_eye_finds_back_to_what_it_was_used_to() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        for (added, on_top, anew) in [(0.0, false, true), (1.5, false, false), (1.5, true, true), (-2.0, true, false)] {
            for night in [-3.5, 9.0] {
                let mut engine = Engine::new(night, added, on_top, anew);
                engine.draws(100);
                assert!((engine.eye - night).abs() < 0.01);
                // Nobody holds it: it stays where it began.
                engine.makes_its_pictures_anew();
                engine.draws(1000);
                assert!(engine.eye.abs() < 0.01, "{}", engine.eye);
                drop(engine);

                let mut engine = Engine::new(night, added, on_top, anew);
                engine.draws(100);
                let held = hold().unwrap();
                // It stands before anything happens, and is off no more than for a while (where the range works another way).
                engine.draws(1500);
                assert!((engine.eye - night).abs() < 0.1, "{added} {on_top}: {}", engine.eye);
                engine.makes_its_pictures_anew();
                engine.draws(1100);
                let s = sight().unwrap();
                println!("{night} with {added} ({on_top}): {s:?}");
                assert!((engine.eye - night).abs() < 0.1, "{added} {on_top}: {}", engine.eye);
                assert_eq!((s.wanted, s.range, s.frames, s.added), (Some(s.wanted.unwrap()), ITS_OWN, 2600, added));
                // (The engine's own numbers were still ours every time but the first, or never.)
                assert_eq!(s.kept, if anew { 0 } else { 2599 });
                assert!(is_ours(engine.range()));
                // And then the game's range is its own again, whether it gives it anew or not, and the eye follows what it sees.
                drop(held);
                engine.measured = 4.0 - added;
                engine.draws(1);
                assert_eq!(engine.range(), ITS_OWN);
                engine.draws(1500);
                assert!((engine.eye - 4.0).abs() < 0.01 && sight().unwrap().wanted.is_none(), "{}", engine.eye);
            }
        }
    }

    #[test]
    fn a_card_that_says_nothing_any_more_does_not_lead_it_astray() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        for (stuck, wanted) in [(0.0, -3.5), (0.0, 9.0), (-3.0, -3.5)] {
            let mut engine = Engine::new(wanted, 0.0, false, true);
            engine.draws(100);
            let _held = hold().unwrap();
            engine.makes_its_pictures_anew();
            (engine.silent, engine.stuck) = (usize::MAX, stuck);
            let mut farthest = 0;
            for _ in 0..3000 {
                engine.draws(1);
                farthest += u32::from(sight().unwrap().held_at != Some(wanted));
            }
            let s = sight().unwrap();
            println!("{stuck}, {wanted}: {farthest} frames elsewhere, {s:?}");
            // It tries once, and that is all.
            assert!((s.held_at, s.gave_up, s.moved) == (Some(wanted), true, 1) && farthest <= 200);
            assert!((engine.eye - wanted).abs() < 0.01, "{}", engine.eye);
        }
    }

    #[test]
    fn an_eye_that_makes_no_sense_is_left_alone() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        BASE.store(0, Release);
        assert!(hold().is_none() && sight().is_none(), "nothing is known of the engine");
        for (eye, fine) in [(3.0, true), (0.0, false), (f32::NAN, false), (f32::INFINITY, false), (60.0, false)] {
            let mut engine = Engine::new(0.0, 0.0, false, true);
            assert!(hold().is_none(), "no frame yet");
            engine.eye = eye;
            engine.draws(1);
            let held = hold();
            assert_eq!(held.is_some(), fine, "{eye}");
            assert!(!fine || hold().is_none(), "one at a time");
            drop(held);
            assert!(!ON.load(Relaxed));
            engine.draws(2);
            assert_eq!(engine.range(), ITS_OWN);
        }
    }
}
