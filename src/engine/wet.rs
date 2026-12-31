//! What the rain has left on the ground, as the engine keeps it. For the large photos ([`crate::player::photo_4k`]): they take a reset of the engine's
//! renderer, and after the two that were taken in and after the rain (2026-12-31) the street was dry and all of it golden within 3 s, in the game as in
//! the picture. Three on dry ground changed nothing. Which of the numbers here the reset changes is not known; [`tell`] writes them down around it.
//!
//! Read in the program of build 1.0.2.1: +0xd74bf0 works the wetness out once a frame. It rises to its most while it rains, and dries to its least by so
//! much a second; a puddle takes longer, and is never less than that. Both limits are the game's settings, so a dry street need not be at nought.
use std::sync::atomic::{AtomicUsize, Ordering::*};

/// How much falls now.
const RAIN: usize = 0xAB4_6204;
/// The wetness, and that between its least and its most (0 to 1).
const GROUND: usize = 0xAB4_6220;
const GROUND_OF_ITS_MOST: usize = 0xAB4_6224;
const PUDDLES: usize = 0xAB4_622C;
/// Least and most of the wetness, then of the puddles.
const LIMITS: usize = 0xAB4_9F7C;
/// What the trainer has them held at; below nought it does not.
const HELD: usize = 0xAB4_6410;
/// The kind of weather that goes and the one that comes, and how far that is.
const KINDS: usize = 0xAB4_6190;
const BETWEEN: usize = 0xAB4_6198;

/// More than this much of it is seen.
const SEEN: f32 = 0.02;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// `base` is where this build's program is mapped, all of it.
pub(super) fn installed(base: usize) {
    BASE.store(base, Release);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wet {
    rain: f32,
    ground: f32,
    of_its_most: f32,
    puddles: f32,
    limits: [f32; 4],
    held: [f32; 2],
    kinds: [i32; 2],
    between: f32,
    /// Our own repair of the rain is at work ([`super::rain`]).
    repaired: bool,
}

/// None: nothing is known of this build.
pub(crate) fn now() -> Option<Wet> {
    let base = BASE.load(Acquire);
    // SAFETY: numbers of the mapped program's, which stay there; the game may be writing one of them, and then it is the old one or the new one.
    (base != 0).then(|| unsafe { read(base, false) })
}

/// # Safety
/// The program of this build is mapped at `base`, or something as long as that.
unsafe fn read(base: usize, repaired: bool) -> Wet {
    // SAFETY: by contract.
    let bits = |at: usize| unsafe { ((base + at) as *const u32).read_volatile() };
    let number = |at: usize| f32::from_bits(bits(at));
    Wet {
        rain: number(RAIN),
        ground: number(GROUND),
        of_its_most: number(GROUND_OF_ITS_MOST),
        puddles: number(PUDDLES),
        limits: std::array::from_fn(|i| number(LIMITS + 4 * i)),
        held: std::array::from_fn(|i| number(HELD + 4 * i)),
        kinds: std::array::from_fn(|i| bits(KINDS + 4 * i) as i32),
        between: number(BETWEEN),
        repaired,
    }
}

impl Wet {
    /// What of the rain is still to be seen, for the player to read; none: all is dry.
    pub(crate) fn why(&self) -> Option<&'static str> {
        let [ground, _, puddles, _] = self.limits;
        // (What is no number is no puddle.)
        if self.rain > SEEN || self.repaired {
            Some("it is raining, and a 4K photo would change the game's colours")
        } else if self.of_its_most > SEEN || self.puddles > ground.max(puddles) + SEEN {
            Some("the ground is still wet, and a 4K photo would change the game's colours")
        } else {
            None
        }
    }
}

/// For the log.
pub(crate) fn tell(when: &str) {
    if let Some(wet) = now() {
        tracing::info!(?wet, "photo in pieces: the rain and the ground {when}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRY: Wet = Wet { rain: 0.0, ground: 0.0, of_its_most: 0.0, puddles: 0.0, limits: [0.0, 1.0, 0.0, 1.0], held: [-1.0; 2], kinds: [88, 88], between: 0.0, repaired: false };

    #[test]
    fn what_is_wet_is_told_from_what_is_dry() {
        for (what, wet, rains) in [
            ("it rains", Wet { rain: 0.8, of_its_most: 1.0, ..DRY }, true),
            ("it begins to", Wet { repaired: true, ..DRY }, true),
            // (As at the second of the two: 17 s after the last drop.)
            ("it has rained", Wet { ground: 0.9, of_its_most: 0.9, puddles: 0.95, ..DRY }, false),
            ("only puddles are left", Wet { puddles: 0.3, ..DRY }, false),
            ("the trainer makes it wet", Wet { ground: 1.0, of_its_most: 1.0, held: [1.0, -1.0], ..DRY }, false),
        ] {
            assert_eq!(wet.why().expect(what).contains("raining"), rains, "{what}");
        }
        // Dry is dry also where the least there is of it is not nought, and where nothing is a number.
        let least = Wet { ground: 0.2, puddles: 0.2, limits: [0.2, 0.8, 0.1, 0.9], ..DRY };
        let puddles = Wet { ground: 0.1, puddles: 0.3, limits: [0.1, 0.8, 0.3, 0.9], ..DRY };
        let none = Wet { rain: f32::NAN, of_its_most: f32::NAN, puddles: f32::NAN, ..DRY };
        for dry in [DRY, least, puddles, none, Wet { rain: 2.3e-6, of_its_most: 0.01, puddles: 0.01, ..DRY }] {
            assert_eq!(dry.why(), None, "{dry:?}");
        }
    }

    #[test]
    fn each_number_is_read_from_its_place() {
        // (As long as the last of them needs; the pages nobody touches cost nothing.)
        let mut numbers = vec![0u32; (LIMITS + 16) / 4];
        for (n, at) in [RAIN, GROUND, GROUND_OF_ITS_MOST, PUDDLES, LIMITS, LIMITS + 4, LIMITS + 8, LIMITS + 12, HELD, HELD + 4, BETWEEN].into_iter().enumerate() {
            numbers[at / 4] = (n as f32 + 1.0).to_bits();
        }
        (numbers[KINDS / 4], numbers[KINDS / 4 + 1]) = (106, u32::MAX);
        // SAFETY: this test's memory, as long as what is read of it.
        let wet = unsafe { read(numbers.as_ptr() as usize, true) };
        assert_eq!(wet, Wet { rain: 1.0, ground: 2.0, of_its_most: 3.0, puddles: 4.0, limits: [5.0, 6.0, 7.0, 8.0], held: [9.0, 10.0], kinds: [106, -1], between: 11.0, repaired: true });
    }
}
