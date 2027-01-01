//! All of it but the game: an engine that hands over its camera's view every frame, and a window that shows some frames later what was drawn from it.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64};
use std::sync::{Mutex, PoisonError};

use super::super::pieces::tests::{SHAPE, WINDOW, apart, camera, enlarged, look, shown, truth};
use super::*;
use crate::engine::{effects, exposure::tests as eye, photo_view::tests::Engine};

const QUICK: Pace = Pace {
    waits: Duration::from_secs(20),
    stalls: Duration::from_millis(400),
    switches: Duration::from_secs(3),
    light: [Duration::from_millis(100), Duration::from_secs(20)],
    frames: 30,
    settles: Duration::from_millis(30),
    again: Duration::from_millis(20),
    piece: Duration::from_millis(300),
    all: Duration::from_secs(60),
    said: Duration::ZERO,
};

/// How the game draws: a change of that takes a reset some frames later, and after it the picture is dark for a while. What it does not draw pixel by
/// pixel has a mark in it.
struct Draws {
    wished: AtomicBool,
    whole: AtomicBool,
    /// How often it was asked.
    asked: AtomicU64,
    /// It never changes; its light never comes back; what is left of the card's memory.
    never: bool,
    dark: bool,
    left: Option<u64>,
    wet: Option<&'static str>,
    kept: bool,
    /// Its settings are what is wished; it is to make its pictures anew once more; how often it did.
    settings: AtomicBool,
    again: AtomicBool,
    resets: AtomicU32,
    /// What the engine's eye does, where it counts.
    eye: Option<Mutex<eye::Engine>>,
    /// So long from its first frame on something of a launcher's lies over the window.
    says: Option<Duration>,
}

fn usual() -> Draws {
    Draws { wished: AtomicBool::new(false), whole: AtomicBool::new(false), asked: AtomicU64::new(0), never: false, dark: false, left: Some(700 << 20), wet: None, kept: false, settings: AtomicBool::new(true), again: AtomicBool::new(false), resets: AtomicU32::new(0), eye: None, says: None }
}

impl Renderer for Draws {
    fn whole(&self, on: bool) -> Result<(), String> {
        self.asked.fetch_add(1, Relaxed);
        self.wished.store(on, Release);
        Ok(())
    }
    fn stands(&self) -> Stands {
        let whole = self.whole.load(Acquire);
        let as_wished = whole == self.wished.load(Acquire) && self.settings.load(Acquire);
        Stands { as_wished, own: whole, drawn: whole.then_some(WINDOW.map(|n| n as u32)), resets: self.resets.load(Acquire) }
    }
    fn missing(&self) -> u64 {
        0
    }
    fn left(&self) -> Option<u64> {
        self.left
    }
    fn wet(&self) -> Option<&'static str> {
        self.wet
    }
    fn kept(&self) -> bool {
        self.kept
    }
}

/// All of them, or why not.
fn taken_of(parts: Parts, pace: &Pace, goes_on: &SyncSender<()>, draws: &Draws) -> Result<Taken, String> {
    let mut so_far = SoFar::default();
    pieces_of(parts, pace, goes_on, draws, &mut so_far)?;
    Ok(so_far.taken.unwrap())
}

const MARK: [u8; 3] = [255, 0, 255];

/// How many texels have the colour of the mark.
fn marked(of: &Picture) -> usize {
    of.texels.chunks_exact(3).filter(|t| t[0] > 190 && t[1] < 90 && t[2] > 190).count()
}

/// The row a launcher's message begins in, white for 200 texels.
const SAID: usize = 40;

fn said_in(of: &Picture) -> bool {
    of.texels[3 * SAID * of.size[0]..][..3 * 200].iter().all(|&t| t > 250)
}

/// The window's picture: from this view, with dark corners or without, whether every pixel was drawn, and how bright it is.
fn window(view: &View, corners: bool, whole: bool, bright: f32) -> Vec<u8> {
    let mut texels = shown(view, WINDOW, corners).texels;
    if bright < 1.0 {
        texels.iter_mut().for_each(|t| *t = (f32::from(*t) * bright) as u8);
    }
    if !whole {
        (0..30 * 30).map(|i| (100 + i / 30) * WINDOW[0] + 100 + i % 30).for_each(|i| texels[3 * i..][..3].copy_from_slice(&MARK));
    }
    texels
}

/// Runs `f` beside a game whose camera has the view `camera` says for the `n`th frame.
fn beside_a_game<T: Send>(photo_mode: bool, draws: &Draws, camera: impl Fn(u64) -> Option<View> + Send + Sync, f: impl FnOnce() -> T + Send) -> (T, View) {
    beside_a_game_with(draws, |n| camera(n).map(|view| (photo_mode, view)), f)
}

