//! Turns and narrows the engine's view for a photo in pieces ([`crate::player::photo_4k`]), at the one place where the camera that won is handed to the
//! rest of the engine ([`super::view_angle`] has the call). The game's own cameras know nothing of it: each frame they hand over the view as it is, which
//! is compared with the one it began with, and only what the frame is drawn from is another.
//!
//! As long as Photo Mode's camera is the one that is drawn from, the whole view is held as well, and where it is: a photo in pieces takes a minute or more,
//! and ShutterSix's free camera, which writes into Photo Mode's, follows every touch of the mouse. It is over when Photo Mode is left, or when the camera
//! went so far that the engine may put away what the photo shows.
//!
//! Read in the program of build 1.0.2.1: Photo Mode's camera is a director like the others (its methods at +0x63d97e0, its view at +0x180), the winner's
//! view is copied to the caller's stack (+0x53af5e0) and handed over at +0xc6cb20. A view: what is to the right, ahead and above (four floats each, the
//! last not a direction's), the place, and at +0x50 the angle from bottom to top in degrees. +0x874e80 makes the drawn view of it: the right and above
//! as they are, against ahead, `1 / tan(angle / 2)` up, and that by the picture's shape (+0x8013340) to the side.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

const RIGHT: usize = 0x00;
const AHEAD: usize = 0x10;
const ABOVE: usize = 0x20;
const PLACE: usize = 0x30;
const ANGLE: usize = 0x50;
/// Nothing nearer than this is drawn. (ShutterSix's camera has its own.)
const NEAR: usize = 0x54;
/// Bits for a cut: it is one (4), or it is one if the view is far from the last one handed over (8; +0xf60547 compares it with that, at +0xa02cf40).
const FLAGS: usize = 0xA4;
const CUT: u16 = 0xC;
/// Width by height of what the engine draws, as it works the view out.
const SHAPE: usize = 0x801_3340;

/// The director that won, how many there are, and the methods of Photo Mode's.
const DIRECTOR: usize = 0x98C_14E8;
const DIRECTORS: usize = 0x98C_14F4;
const OF_PHOTO_MODE: usize = 0x63D_97E0;
/// Who looks after Photo Mode, and the first number there while it is open (+0x4eec1e0).
const PHOTO_MODE: usize = 0xA02_D000;
const IS_OPEN: u32 = 2;

type Vector = [f32; 3];

/// A view as the engine has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    pub(crate) right: Vector,
    pub(crate) ahead: Vector,
    pub(crate) above: Vector,
    /// From bottom to top, in degrees.
    pub(crate) angle: f32,
}

/// The view a photo is of.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Whole {
    pub(crate) view: View,
    /// Where the camera is (with the number of the part of the world it is in).
    place: [u32; 4],
    near: u32,
    /// Width by height.
    pub(crate) shape: f32,
    /// Photo Mode's camera won.
    pub(crate) photo_mode: bool,
    /// What there is to say about who made it: where the winner's methods are in the program, and how many there were.
    pub(crate) made_by: (usize, u32),
}

#[derive(Default)]
struct State {
    whole: Option<Whole>,
    piece: Option<View>,
    /// So many views were handed over since it began; and so many with the piece in the place of the whole.
    handed: u64,
    turned: u64,
    /// Of those so many said they were a cut, or might be.
    cuts: u64,
    /// Why it is over: the game has its own view again.
    moved: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State { whole: None, piece: None, handed: 0, turned: 0, cuts: 0, moved: None });
static HANDED: Condvar = Condvar::new();
/// Somebody takes a photo in pieces: else a frame costs one look at this.
static ON: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn installed(base: usize) {
    BASE.store(base, Release);
}

/// Photo Mode is open, whoever has its camera. (False where nothing is known of the engine.)
pub(crate) fn photo_mode() -> bool {
    let base = BASE.load(Acquire);
    // SAFETY: a number of the program's; who it leads to is there from the start to the end of the game.
    base != 0 && unsafe {
        let who = ((base + PHOTO_MODE) as *const usize).read_volatile();
        who != 0 && (who as *const u32).read_volatile() == IS_OPEN
    }
}