/// The same, and `camera` also says whether it is Photo Mode's.
fn beside_a_game_with<T: Send>(draws: &Draws, camera: impl Fn(u64) -> Option<(bool, View)> + Send + Sync, f: impl FnOnce() -> T + Send) -> (T, View) {
    // (Where nothing is said about the engine's eye, nothing is known of it. First of the three, as the test at night has it: else they wait for each other.)
    let _eye = draws.eye.is_none().then(|| eye::ONE.lock().unwrap_or_else(PoisonError::into_inner));
    let _one = photo_view::tests::ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let _window = bare::tests::ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let first = camera(0).unwrap().1;
    let mut engine = Engine::new(first, SHAPE as f32);
    engine.installed();
    let ended = AtomicBool::new(false);
    let last = Mutex::new(first);
    let done = std::thread::scope(|s| {
        let (engine, ended, last) = (&mut engine, &ended, &last);
        s.spawn(move || {
            let mut on_their_way = VecDeque::new();
            let (mut wished, mut since) = (0, 0u64);
            let began = Instant::now();
            for n in 0.. {
                if ended.load(Acquire) && n > 5 {
                    break;
                }
                if let Some((photo_mode, view)) = camera(n) {
                    if !photo_mode {
                        engine.is_played();
                    }
                    let want = draws.wished.load(Acquire);
                    wished = if want == draws.whole.load(Acquire) { 0 } else { wished + 1 };
                    if wished > 10 && !draws.never {
                        draws.whole.store(want, Release);
                    }
                    if wished > 10 && !draws.never || draws.again.swap(false, AcqRel) {
                        draws.resets.fetch_add(1, AcqRel);
                        since = n;
                    }
                    let bright = if let Some(eye) = &draws.eye {
                        let mut eye = eye.lock().unwrap();
                        if since == n && n > 0 {
                            eye.makes_its_pictures_anew();
                        }
                        eye.draws(1);
                        (NIGHT - eye.eye).exp2().min(1.0)
                    } else if since == 0 { 1.0 } else if draws.dark { 0.2 } else { (0.3 + (n - since) as f32 * 0.7 / 40.0).min(1.0) };
                    engine.has(view);
                    let drawn = engine.hands_over();
                    *last.lock().unwrap() = drawn;
                    on_their_way.push_back((drawn, !effects::is_bare(), draws.whole.load(Acquire), bright));
                }
                // Three later the window shows it.
                if on_their_way.len() > 3 {
                    let (view, corners, whole, bright) = on_their_way.pop_front().unwrap();
                    bare::tests::shows(|_| {
                        let mut texels = window(&view, corners, whole, bright);
                        if draws.says.is_some_and(|time| began.elapsed() < time) {
                            texels[3 * SAID * WINDOW[0]..][..3 * 200].fill(255);
                        }
                        (WINDOW, texels, false)
                    });
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        let done = f();
        // (A few more frames, for the view after it.)
        std::thread::sleep(Duration::from_millis(60));
        ended.store(true, Release);
        done
    });
    let last = *last.lock().unwrap();
    engine.is_gone();
    (done, last)
}

/// So many stops the engine's eye is used to in these: at nought it sees next to nothing of it.
const NIGHT: f32 = -4.0;

#[test]
fn at_night_the_engines_eye_is_held_until_it_draws_as_before() {
    let _eye = eye::ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let (view, short) = (camera(45.0), Pace { light: [Duration::from_millis(100), Duration::from_millis(4000)], ..QUICK });
    let (goes_on, _waits) = sync_channel(1);
    for known in [false, true] {
        let mut of = eye::Engine::new(NIGHT, 0.0, false, false);
        of.speed = 0.05;
        of.draws(40);
        let draws = Draws { eye: Some(Mutex::new(of)), ..usual() };
        if !known {
            exposure::tests::forget();
        }
        let mut so_far = SoFar::default();
        let stops = |draws: &Draws| draws.eye.as_ref().unwrap().lock().unwrap().eye;
        let (done, _) = beside_a_game(true, &draws, |_| Some(view), || {
            let done = pieces_of(Parts::So(2), &short, &goes_on, &draws, &mut so_far).map(|_| ());
            comes_back(&draws, &short, 0);
            (done, stops(&draws))
        });
        let taken = so_far.taken.as_ref().unwrap();
        println!("{done:?}, {:.1} bright", so_far.bright);
        if known {
            // Also after the second change it is what it was, or near it.
            assert!(done.0.is_ok() && (done.1 - NIGHT).abs() < 1.0 && so_far.eye.is_some(), "{done:?}");
            assert!(worst(taken) < 2.0);
            assert_eq!(taken.pieces.len(), 4);
        } else {
            // As it was in the game: next to black, and it stays so. What there was is there to look into.
            assert!(done.0.unwrap_err().contains("light") && so_far.eye.is_none());
            assert!(taken.pieces.is_empty() && taken.drawn.as_ref().is_some_and(|p| p.texels.iter().all(|&t| t < 20)));
        }
    }
}

#[test]
fn in_the_dark_a_black_picture_is_not_the_same_light() {
    let of = |light: u8| bare::Look { frame: 0, size: [64, 64], texels: vec![light; 64 * 64 * 3], covered: false };
    // How bright it was, what may come of it when time is up, and what may not. (The second is the night photo that failed, before its light was compared
    // with how bright it was: with a little less light in it, black would have passed.)
    for (was, right, wrong) in [(90, 72, 60), (27, 25, 1), (20, 18, 0), (8, 7, 2), (4, 3, 0)] {
        let (before, [soon, late]) = (of(was), light_again(f32::from(was)));
        let off = |light: u8| change(&before, &of(light)).light[0];
        assert_eq!(bright(&before), f32::from(was));
        assert!(off(right) <= late && off(wrong) > late, "{was}: {late}");
        assert!(soon <= late && soon <= f32::from(was) / 2.0, "{was}: {soon}");
    }
}

#[test]
fn what_there_was_of_one_that_failed_is_kept_and_an_older_one_makes_room() {
    let all = std::env::temp_dir().join(format!("tequila-photo-failed-{}", std::process::id()));
    let of = |light: u8| Picture { size: [4, 2], texels: vec![light; 24] };
    let taken = |light| Taken { view: camera(45.0), shape: SHAPE, parts: 4, whole: of(9), bare: None, drawn: Some(of(light)), pieces: Vec::new() };
    // (Somebody put something of their own there.)
    std::fs::create_dir_all(all.join("2020 mine")).unwrap();
    std::fs::write(all.join("2020 mine/notes.txt"), "mine").unwrap();
    for n in 1..=5u8 {
        let photo = PathBuf::from(format!("x/2026-12-30_17-42-0{n}-000.png"));
        keep_failed(&taken(n), "too dark", &all, &photo).unwrap();
        if n == 2 {
            std::fs::write(all.join("2026-12-30_17-42-01-000/notes.txt"), "mine").unwrap();
        }
    }
    let mut there: Vec<String> = std::fs::read_dir(&all).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
    there.sort();
    // The first has only what was not ours; the second is gone.
    assert_eq!(there, ["2020 mine", "2026-12-30_17-42-01-000", "2026-12-30_17-42-03-000", "2026-12-30_17-42-04-000", "2026-12-30_17-42-05-000"]);
    assert_eq!(std::fs::read_dir(all.join(&there[1])).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>(), ["notes.txt"]);
    let last = all.join(&there[4]);
    assert_eq!(std::fs::read_to_string(last.join(WHY)).unwrap(), "too dark");
    assert_eq!((kept(&last).drawn, kept(&last).pieces.len()), (Some(of(5)), 0));
    std::fs::remove_dir_all(&all).unwrap();
}

#[test]
fn how_many_pieces_the_player_wants() {
    let all = [None, Some(""), Some("2"), Some(" 4 "), Some("9"), Some("yes"), Some("0"), Some("1"), Some("off")];
    let (enough, so) = (Some(Parts::Enough), |n| Some(Parts::So(n)));
    assert_eq!(all.map(parts), [enough, enough, so(2), so(4), so(5), enough, None, None, None]);
    assert_eq!(name(Path::new("a/2026-12-29_22-00-00-000.png"), [3840, 2160]), Path::new("a/2026-12-29_22-00-00-000 4K.png"));
    assert_eq!(name(Path::new("b.png"), [960, 540]), Path::new("b 960x540.png"));
}

#[test]
fn a_photo_is_made_and_the_camera_is_the_games_again() {
    let view = camera(45.0);
    let folder = std::env::temp_dir().join(format!("tequila-photo-4k-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (goes_on, waits) = sync_channel(1);
    // (On a busy PC a frame of this game may take long.)
    let pace = Pace { stalls: Duration::from_secs(10), ..QUICK };
    let draws = usual();
    let (taken, last) = beside_a_game(true, &draws, |_| Some(view), || taken_of(Parts::So(3), &pace, &goes_on, &draws));
    let taken = taken.unwrap();
    assert_eq!((last, effects::is_bare()), (view, false));
    // As the player has it again; and nothing but the first look was drawn that way.
    assert_eq!((draws.wished.load(Acquire), draws.asked.load(Relaxed)), (false, 2));
    assert!(marked(&taken.whole) > 800 && marked(taken.drawn.as_ref().unwrap()) == 0 && taken.pieces.iter().all(|p| marked(&p.picture) == 0));
    assert!(waits.try_recv().is_err(), "nothing held it up");
    assert_eq!((taken.pieces.len(), taken.bare.is_some(), taken.whole.size), (9, true, WINDOW));
    let (fits, joined) = pieces::join(&taken, 0.0);
    let joined = joined.unwrap();
    look("taken.png", &joined.picture);
    assert_eq!(marked(&joined.picture), 0, "something nobody drew is in the photo");
    let want = truth(&view, true);
    let (now, before) = (apart(&joined.picture, &want), apart(&enlarged(&taken.whole), &want));
    println!("{now:.2} from the truth, enlarged {before:.2}, dense {:.2}", joined.dense);
    assert!(now < 0.5 * before, "{now} {before}: {fits:?}");
    // What is kept of it gives the same photo.
    keep(&taken, &folder).unwrap();
    let again = kept(&folder);
    assert_eq!((again.view, again.shape, again.parts, again.pieces.len(), again.drawn.is_some()), (taken.view, taken.shape, 3, 9, true));
    assert!(pieces::join(&again, 0.0).1.unwrap().picture == joined.picture);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// As ShutterSix's free camera does when the mouse is touched: before the engine draws every pixel, while its light comes back and between the pieces.
#[test]
fn a_camera_that_is_touched_is_not_in_the_photo() {
    let view = camera(45.0);
    let (goes_on, _waits) = sync_channel(1);
    let touched = |n: u64| Some(if n < 12 { view } else { View { angle: 44.0 - (n % 50) as f32 / 5.0, ..view } });
    let (draws, pace) = (usual(), Pace { stalls: Duration::from_secs(10), ..QUICK });
    let (taken, last) = beside_a_game(true, &draws, touched, || taken_of(Parts::So(3), &pace, &goes_on, &draws));
    let taken = taken.unwrap();
    let off = apart(&pieces::join(&taken, 0.0).1.unwrap().picture, &truth(&taken.view, true));
    println!("{off:.2} from the truth, at {} degrees", taken.view.angle);
    let (still, _) = beside_a_game(true, &draws, |_| Some(view), || taken_of(Parts::So(3), &pace, &goes_on, &draws));
    let best = apart(&pieces::join(&still.unwrap(), 0.0).1.unwrap().picture, &truth(&view, true));
    assert!(off <= 1.05 * best, "{off}, and {best} if nobody touches it");
    // And then it is the player's again.
    assert!(last.angle <= 44.0 && !effects::is_bare() && !draws.wished.load(Acquire));
}

#[test]
fn who_leaves_photo_mode_ends_it() {
    let view = camera(45.0);
    let (goes_on, _waits) = sync_channel(1);
    let draws = usual();
    let of_the_game = View { angle: 60.0, ..view };
    let leaves = |n: u64| (n < 60, if n < 60 { view } else { of_the_game });
    let (taken, last) = beside_a_game_with(&draws, |n| Some(leaves(n)), || taken_of(Parts::So(3), &QUICK, &goes_on, &draws));
    assert_eq!(taken.err().unwrap(), "Photo Mode was left");
    assert_eq!((last, effects::is_bare(), draws.wished.load(Acquire)), (of_the_game, false, false));
}

/// How far the worst of the pieces, and the whole they are compared with, is from what it should show: far if it was taken before its light was there.
fn worst(taken: &Taken) -> f64 {
    let whole = apart(taken.drawn.as_ref().unwrap(), &shown(&taken.view, WINDOW, true));
    let all = taken.pieces.iter().map(|p| apart(&p.picture, &shown(&p.view, WINDOW, false))).fold(whole, f64::max);
    println!("the worst is {all:.2} from the truth");
    all
}

#[test]
fn settings_that_come_later_than_the_size_are_waited_for() {
    // The thread that gives the engine its settings waits for the photo to be over; with them comes another reset.
    let view = camera(45.0);
    let (goes_on, waits) = sync_channel(1);
    let draws = Draws { settings: AtomicBool::new(false), ..usual() };
    let (taken, went_on) = std::thread::scope(|s| {
        let of = &draws;
        let game = s.spawn(move || {
            // (Other tests may be before this one: its time runs from when the engine is asked.)
            let waits_since = Instant::now();
            while of.asked.load(Acquire) == 0 && waits_since.elapsed() < Duration::from_secs(120) {
                std::thread::sleep(Duration::from_millis(1));
            }
            let begun = Instant::now();
            let heard = waits.recv_timeout(Duration::from_secs(10)).is_ok();
            of.again.store(true, Release);
            of.settings.store(true, Release);
            heard.then(|| begun.elapsed())
        });
        let (taken, _) = beside_a_game(true, &draws, |_| Some(view), || taken_of(Parts::So(2), &QUICK, &goes_on, &draws));
        (taken.unwrap(), game.join().unwrap())
    });
    println!("went on after {went_on:?}, {} resets", draws.resets.load(Acquire));
    // (And it tells: a picture a tenth too dark is far.)
    assert!(apart(&Picture { size: WINDOW, texels: window(&view, true, true, 0.9) }, &shown(&view, WINDOW, true)) > 5.0);
    assert!(went_on.is_some_and(|after| after >= QUICK.switches / 3 && after < QUICK.switches));
    assert!(worst(&taken) < 1.0 && marked(taken.drawn.as_ref().unwrap()) == 0);
}

#[test]
fn a_piece_the_engine_made_its_pictures_anew_under_is_taken_again() {
    let view = camera(45.0);
    let (goes_on, _waits) = sync_channel(1);
    for (times, fine) in [(1, true), (100, false)] {
        let (draws, seen) = (usual(), AtomicU64::new(0));
        // (Once the pieces are being taken, in the middle of one.)
        let anew = |_| {
            let n = if effects::is_bare() { seen.fetch_add(1, Relaxed) + 1 } else { 0 };
            if n % 15 == 14 && n / 15 < times {
                draws.again.store(true, Release);
            }
            Some(view)
        };
        let (taken, last) = beside_a_game(true, &draws, anew, || taken_of(Parts::So(2), &QUICK, &goes_on, &draws));
        assert_eq!((last, effects::is_bare(), draws.wished.load(Acquire), taken.is_ok()), (view, false, false, fine), "{:?}", taken.as_ref().err());
        match taken {
            Ok(taken) => assert!(worst(&taken) < 1.0),
            Err(why) => assert!(why.contains("again and again"), "{why}"),
        }
    }
}

#[test]
fn it_is_over_when_the_light_is_back() {
    let took = |draws: &Draws, resets| {
        let begun = Instant::now();
        comes_back(draws, &QUICK, resets);
        begun.elapsed()
    };
    let (none, light) = (Duration::from_millis(50), QUICK.light[0]);
    // Nothing was changed: nothing to wait for.
    let draws = usual();
    assert!(took(&draws, 0) < none);
    // It made its pictures anew meanwhile.
    draws.resets.store(2, Release);
    assert!(took(&draws, 0) >= light);
    assert!(took(&draws, 2) < none);
    // It is still to change back, and does so later; and once more a little after that.
    draws.settings.store(false, Release);
    let last = Mutex::new(None);
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(3 * light);
            draws.resets.store(3, Release);
            draws.settings.store(true, Release);
            std::thread::sleep(light / 2);
            draws.resets.store(4, Release);
            *last.lock().unwrap() = Some(Instant::now());
        });
        comes_back(&draws, &QUICK, 2);
        let after = last.lock().unwrap().expect("not before the last one").elapsed();
        assert!(after >= light - QUICK.again && after < 3 * light, "{after:?}");
    });
}

#[test]
fn fog_is_not_another_scene() {
    let of = |much: i32, seed: usize| {
        let texel = |i: usize| (120 + ((i / 3 % WINDOW[0] / 6 + i / 3 / WINDOW[0] / 6) % 2) as i32 * much + (i / 3 * (7919 + seed) % 97 % 13) as i32 - 6) as u8;
        Picture { size: WINDOW, texels: (0..WINDOW[0] * WINDOW[1] * 3).map(texel).collect() }
    };
    let [fog, clear] = [0, 60].map(|much| pieces::alike_at(&of(much, 0), &of(much, 24)));
    println!("fog {fog:?}, clear {clear:?}");
    assert!(fog.is_none() && clear.is_some_and(|how| how > 0.8));
    // Another scene is one.
    assert!(pieces::alike_at(&of(60, 0), &shown(&camera(45.0), WINDOW, true)).unwrap() < 0.5);
}

#[test]
fn whatever_goes_wrong_the_game_draws_as_before() {
    let view = camera(45.0);
    let (goes_on, waits) = sync_channel(1);
    let short = Pace { light: [Duration::from_millis(100), Duration::from_millis(1500)], ..QUICK };
    let cases = [
        ("every pixel", Draws { never: true, ..usual() }, 2),
        ("light", Draws { dark: true, ..usual() }, 2),
    ];
    for (why, draws, asked) in cases {
        let (taken, last) = beside_a_game(true, &draws, |_| Some(view), || taken_of(Parts::So(2), &short, &goes_on, &draws));
        let said = taken.err().expect(why);
        println!("{said}");
        assert!(said.contains(why), "{said}");
        assert_eq!((last, effects::is_bare(), draws.wished.load(Acquire), draws.asked.load(Relaxed)), (view, false, false, asked));
    }
    assert!(waits.try_recv().is_ok(), "the game may be what it waits for");
    // Also if something breaks.
    let draws = usual();
    let broke = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _full = Whole::new(&draws).unwrap();
        assert!(draws.wished.load(Acquire));
        panic!("(meant to)");
    }));
    assert!(broke.is_err() && !draws.wished.load(Acquire));
}

/// (Two photos were taken with a reset on wet ground: afterwards the game was dry and golden.)
#[test]
fn in_the_rain_the_engine_is_left_as_it_is_and_the_pieces_are_smaller() {
    let view = camera(45.0);
    let (goes_on, _waits) = sync_channel(1);
    // A launcher says "Photo saved" over its window for a while: in the first picture, and in no piece.
    let draws = Draws { wet: Some("the ground is wet"), says: Some(Duration::from_secs(2)), ..usual() };
    // (On a busy PC a frame of this game may take long.)
    let pace = Pace { stalls: Duration::from_secs(10), said: Duration::from_secs(3), ..QUICK };
    let (taken, last) = beside_a_game(true, &draws, |_| Some(view), || taken_of(Parts::Enough, &pace, &goes_on, &draws));
    let taken = taken.unwrap();
    // Nothing is asked of the engine, and it makes nothing anew: that is what the rain does not outlast.
    assert_eq!((draws.asked.load(Relaxed), draws.resets.load(Relaxed), taken.drawn.is_some()), (0, 0, true), "the whole view is taken once more at the end");
    assert_eq!((taken.parts, taken.pieces.len()), (IN_THE_WET, IN_THE_WET * IN_THE_WET));
    assert_eq!((last, effects::is_bare()), (view, false));
    assert!(taken.pieces.iter().all(|p| marked(&p.picture) > 800), "drawn as the player has it");
    let said: Vec<_> = taken.pieces.iter().filter(|p| said_in(&p.picture)).map(|p| p.at).collect();
    assert!(said_in(&taken.whole) && !said_in(taken.drawn.as_ref().unwrap()) && said.is_empty(), "{said:?}");
    // With DLSS Ultra Quality, 1472 of 1920, there is a drawn pixel for every texel.
    let dense = pieces::density(&taken.view, taken.shape, taken.parts, [1920, 1080]).unwrap() * 1472.0 / 1920.0;
    assert!(dense >= 1.0, "{dense}");
}