/// The view is held for a photo as long as this lives; then it is the game's own again.
pub(crate) struct Held(());

/// Begins with the next view that is handed over. None: another photo is under way, or the engine's code is not the one it should be.
pub(crate) fn hold() -> Option<Held> {
    if BASE.load(Acquire) == 0 || ON.load(Acquire) {
        return None;
    }
    *state() = State::default();
    (!ON.swap(true, AcqRel)).then_some(Held(()))
}

impl Drop for Held {
    fn drop(&mut self) {
        ON.store(false, Release);
        *state() = State::default();
    }
}

impl Held {
    fn wait<T>(&self, time: Duration, mut there: impl FnMut(&State) -> Option<T>) -> Option<T> {
        let mut found = None;
        let look = |s: &mut State| {
            found = there(s);
            found.is_none()
        };
        drop(HANDED.wait_timeout_while(state(), time, look).unwrap_or_else(PoisonError::into_inner));
        found
    }

    /// The view as it is, once one was handed over.
    pub(crate) fn whole(&self, time: Duration) -> Option<Whole> {
        self.wait(time, |s| s.whole)
    }

    /// From the next frame on the engine draws this instead.
    pub(crate) fn turn(&self, to: View) {
        let mut s = state();
        (s.piece, s.turned, s.cuts) = (Some(to), 0, 0);
    }

    /// Waits until so many frames were begun with it; not if it is over.
    pub(crate) fn turned(&self, frames: u64, time: Duration) -> bool {
        self.wait(time, |s| (s.turned >= frames || s.moved.is_some()).then_some(s.moved.is_none())).unwrap_or(false)
    }

    /// How many frames with this piece were said to be a cut.
    pub(crate) fn cuts(&self) -> u64 {
        state().cuts
    }

    /// Why the pieces would not fit any more, if that is so.
    pub(crate) fn moved(&self) -> Option<String> {
        state().moved.clone()
    }

    /// How many views were handed over since it began.
    #[cfg(test)]
    pub(crate) fn handed(&self) -> u64 {
        state().handed
    }
}

/// So far the camera may go, in metres, while its view is held. (The engine loads and puts away by where it is.)
const FAR: f64 = 30.0;
/// The world's parts are so many metres wide each way; a place is one in its part, whose numbers are the halves of the last word.
const PART: f64 = 32.0;

fn metres(place: [u32; 4]) -> [f64; 3] {
    let [x, y, z] = std::array::from_fn(|i| f64::from(f32::from_bits(place[i])));
    let part = |half: u32| f64::from(half as u16 as i16) * PART;
    [x + part(place[3]), y + part(place[3] >> 16), z]
}

/// Why the view that is held is not the game's any more.
fn over(whole: &Whole, now: &Whole) -> Option<String> {
    if !now.photo_mode {
        return Some("Photo Mode was left".into());
    }
    let (a, b) = (metres(whole.place), metres(now.place));
    let went = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
    // (What is no number is not near.)
    (!(went <= FAR)).then(|| format!("the camera moved too far away ({went:.0} m)"))
}

/// # Safety
/// `view` is the engine's own copy of the view it hands over, on the stack of who does; `base` is where its program lies.
unsafe fn read(view: usize, base: usize) -> Whole {
    // SAFETY: by contract; the rest are numbers of the program's.
    unsafe {
        let vector = |at: usize| ((view + at) as *const Vector).read();
        let director = ((base + DIRECTOR) as *const usize).read();
        let methods = if director == 0 { 0 } else { (director as *const usize).read().wrapping_sub(base) };
        Whole {
            view: View { right: vector(RIGHT), ahead: vector(AHEAD), above: vector(ABOVE), angle: ((view + ANGLE) as *const f32).read() },
            place: ((view + PLACE) as *const [u32; 4]).read(),
            near: ((view + NEAR) as *const u32).read(),
            shape: ((base + SHAPE) as *const f32).read(),
            photo_mode: methods == OF_PHOTO_MODE,
            made_by: (methods, ((base + DIRECTORS) as *const u32).read()),
        }
    }
}