#[test]
fn in_the_dry_the_engine_is_left_as_it_is_if_the_player_wants_it() {
    let view = camera(45.0);
    let (goes_on, _waits) = sync_channel(1);
    let draws = Draws { kept: true, ..usual() };
    let pace = Pace { stalls: Duration::from_secs(10), ..QUICK };
    let (taken, last) = beside_a_game(true, &draws, |_| Some(view), || taken_of(Parts::Enough, &pace, &goes_on, &draws));
    let taken = taken.unwrap();
    assert_eq!((draws.asked.load(Relaxed), draws.resets.load(Relaxed), taken.drawn.is_some()), (0, 0, true));
    assert_eq!((taken.parts, taken.pieces.len()), (IN_THE_WET, IN_THE_WET * IN_THE_WET));
    assert_eq!((last, effects::is_bare()), (view, false));
}

#[test]
fn with_too_little_of_the_cards_memory_the_engine_is_left_as_it_is() {
    let view = camera(45.0);
    let (goes_on, _waits) = sync_channel(1);
    let draws = Draws { left: Some(0), ..usual() };
    let pace = Pace { stalls: Duration::from_secs(10), ..QUICK };
    let (taken, last) = beside_a_game(true, &draws, |_| Some(view), || taken_of(Parts::Enough, &pace, &goes_on, &draws));
    let taken = taken.unwrap();
    assert_eq!((draws.asked.load(Relaxed), draws.resets.load(Relaxed), taken.drawn.is_some()), (0, 0, true));
    assert_eq!((taken.parts, taken.pieces.len()), (IN_THE_WET, IN_THE_WET * IN_THE_WET));
    assert_eq!((last, effects::is_bare()), (view, false));
    // What it takes goes by the window: 1920x1200 is 329 MB, and not known is no reason.
    let lacks = |left| Whole::lacks(&Draws { left, ..usual() }, [1920, 1200]);
    assert!(lacks(Some(329 << 20)).is_some() && lacks(Some(330 << 20)).is_none() && lacks(None).is_none());
}

#[test]
fn outside_photo_mode_there_is_only_the_ordinary_one() {
    let view = camera(45.0);
    let (goes_on, _waits) = sync_channel(1);
    let draws = usual();
    let (taken, last) = beside_a_game(false, &draws, |_| Some(view), || taken_of(Parts::So(3), &QUICK, &goes_on, &draws));
    assert!(taken.err().unwrap().contains("Photo Mode"));
    assert_eq!(draws.asked.load(Relaxed), 0);
    assert_eq!((last, effects::is_bare()), (view, false));
}

#[test]
fn a_game_that_waits_for_its_call_goes_on() {
    let view = camera(45.0);
    let (goes_on, waits) = sync_channel(1);
    let went_on = AtomicBool::new(false);
    // Nothing moves until the game may go on.
    let camera = |n: u64| (n < 4 || went_on.load(Acquire)).then_some(view);
    std::thread::scope(|s| {
        let went_on = &went_on;
        s.spawn(move || {
            waits.recv_timeout(Duration::from_secs(20)).unwrap();
            went_on.store(true, Release);
        });
        let draws = usual();
        let (taken, _) = beside_a_game(true, &draws, camera, || {
            std::thread::sleep(Duration::from_millis(100));
            taken_of(Parts::So(2), &QUICK, &goes_on, &draws)
        });
        assert_eq!(taken.unwrap().pieces.len(), 4);
    });
}