/// The directions, the angle, where it is and from where on: what else stands there stays, also behind each direction.
///
/// # Safety
/// As for [`read`].
unsafe fn write(view: usize, drawn: &View, of: &Whole) {
    // SAFETY: by contract.
    unsafe {
        for (at, vector) in [(RIGHT, drawn.right), (AHEAD, drawn.ahead), (ABOVE, drawn.above)] {
            ((view + at) as *mut Vector).write(vector);
        }
        ((view + ANGLE) as *mut f32).write(drawn.angle);
        ((view + PLACE) as *mut [u32; 4]).write(of.place);
        ((view + NEAR) as *mut u32).write(of.near);
    }
}

/// The engine is about to hand over the view at `view`. Whether it is one of ours now.
///
/// # Safety
/// As for [`read`], on the thread that does it.
pub(super) unsafe fn handed_over(view: usize, base: usize) -> bool {
    if !ON.load(Acquire) {
        return false;
    }
    // SAFETY: by contract.
    let now = unsafe { read(view, base) };
    let mut s = state();
    s.handed += 1;
    let whole = *s.whole.get_or_insert(now);
    if whole.photo_mode && s.moved.is_none() {
        s.moved = over(&whole, &now);
    }
    // (Another camera than Photo Mode's is not held: there is no photo of it.)
    let held = whole.photo_mode && s.moved.is_none();
    if held {
        let piece = s.piece;
        // SAFETY: by contract.
        unsafe {
            write(view, &piece.unwrap_or(whole.view), &whole);
            // The game compares its own view with the last one handed over, and a piece's is always far away. After the first frame of a piece none is a cut,
            // or nothing the engine gathers over several frames would ever be done; nor is one of the whole when only the game's own went elsewhere.
            let flags = (view + FLAGS) as *mut u16;
            let said = flags.read();
            if piece.is_some() {
                s.cuts += u64::from(said & CUT != 0);
            }
            let stays = if piece.is_some() { s.turned > 0 } else { (now.view, now.place) != (whole.view, whole.place) };
            if stays {
                flags.write(said & !CUT);
            }
        }
        s.turned += u64::from(piece.is_some());
    }
    drop(s);
    HANDED.notify_all();
    held
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// (There is one engine.)
    pub(crate) static ONE: Mutex<()> = Mutex::new(());

    /// A stand-in for the program's numbers and for its stack.
    pub(crate) struct Engine {
        numbers: Vec<u64>,
        director: Box<usize>,
        photo_mode: Box<u32>,
        pub(crate) view: Box<[[f32; 4]; 12]>,
    }

    impl Engine {
        pub(crate) fn new(view: View, shape: f32) -> Engine {
            // (As long as the last number it reads needs; the pages nobody touches cost nothing.)
            let mut it = Engine { numbers: vec![0; (PHOTO_MODE + 8) / 8], director: Box::new(0), photo_mode: Box::new(IS_OPEN), view: Box::new([[7.0; 4]; 12]) };
            *it.director = it.base() + OF_PHOTO_MODE;
            let director = &raw const *it.director as u64;
            it.numbers[DIRECTOR / 8] = director;
            it.numbers[PHOTO_MODE / 8] = &raw const *it.photo_mode as u64;
            it.numbers[DIRECTORS / 8] = 1 << (8 * (DIRECTORS % 8));
            it.numbers[SHAPE / 8] = u64::from(shape.to_bits());
            it.has(view);
            it
        }

        pub(crate) fn base(&self) -> usize {
            self.numbers.as_ptr() as usize
        }

        /// Nobody is in Photo Mode.
        pub(crate) fn is_played(&mut self) {
            *self.director = self.base() + 0x65B_6020;
            *self.photo_mode = 0;
        }

        pub(crate) fn installed(&self) {
            installed(self.base());
        }

        pub(crate) fn is_gone(&self) {
            installed(0);
        }

        /// Its camera's own view.
        pub(crate) fn has(&mut self, view: View) {
            for (row, vector) in [view.right, view.ahead, view.above].into_iter().enumerate() {
                self.view[row][..3].copy_from_slice(&vector);
            }
            self.view[5][0] = view.angle;
        }

        /// Hands it over; what the engine draws then.
        pub(crate) fn hands_over(&self) -> View {
            self.hands_over_all().0
        }

        /// And from where.
        fn hands_over_all(&self) -> (View, [f32; 4]) {
            let copy = *self.view;
            let at = copy.as_ptr() as usize;
            // SAFETY: this test's memory, as large as what is read of it.
            unsafe {
                handed_over(at, self.base());
                let drawn = read(at, self.base()).view;
                // Nothing else changed. (Of a cut another test tells.)
                let now = (at as *const [[f32; 4]; 12]).read();
                assert_eq!((now[4], &now[5][2..], &now[6..10], &now[11..]), (self.view[4], &self.view[5][2..], &self.view[6..10], &self.view[11..]));
                assert_eq!([now[0][3], now[1][3], now[2][3]], [7.0; 3]);
                (drawn, now[3])
            }
        }
    }

    pub(crate) const PLAIN: View = View { right: [1.0, 0.0, 0.0], ahead: [0.0, 1.0, 0.0], above: [0.0, 0.0, 1.0], angle: 45.0 };
    const OTHER: View = View { right: [0.0, 1.0, 0.0], ahead: [-1.0, 0.0, 0.0], above: [0.0, 0.0, 1.0], angle: 15.0 };

    #[test]
    fn the_view_is_another_only_while_it_is_held_and_turned() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let mut engine = Engine::new(PLAIN, 1.5);
        BASE.store(0, Release);
        assert!(hold().is_none(), "nothing is known of the engine");
        installed(engine.base());
        assert_eq!(engine.hands_over(), PLAIN);
        let held = hold().unwrap();
        assert!(hold().is_none(), "one at a time");
        assert!(held.whole(Duration::from_millis(1)).is_none() && held.handed() == 0);
        assert_eq!(engine.hands_over(), PLAIN);
        let whole = held.whole(Duration::ZERO).unwrap();
        assert_eq!((whole.view, whole.shape, whole.photo_mode, whole.made_by), (PLAIN, 1.5, true, (OF_PHOTO_MODE, 1)));
        held.turn(OTHER);
        assert!(!held.turned(1, Duration::from_millis(1)));
        assert_eq!([engine.hands_over(), engine.hands_over()], [OTHER; 2]);
        assert!(held.turned(2, Duration::ZERO) && !held.turned(3, Duration::ZERO));
        // The next piece is counted anew.
        held.turn(PLAIN);
        assert!(!held.turned(1, Duration::ZERO));
        // Who leaves Photo Mode has the game's own view at once, also if they come back.
        held.turn(OTHER);
        assert_eq!(engine.hands_over(), OTHER);
        assert!(held.moved().is_none());
        let (photo_mode, gone) = (*engine.director, View { ahead: [0.01, 1.0, 0.0], ..PLAIN });
        engine.is_played();
        engine.has(gone);
        assert_eq!(engine.hands_over(), gone);
        *engine.director = photo_mode;
        assert_eq!(engine.hands_over(), gone, "it is over");
        assert!(held.moved().unwrap().contains("left"));
        engine.has(PLAIN);
        drop(held);
        assert_eq!(engine.hands_over(), PLAIN);
        let again = hold().unwrap();
        assert!(again.moved().is_none() && again.handed() == 0);
        drop(again);
        BASE.store(0, Release);
    }

    /// ShutterSix's camera follows every touch of the mouse, and its keys: none of that is in a photo.
    #[test]
    fn a_camera_that_is_touched_is_held_with_its_place() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let mut engine = Engine::new(PLAIN, 1.5);
        installed(engine.base());
        let at = |x: f32, part: [i16; 2]| [x, 7.0, 7.0, f32::from_bits(u32::from(part[0] as u16) | u32::from(part[1] as u16) << 16)];
        engine.view[3] = at(31.0, [-2, 3]);
        let held = hold().unwrap();
        assert_eq!(engine.hands_over_all(), (PLAIN, engine.view[3]));
        let (was, touched) = (engine.view[3], View { ahead: [0.3, 0.95, 0.0], angle: 20.0, ..PLAIN });
        // Turned and narrowed, 2 m on in the next part of the world, and 20 m up: with no piece yet, and with one.
        engine.has(touched);
        for place in [at(1.0, [-1, 3]), [31.0, 7.0, 27.0, was[3]]] {
            engine.view[3] = place;
            engine.view[5][1] = 0.05;
            assert_eq!(engine.hands_over_all(), (PLAIN, was));
            held.turn(OTHER);
            assert_eq!(engine.hands_over_all(), (OTHER, was));
            held.turn(PLAIN);
        }
        assert!(held.moved().is_none());
        drop(held);
        assert_eq!(engine.hands_over_all(), (touched, engine.view[3]), "it is where the player has it");
        // Further than that it is over, and so it is with what is no number.
        for place in [at(31.0, [-1, 3]), at(31.0, [-2, 2]), at(f32::NAN, [-2, 3])] {
            engine.view[3] = was;
            let held = hold().unwrap();
            engine.hands_over();
            engine.view[3] = place;
            assert_eq!(engine.hands_over_all().1.map(f32::to_bits), place.map(f32::to_bits));
            assert!(held.moved().unwrap().contains("too far"));
        }
        installed(0);
    }

    #[test]
    fn photo_mode_is_open_or_not() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let mut engine = Engine::new(PLAIN, 1.5);
        installed(0);
        assert!(!photo_mode(), "nothing is known of the engine");
        installed(engine.base());
        assert!(photo_mode());
        engine.is_played();
        assert!(!photo_mode());
        engine.numbers[PHOTO_MODE / 8] = 0;
        assert!(!photo_mode(), "the game is only starting");
        installed(0);
    }

    #[test]
    fn a_piece_is_a_cut_once_at_the_most() {

        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let mut engine = Engine::new(PLAIN, 1.5);
        installed(engine.base());
        engine.view[FLAGS / 16][FLAGS % 16 / 4] = f32::from_bits(0x1234_0018);
        let held = hold().unwrap();
        let flags = |engine: &Engine| {
            let copy = *engine.view;
            // SAFETY: this test's memory.
            unsafe { handed_over(copy.as_ptr() as usize, engine.base()) };
            copy[FLAGS / 16][FLAGS % 16 / 4].to_bits()
        };
        assert_eq!([flags(&engine), flags(&engine)], [0x1234_0018; 2], "nothing is turned yet");
        // (The game's own camera went elsewhere, what is drawn did not.)
        engine.view[0][1] = 0.5;
        assert_eq!((flags(&engine), held.cuts()), (0x1234_0010, 0));
        engine.view[0][1] = 0.0;
        held.turn(OTHER);
        assert_eq!([flags(&engine), flags(&engine), flags(&engine)], [0x1234_0018, 0x1234_0010, 0x1234_0010]);
        assert_eq!(held.cuts(), 3);
        held.turn(PLAIN);
        assert_eq!((flags(&engine), held.cuts()), (0x1234_0018, 1));
        drop(held);
        installed(0);
    }

    #[test]
    fn who_waits_hears_of_it() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let engine = Engine::new(PLAIN, 1.5);
        installed(engine.base());
        let held = hold().unwrap();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(30));
                engine.hands_over();
            });
            assert!(held.whole(Duration::from_secs(5)).is_some());
        });
        drop(held);
        BASE.store(0, Release);
    }
}