#[test]
fn a_picture_is_still_or_not() {
    let of = |f: &dyn Fn(usize) -> u8| bare::Look { frame: 0, size: [64, 40], texels: (0..64 * 40 * 3).map(f).collect(), covered: false };
    let grain = |i: usize| 100 + (i * 7919 % 7) as u8;
    let (a, b) = (of(&grain), of(&|i| grain(i + 5)));
    let still = change(&a, &b);
    assert!(still.is_none(), "{still:?}");
    // One corner became lighter.
    let c = change(&a, &of(&|i| grain(i) + if i / 3 % 64 < 32 && i / 192 < 32 { 20 } else { 0 }));
    assert!((c.light[1] - 20.0).abs() < 0.1 && !c.is_none(), "{c:?}");
    assert!(!change(&a, &bare::Look { frame: 0, size: [1, 1], texels: vec![0; 3], covered: false }).is_none());
    // A texture comes: no part of it gets lighter, all of it finer.
    let texture = |much: i32| of(&|i| (120 + if (i / 3 % 64 / 2 + i / 192 / 2) % 2 == 0 { much } else { -much }) as u8);
    let looks = [5, 20, 40, 40].map(texture);
    let found = [0, 1, 2].map(|i| change(&looks[i], &looks[i + 1]));
    assert!(found.iter().all(|c| c.light[1] < 0.1), "{found:?}");
    assert_eq!(found.map(|c| c.is_none()), [false, false, true], "{found:?}");
    // Also if it is in one part alone.
    let mut one = looks[0].texels.clone();
    (0..32 * 192).filter(|i| i % 192 < 96).for_each(|i| one[i] = looks[1].texels[i]);
    assert!(!change(&looks[0], &bare::Look { frame: 0, size: [64, 40], texels: one, covered: false }).is_none());
}

#[test]
fn more_time_for_a_piece_moves_the_limits() {
    let long = USUAL.settling(Duration::from_secs(12));
    assert!(long.settles == Duration::from_secs(12) && long.piece > long.settles);
    assert_eq!(USUAL.settling(USUAL.settles).piece, USUAL.piece);
    assert_eq!([4, 9, 16, 25].map(minutes), [2, 2, 3, 4]);
    // As many as there may be, each as long as it may take and two looks more, as the slowest did in the game (7.4 s with 7 allowed).
    for (pace, pieces) in [(long, 16), (USUAL.settling(Duration::from_secs(3)), 16), (USUAL, 25)] {
        assert!(pace.for_all(pieces) >= (pace.piece + 4 * pace.again) * pieces as u32);
    }
}

/// What [`keep`] wrote.
fn kept(folder: &Path) -> Taken {
    let picture = |name: &str| {
        let file = std::fs::read(folder.join(name)).ok()?;
        let mut head = file.splitn(4, |&b| b == b'\n');
        assert_eq!(head.next(), Some(&b"P6"[..]));
        let size: Vec<usize> = std::str::from_utf8(head.next()?).ok()?.split(' ').map(|n| n.parse().unwrap()).collect();
        assert_eq!(head.next(), Some(&b"255"[..]));
        Some(Picture { size: [size[0], size[1]], texels: head.next()?.to_vec() })
    };
    let text = std::fs::read_to_string(folder.join(VIEWS)).unwrap();
    let mut lines = text.lines().map(|l| l.split(' ').collect::<Vec<_>>());
    let view = |n: &[&str]| {
        let n: Vec<f32> = n.iter().map(|n| n.parse().unwrap()).collect();
        let v = |i: usize| [n[i], n[i + 1], n[i + 2]];
        View { right: v(0), ahead: v(3), above: v(6), angle: n[9] }
    };
    let first = lines.next().unwrap();
    let piece = |l: Vec<&str>| Piece { at: [l[0].parse().unwrap(), l[1].parse().unwrap()], view: view(&l[2..]), picture: picture(&format!("piece-{}-{}.ppm", l[0], l[1])).unwrap() };
    Taken { view: view(&first[2..]), shape: first[1].parse().unwrap(), parts: first[0].parse().unwrap(), whole: picture(WHOLE).unwrap(), bare: picture(BARE), drawn: picture(DRAWN), pieces: lines.map(piece).collect() }
}

/// `TEQUILA_TEST_PHOTO=<folder>`: joins what was kept of a photo again, as `joined.png` in there, and says what it found.
#[test]
#[ignore = "needs what was kept of a photo (TEQUILA_TEST_PHOTO)"]
fn joins_what_was_kept() {
    let folder = PathBuf::from(std::env::var_os("TEQUILA_TEST_PHOTO").expect("TEQUILA_TEST_PHOTO"));
    let begun = Instant::now();
    let (fits, joined) = pieces::join(&kept(&folder), sharpness(set("LARP_PHOTO_SHARPEN").as_deref()));
    println!("{:.1} s", begun.elapsed().as_secs_f32());
    fits.iter().for_each(|f| println!("{f:?}"));
    let joined = joined.unwrap();
    println!("dense {:.2}, enlarged {:.4}, laid over {:.4}", joined.dense, joined.enlarged, joined.laid_over);
    std::fs::write(folder.join("joined.png"), pictures::png(joined.picture.size.map(|n| n as u32), &joined.picture.texels)).unwrap();
}

/// `TEQUILA_TEST_PHOTO=<folder>`: puts there what is kept of a photo in a window of 1920 by 1080, for [`joins_what_was_kept`].
#[test]
#[ignore = "takes a while (TEQUILA_TEST_PHOTO)"]
fn makes_one_as_large_as_the_window() {
    let folder = PathBuf::from(std::env::var_os("TEQUILA_TEST_PHOTO").expect("TEQUILA_TEST_PHOTO"));
    let (view, size) = (camera(45.0), [1920, 1080]);
    let piece = |at| {
        let view = pieces::view_of(&view, SHAPE, at, 4).unwrap();
        Piece { at, view, picture: shown(&view, size, false) }
    };
    let all = pieces::order(4).into_iter().map(piece).collect();
    keep(&Taken { view, shape: SHAPE, parts: 4, whole: shown(&view, size, true), bare: None, drawn: Some(shown(&view, size, true)), pieces: all }, &folder).unwrap();
}

/// `TEQUILA_TEST_PHOTO=<folder>`: how pieces of a real photo compare with the whole picture as they are, with a wind through each, and with the picture of
/// the piece beside each: that is what the limits for a piece that moved go by.
#[test]
#[ignore = "needs what was kept of a photo (TEQUILA_TEST_PHOTO)"]
fn a_wind_and_another_picture_are_told_apart() {
    let folder = PathBuf::from(std::env::var_os("TEQUILA_TEST_PHOTO").expect("TEQUILA_TEST_PHOTO"));
    let as_it_is = kept(&folder);
    let n = as_it_is.pieces.len();
    let far: f64 = set("FAR").map_or(0.0, |far| far.parse().unwrap());
    // (`ONE`: only that one; and the photo goes to `TEQUILA_TEST_PICTURES`.)
    let one: Option<usize> = set("ONE").map(|one| one.parse().unwrap());
    let with = |i: usize| match far {
        _ if one.is_some_and(|one| one != i) => as_it_is.pieces[i].picture.clone(),
        0.0 => as_it_is.pieces[i].picture.clone(),
        // (Another picture.)
        far if far < 0.0 => as_it_is.pieces[(i + -far as usize) % n].picture.clone(),
        far => pieces::tests::blown(&as_it_is.pieces[i].picture, 4.0 * far, 48.0),
    };
    let all = (0..n).map(|i| Piece { at: as_it_is.pieces[i].at, view: as_it_is.pieces[i].view, picture: with(i) }).collect();
    let of = Taken { pieces: all, view: as_it_is.view, shape: as_it_is.shape, parts: as_it_is.parts, whole: as_it_is.whole.clone(), bare: as_it_is.bare.clone(), drawn: as_it_is.drawn.clone() };
    let (fits, joined) = pieces::join(&of, sharpness(set("LARP_PHOTO_SHARPEN").as_deref()));
    match &joined {
        Ok(joined) => look(&format!("wind-{far}.png"), &joined.picture),
        Err(why) => println!("{why}"),
    }
    for f in fits {
        println!("far {far} {:?} alike {:.2} roughly {:.2} other {:.3} left {:.1} off {:.1} {:.1}", f.at, f.alike.unwrap_or(-9.0), f.roughly.unwrap_or(-9.0), f.other, f.left, f.off[0], f.off[1]);
    }
}

#[test]
fn where_the_menus_cannot_be_kept_out_there_is_only_the_ordinary_one() {
    let view = camera(45.0);
    let (goes_on, _waits) = sync_channel(1);
    let draws = usual();
    let (done, after) = beside_a_game(true, &draws, |_| Some(view), || {
        bare::tests::WINDOW.lock().unwrap().cannot_hide = true;
        bare::GOES_ON.store(true, Release);
        let done = taken_of(Parts::So(2), &QUICK, &goes_on, &draws).map(|_| ());
        bare::GOES_ON.store(false, Release);
        bare::tests::WINDOW.lock().unwrap().cannot_hide = false;
        done
    });
    assert!(done.unwrap_err().contains("menus"));
    assert_eq!((after, effects::is_bare()), (view, false));
    assert_eq!(draws.asked.load(Relaxed), 0);
}
