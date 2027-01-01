//! A photo with more texels than the window has: Photo Mode's scene stands still, so beside the ordinary photo narrower views of it are drawn one after
//! the other, each as large as the window, and joined to one of twice the size each way ([`super::pieces`]): in a window of 1920 by 1080 one of 3840 by
//! 2160. There are as many pieces as it takes for every texel of the photo to be one the engine drew.
//!
//! None of it is made up: while the pieces are taken the engine draws every pixel of the window itself and smooths them by its own means, without DLSS
//! or another upscaler, and with no less than its own quality of shadows and distances ([`crate::settings::photo`]). That takes a reset of the engine's
//! renderer, after which its light needs a while to be what it was; and one more after the last piece, when all is as the player has it again. The engine's
//! eye is held as it was all that time ([`crate::engine::exposure`]).
//!
//! What the rain has left does not outlast such a reset, neither in the picture nor in the game ([`crate::engine::wet`]). So in the rain and on wet
//! ground there is none: the engine draws as the player has it, with his upscaler if he has one, and the views are narrower instead ([`IN_THE_WET`]),
//! so that there is still about a drawn pixel for every texel of the photo. `PHOTO4K_KEEP_DLSS=1` has it so in the dry, too.
//!
//! The ordinary photo is taken first and in any case. The game waits in its call for a screenshot meanwhile, with its menus out of the way, but no
//! longer than [`Pace::waits`]; whatever goes wrong, the camera, the renderer and the picture's effects are the game's own again, and there is one photo.
//!
//! `PHOTO4K_PIECES`: so many pieces each way (2 to 5; as many as it takes without it), `0` for none. `PHOTO4K_SETTLE_MS`: how long each stands
//! before it is looked at. `PHOTO4K_SHARPEN`: how much the photo is sharpened (0 to 1; as the game's picture without it). `PHOTO4K_RAW`: of so many
//! photos everything they are made of is kept, in `photo-4k` beside the log; and of the last three that came to nothing what there was, in
//! `photo-4k-failed`, with the reason. All of them can stand in `Photo4K.ini` as well ([`crate::log::set`]).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::{Duration, Instant};

use super::pieces::{self, Joined, Picture, Piece, Taken};
use crate::engine::effects::Bare;
use crate::engine::exposure;
use crate::engine::photo_view::{self, Held, View};
use crate::engine::wet;
use crate::log::set;
use crate::panels;
use crate::render::upscaler::{self, Stands};
use crate::render::{bare, pictures};

/// How long things take.
#[derive(Clone, Copy, Debug)]
struct Pace {
    /// The game waits so long at the most.
    waits: Duration,
    /// Who hears nothing for so long lets the game go on: it may be what everything waits for.
    stalls: Duration,
    /// The engine takes so long at the most until it draws every pixel; and as long again until it goes on if it waits for the game for that.
    switches: Duration,
    /// After that its light has so long at the least and at the most until it is what it was, and so many frames.
    light: [Duration; 2],
    frames: u64,
    /// A piece stands so long before the first look at it, and so long between that and the next.
    settles: Duration,
    again: Duration,
    /// As long as it still changes it is looked at again, but not beyond this.
    piece: Duration,
    /// All of them, from the first on.
    all: Duration,
    /// What a launcher says of the ordinary photo is gone from the window by then (Tequila: 6 s, seen in the first piece of four photos).
    said: Duration,
}

const USUAL: Pace = Pace {
    waits: Duration::from_secs(20),
    stalls: Duration::from_millis(1500),
    switches: Duration::from_secs(15),
    // (Measured in Photo Mode with another launcher: some 14 s and 200 frames after such a reset it was right; after 3 s it was washed out, with black smears.)
    light: [Duration::from_secs(14), Duration::from_secs(45)],
    frames: 200,
    settles: Duration::from_millis(3000),
    again: Duration::from_millis(500),
    piece: Duration::from_millis(7000),
    all: Duration::from_secs(90),
    said: Duration::from_secs(10),
};

impl Pace {
    /// With another time for a piece to settle; the limit for one goes with it.
    fn settling(self, settles: Duration) -> Pace {
        Pace { settles, piece: self.piece.max(settles + Duration::from_secs(4)), ..self }
    }

    /// The limit for so many pieces: none is too much that keeps to its own, and two may have to be taken again.
    fn for_all(&self, pieces: usize) -> Duration {
        let piece = self.piece + Duration::from_secs(3);
        self.all.max(piece * pieces as u32 + 2 * (piece + self.light[0]))
    }
}
/// So many frames were begun with a piece's view, and so many shown since, before it is looked at: the ones on their way are older.
const BEGUN: u64 = 4;
const SHOWN: u64 = 8;
/// So many pieces each way where the engine draws on as the player has it: enough for upscalers that draw three quarters of the window each way or more
/// (DLSS Ultra Quality: 1472 of 1920), and the most there are.
const IN_THE_WET: usize = 5;
/// So long nothing may come even when the game goes on.
const NOTHING: Duration = Duration::from_secs(10);

/// How many pieces each way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parts {
    /// Until every texel of the photo was drawn.
    Enough,
    So(usize),
}

/// None if there shall be no pieces.
fn parts(set: Option<&str>) -> Option<Parts> {
    match set.map(str::trim).filter(|set| !set.is_empty()) {
        None => Some(Parts::Enough),
        Some(set) => match set.parse::<usize>() {
            Ok(n) if n < 2 => None,
            Ok(n) => Some(Parts::So(n.min(5))),
            Err(_) => (!["off", "false", "no"].iter().any(|no| set.eq_ignore_ascii_case(no))).then_some(Parts::Enough),
        },
    }
}

/// What a photo wants of the engine's renderer. (Tests have one of their own.)
trait Renderer: Sync {
    /// It draws every pixel of the window itself, or as the player has it; from its next reset on, which comes by itself.
    fn whole(&self, on: bool) -> Result<(), String>;
    fn stands(&self) -> Stands;
    /// So many of its programs are still being made: what they draw is missing.
    fn missing(&self) -> u64;
    /// So many bytes of the card's memory are left; none: nobody knows.
    fn left(&self) -> Option<u64>;
    /// What there is of rain, which a reset would take out of the game; none: it is dry, or nobody knows.
    fn wet(&self) -> Option<&'static str>;
    /// The player wants it left as it is in the dry, too.
    fn kept(&self) -> bool;
}

struct Engine;

impl Renderer for Engine {
    fn whole(&self, on: bool) -> Result<(), String> {
        upscaler::photo(on)
    }

    fn stands(&self) -> Stands {
        upscaler::stands()
    }

    fn missing(&self) -> u64 {
        // (The launcher does not say. A piece that lacks something does not fit the whole picture, and is seen by that.)
        0
    }

    fn left(&self) -> Option<u64> {
        crate::card::left()
    }

    fn wet(&self) -> Option<&'static str> {
        wet::now().and_then(|wet| wet.why())
    }

    fn kept(&self) -> bool {
        set("PHOTO4K_KEEP_DLSS").is_some_and(|v| ["1", "on", "yes", "true"].contains(&v.trim().to_ascii_lowercase().as_str()))
    }
}

/// As long as this lives the engine draws every pixel itself; then it is as the player has it again.
struct Whole<'a>(&'a dyn Renderer);

impl<'a> Whole<'a> {
    /// The card has not enough memory left for that; what it lacks, for the log.
    fn lacks(of: &dyn Renderer, window: [u32; 2]) -> Option<String> {
        // (What it draws into takes some 280 bytes a pixel, and the player may have it draw as few as four of nine. While it changes over it has less.)
        let more = u64::from(window[0]) * u64::from(window[1]) * 150;
        let left = of.left().filter(|&left| left < more)?;
        Some(format!("the graphics card has only {} MB left, and every pixel takes {}", left >> 20, more >> 20))
    }

    fn new(of: &'a dyn Renderer) -> Result<Whole<'a>, String> {
        of.whole(true)?;
        Ok(Whole(of))
    }
}

impl Drop for Whole<'_> {
    fn drop(&mut self) {
        if let Err(why) = self.0.whole(false) {
            tracing::error!("photo in pieces: the engine draws on for a photo: {why}");
        }
    }
}

/// Makes the large one of the photo that was just asked for as `path`. Comes back when the game may go on: joining and writing it takes longer.
pub(crate) fn take(path: &Path) {
    let Some(parts) = parts(set("PHOTO4K_PIECES").as_deref()) else { return };
    let settles = set("PHOTO4K_SETTLE_MS").and_then(|ms| ms.trim().parse().ok()).map_or(USUAL.settles, Duration::from_millis);
    let pace = USUAL.settling(settles.min(Duration::from_secs(30)));
    let (goes_on, waits) = sync_channel(1);
    static UNDER_WAY: AtomicBool = AtomicBool::new(false);
    if UNDER_WAY.swap(true, AcqRel) {
        tracing::info!("photo in pieces: none of this one, the one before is not done");
        panels::notice("Only the normal photo was saved", "the 4K photo before it is not done yet");
        return;
    }
    let path = path.to_owned();
    bare::GOES_ON.store(false, Release);
    let work = move || {
        let (begun, resets) = (Instant::now(), Engine.stands().resets);
        #[cfg(not(test))]
        let open = bare::Open::new();
        #[cfg(test)]
        let open = Ok::<(), String>(());
        let mut so_far = SoFar::default();
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            open.as_ref().map_err(String::clone)?;
            make(&path, parts, &pace, &goes_on, &Engine, &mut so_far)
        }));
        let done = done.unwrap_or_else(|_| Err("something broke, see the log".into()));
        tracing::info!("photo in pieces: over after {:.1} s: {done:?}", begun.elapsed().as_secs_f32());
        // (Not a word before that: whoever saves the next one at once would have it in half a light.)
        bare::shows_all_again();
        comes_back(&Engine, &pace, resets);
        wet::tell("when all is as the player has it again");
        let held = so_far.eye.take().is_some();
        panels::is_over();
        match done {
            Ok(large) => {
                panels::notice("4K photo saved", large.file_name().unwrap_or_default().to_string_lossy());
            }
            Err(why) => {
                tracing::warn!("photo in pieces: only the ordinary one: {why}");
                panels::notice("Only the normal photo was saved", &why);
                if let (Some(taken), Some(all)) = (&so_far.taken, failed_ones())
                    && let Err(e) = keep_failed(taken, &why, &all, &path)
                {
                    tracing::warn!("photo in pieces: {}: {e}", all.display());
                }
            }
        }
        let before = so_far.bright;
        drop(so_far);
        drop(open);
        UNDER_WAY.store(false, Release);
        // (Only for the log: whether the engine finds its way without us, too.)
        for (after, more) in [(2, 2), (5, 3), (10, 5)] {
            if !held {
                break;
            }
            std::thread::sleep(Duration::from_secs(more));
            if UNDER_WAY.load(Acquire) {
                break;
            }
            {
                tracing::info!(before, eye = ?exposure::sight(), "photo in pieces: the engine's eye {after} s after its eye is its own again");
            }
            wet::tell(&format!("{after} s after that"));
        }
    };
    match std::thread::Builder::new().name("pc-photo-4k".into()).spawn(work) {
        // (It says so when the game may go on, or ends, which is heard as well.)
        Ok(_) => {
            drop(waits.recv_timeout(pace.waits));
            bare::GOES_ON.store(true, Release);
        }
        Err(e) => {
            tracing::warn!("photo in pieces: {e}");
            UNDER_WAY.store(false, Release);
        }
    }
}

/// Waits until the engine draws as the player has it again, and its light is there if it made its pictures anew since there were so many `resets`.
fn comes_back(renderer: &dyn Renderer, pace: &Pace, resets: u32) {
    let begun = Instant::now();
    let (mut seen, mut since, mut told) = (resets, None::<Instant>, false);
    loop {
        let is = renderer.stands();
        if is.resets != seen {
            (seen, since) = (is.resets, Some(Instant::now()));
        }
        if is.as_wished && since.is_none_or(|since| since.elapsed() >= pace.light[0]) {
            break;
        }
        if begun.elapsed() > Duration::from_secs(60) {
            tracing::error!("photo in pieces: the engine does not draw as the player has it after {} s: {is:?}", begun.elapsed().as_secs());
            return;
        }
        if !std::mem::replace(&mut told, true) {
            panels::goes_on("4K photo: putting your settings back, a moment");
        }
        std::thread::sleep(pace.again / 5);
    }
    tracing::info!("photo in pieces: the engine draws as the player has it again, {:.1} s after the photo", begun.elapsed().as_secs_f32());
}

/// What a photo has come to, whatever becomes of it, and what has to last until the engine draws as the player has it again.
#[derive(Default)]
struct SoFar {
    taken: Option<Taken>,
    eye: Option<exposure::Steady>,
    /// How bright the ordinary one is.
    bright: f32,
}

fn make(path: &Path, parts: Parts, pace: &Pace, goes_on: &SyncSender<()>, renderer: &dyn Renderer, so_far: &mut SoFar) -> Result<PathBuf, String> {
    room_for_it()?;
    let done = pieces_of(parts, pace, goes_on, renderer, so_far);
    let _ = goes_on.try_send(());
    let taken = done?;
    if let Some(folder) = raw_folder(path)
        && let Err(e) = keep(taken, &folder)
    {
        tracing::warn!("photo in pieces: {}: {e}", folder.display());
    }
    panels::goes_on("4K photo: putting the pieces together");
    let sharp = sharpness(set("PHOTO4K_SHARPEN").as_deref());
    let (fits, joined) = pieces::join(taken, sharp);
    for f in &fits {
        tracing::info!(piece = ?f.at, alike = f.alike, roughly = ?f.roughly, off = ?f.off, quarters = ?f.quarters, light = f.light, other = f.other, left = f.left, "photo in pieces: fits");
    }
    let Joined { picture, dense, enlarged, laid_over } = joined?;
    tracing::info!(size = ?picture.size, dense, enlarged, laid_over, sharp, "photo in pieces: joined");
    let large = name(path, picture.size);
    let file = pictures::png(picture.size.map(|n| n as u32), &picture.texels);
    // (Whole or not at all.)
    let half = large.with_extension("part");
    std::fs::write(&half, file).and_then(|()| std::fs::rename(&half, &large)).map_err(|e| {
        let _ = std::fs::remove_file(&half);
        format!("{}: {e}", large.display())
    })?;
    Ok(large)
}

/// The game's picture is sharpened on the screen; its own upscaler's is not, so the photo is.
fn sharpness(set: Option<&str>) -> f32 {
    set.and_then(|s| s.trim().parse().ok()).filter(|s: &f32| (0.0..=1.0).contains(s)).unwrap_or(0.5)
}

fn name(path: &Path, [w, h]: [usize; 2]) -> PathBuf {
    let of = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(if h == 2160 { format!("{of} 4K.png") } else { format!("{of} {w}x{h}.png") })
}

/// It takes about 300 MB for some seconds.
fn room_for_it() -> Result<(), String> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: plain numbers, filled in by a plain question.
    let left = unsafe {
        let mut all = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..std::mem::zeroed() };
        (GlobalMemoryStatusEx(&mut all) != 0).then_some(all.ullAvailPhys.min(all.ullAvailPageFile))
    };
    match left {
        Some(left) if left < 800 << 20 => Err(format!("the PC has only {} MB of memory left", left >> 20)),
        _ => Ok(()),
    }
}

/// Asks for something that comes with the next frames. After a while without it the game goes on, in case that is what holds it up.
fn patiently<T>(pace: &Pace, goes_on: &SyncSender<()>, ask: impl Fn(Duration) -> Result<T, String>) -> Result<T, String> {
    ask(pace.stalls).or_else(|_| {
        tracing::info!("photo in pieces: nothing came for {} ms, the game goes on", pace.stalls.as_millis());
        let _ = goes_on.try_send(());
        ask(NOTHING)
    })
}

fn picture(of: bare::Look) -> Picture {
    Picture { size: of.size.map(|n| n as usize), texels: of.texels }
}

fn picture_of(of: &bare::Look) -> Picture {
    Picture { size: of.size.map(|n| n as usize), texels: of.texels.clone() }
}

/// Takes all of them. The camera is the game's again when it comes back, but not the engine's eye.
fn pieces_of<'a>(parts: Parts, pace: &Pace, goes_on: &SyncSender<()>, renderer: &dyn Renderer, so_far: &'a mut SoFar) -> Result<&'a Taken, String> {
    let since = Instant::now();
    let next = |from: u64, interface: bool| patiently(pace, goes_on, |time| bare::next(from, interface, time));
    // (The ordinary photo is of this one or an earlier one: it was asked for before.)
    let seen = next(bare::so_far() + 1, true)?;
    let held = photo_view::hold().ok_or("the camera is not to be had")?;
    let whole = patiently(pace, goes_on, |time| held.whole(time).ok_or_else(|| "the game hands over no view".into()))?;
    tracing::info!(view = ?whole.view, shape = whole.shape, by = ?whole.made_by, size = ?seen.size, covered = seen.covered, "photo in pieces: the whole");
    if !whole.photo_mode {
        return Err("this is not Photo Mode's camera".into());
    }
    // (Before anything is changed or kept: what is kept of those that fail is for finding out why.)
    wet::tell("before it");
    // (Why the engine is left as it is, with no reset; none: it draws every pixel.)
    let as_it_is = renderer.wet().or_else(|| renderer.kept().then_some("the player wants it so")).map(String::from);
    // (Taken while the camera is watched.)
    let seen = next(bare::so_far() + BEGUN, true)?;
    let bare = if seen.covered { Some(next(seen.frame + 1, false)?) } else { None };
    let window = seen.size;
    // (With too little memory for every pixel it is made as in the rain, which takes no more than the game has.)
    let as_it_is = as_it_is.or_else(|| Whole::lacks(renderer, window));
    let shape = f64::from(whole.shape);
    let of_window = f64::from(window[0]) / f64::from(window[1].max(1));
    if !((shape / of_window - 1.0).abs() < 0.005) {
        return Err(format!("the picture is not as wide as the window: {shape:.3} and {of_window:.3}"));
    }
    let parts = match parts {
        Parts::So(parts) => parts,
        Parts::Enough if as_it_is.is_some() => IN_THE_WET,
        Parts::Enough => pieces::enough(&whole.view, shape, window.map(|n| n as usize))?,
    };
    let all = pieces::order(parts);
    let views = all.iter().map(|&at| pieces::view_of(&whole.view, shape, at, parts)).collect::<Result<Vec<View>, String>>()?;
    // (With all that lies over the ordinary one: its light is the photo's.)
    let before = bare.as_ref().unwrap_or(&seen);
    so_far.bright = bright(before);
    let whole_one = Taken { view: whole.view, shape, parts, whole: picture_of(&seen), bare: bare.as_ref().map(picture_of), drawn: None, pieces: Vec::new() };
    let taken = so_far.taken.insert(whole_one);
    so_far.eye = exposure::hold();
    let full = if as_it_is.is_none() { Some(Whole::new(renderer)?) } else { None };
    panels::goes_on(&format!("4K photo: getting ready, hold still (about {} minutes in all)", minutes(all.len())));
    let mut resets = match &as_it_is {
        None => drawn_whole(renderer, &held, pace, goes_on, &next, before, &mut taken.drawn)?,
        Some(what) => {
            tracing::info!(what, parts, "photo in pieces: the engine draws on as the player has it, without a reset");
            // (In the dry the reset takes longer than that. The game goes on meanwhile.)
            let _ = goes_on.try_send(());
            std::thread::sleep(pace.said.saturating_sub(since.elapsed()));
            renderer.stands().resets
        }
    };
    let plain = Bare::new();
    let begun = Instant::now();
    let limit = pace.for_all(all.len());
    let mut anew = 0;
    while taken.pieces.len() < all.len() {
        let i = taken.pieces.len();
        let (at, view) = (all[i], views[i]);
        panels::goes_on(&format!("4K photo: piece {} of {}, hold still", i + 1, all.len()));
        held.turn(view);
        let turned = |time| held.turned(BEGUN, time).then_some(()).ok_or_else(|| held.moved().unwrap_or_else(|| "the game begins no more frames".into()));
        patiently(pace, goes_on, turned)?;
        let (look, changed, took) = settled(&held, pace, &next)?;
        if look.size != window {
            return Err("the window has another size now".into());
        }
        let stands = renderer.stands();
        if as_it_is.is_none() && !draws_all(&stands, window) {
            return Err(format!("the game stopped drawing every pixel: {stands:?}"));
        }
        if stands.resets != resets {
            // Its light began anew meanwhile: that one again, once it is there.
            anew += 1;
            if anew > 2 {
                return Err("the game makes its pictures anew again and again".into());
            }
            tracing::info!(piece = ?at, resets = stands.resets, "photo in pieces: the engine made its pictures anew, once more");
            resets = stands.resets;
            std::thread::sleep(pace.light[0]);
            continue;
        }
        tracing::info!(piece = ?at, view = ?view, frame = look.frame, took_ms = took.as_millis() as u64, changed = ?changed, eye = exposure::sight().map(|s| s.shown[0]), "photo in pieces: one");
        taken.pieces.push(Piece { at, view, picture: picture(look) });
        if i + 1 < all.len() && begun.elapsed() > limit {
            return Err(format!("only {} of {} pieces in {} s", i + 1, all.len(), limit.as_secs()));
        }
    }
    let dense = pieces::density(&whole.view, shape, parts, window.map(|n| n as usize)).unwrap_or(0.0);
    let how = if as_it_is.is_none() { "the engine drew every pixel itself, with no upscaler but its own at full size" } else { "drawn as the player has it, with his upscaler" };
    tracing::info!(resets, anew, how, "photo in pieces: all {} of them at {}x{}; {dense:.2} for one of the photo at the least", all.len(), window[0], window[1]);
    drop(plain);
    if as_it_is.is_some() {
        // (The first one was taken at once, and a launcher may still have had its own "Photo saved" in it: the pieces under that would not fit. In the dry
        // it is taken once more after the reset, when that is long gone.)
        panels::goes_on("4K photo: the whole view once more, hold still");
        match whole_again(&held, pace, goes_on, &next, whole.view, window) {
            Ok(drawn) => taken.drawn = Some(drawn),
            Err(why) => tracing::warn!("photo in pieces: the whole view once more: {why}; the first one has to do"),
        }
    }
    drop(held);
    drop(full);
    Ok(taken)
}

/// The whole view as it is drawn now.
fn whole_again(
    held: &Held,
    pace: &Pace,
    goes_on: &SyncSender<()>,
    next: &impl Fn(u64, bool) -> Result<bare::Look, String>,
    view: View,
    window: [u32; 2],
) -> Result<Picture, String> {
    held.turn(view);
    patiently(pace, goes_on, |time| held.turned(BEGUN, time).then_some(()).ok_or_else(|| held.moved().unwrap_or_else(|| "the game begins no more frames".into())))?;
    let (look, changed, took) = settled(held, pace, next)?;
    if look.size != window {
        return Err("the window has another size now".into());
    }
    tracing::info!(frame = look.frame, took_ms = took.as_millis() as u64, ?changed, "photo in pieces: the whole view once more");
    Ok(picture(look))
}

/// How long it takes with so many pieces, about: some 5 to 6 s for each, as in the game, and what comes before and after.
fn minutes(pieces: usize) -> usize {
    (pieces * 6 + 45).div_ceil(60)
}

/// Whether what the window shows was drawn pixel by pixel.
fn draws_all(stands: &Stands, window: [u32; 2]) -> bool {
    stands.as_wished && stands.own && stands.drawn == Some(window)
}

/// How much brighter or darker the parts of the picture may be on the average (of 255) for its light to be what it was: soon, and when time is up. In a
/// dark one all of it is hardly more than that: there it is a part of how bright it was. (Good ones were 0.03 to 0.05 of it off by day, one 0.25.)
const LIGHT_AGAIN: [f32; 2] = [6.0, 24.0];
const OF_IT: [f32; 2] = [0.15, 0.35];

fn light_again(bright: f32) -> [f32; 2] {
    std::array::from_fn(|i| (OF_IT[i] * bright).clamp(1.0, LIGHT_AGAIN[i]))
}

/// How bright the parts of a picture are on the average, of 255: so far a black one is from it.
fn bright(of: &bare::Look) -> f32 {
    change(&bare::Look { frame: 0, size: of.size, texels: vec![0; of.texels.len()], covered: false }, of).light[0]
}
/// Between two looks a second apart it changes less than this then.
const LIGHT_STANDS: f32 = 1.0;

/// Waits until the engine draws every pixel, and then until its picture is what it was `before`: with the reset it forgot how bright it is here, and all
/// that it smooths over many frames. How many resets there were by then; `drawn` is the whole view, drawn so, also if it was not right when time was up.
fn drawn_whole(
    renderer: &dyn Renderer,
    held: &Held,
    pace: &Pace,
    goes_on: &SyncSender<()>,
    next: &impl Fn(u64, bool) -> Result<bare::Look, String>,
    before: &bare::Look,
    drawn: &mut Option<Picture>,
) -> Result<u32, String> {
    let (was, again) = (bright(before), light_again(bright(before)));
    let still = || held.moved().map_or(Ok(()), Err);
    let asked = Instant::now();
    let mut goes = false;
    while !draws_all(&renderer.stands(), before.size) {
        still()?;
        // (The game's own thread may be what makes the change, and it waits for us.)
        if !goes && asked.elapsed() > pace.switches / 3 {
            goes = true;
            tracing::info!("photo in pieces: no change of the drawing size yet, the game goes on");
            let _ = goes_on.try_send(());
        }
        if asked.elapsed() > pace.switches {
            return Err(format!("the game does not draw every pixel after {} s ({:?})", pace.switches.as_secs(), renderer.stands()));
        }
        std::thread::sleep(pace.again / 10);
    }
    let (mut since, mut first) = (Instant::now(), bare::so_far());
    let mut resets = renderer.stands().resets;
    tracing::info!(took_ms = asked.elapsed().as_millis() as u64, stands = ?renderer.stands(), "photo in pieces: the engine draws every pixel");
    wet::tell("after the reset");
    let mut last: Option<bare::Look> = None;
    let mut looks = Vec::new();
    loop {
        std::thread::sleep(2 * pace.again);
        still()?;
        let now = next(bare::so_far() + SHOWN, false)?;
        if now.size != before.size {
            return Err("the window has another size now".into());
        }
        // (The settings may take one more than the size does.)
        let is = renderer.stands();
        if is.resets != resets {
            if asked.elapsed() > pace.switches + 2 * pace.light[1] {
                return Err("the game makes its pictures anew again and again".into());
            }
            tracing::info!(resets = is.resets, "photo in pieces: the engine made its pictures anew once more");
            (since, first, resets, last) = (Instant::now(), bare::so_far(), is.resets, None);
            continue;
        }
        let missing = renderer.missing();
        let (stands, off) = (last.as_ref().map(|last| change(last, &now).light[0]), change(before, &now).light[0]);
        looks.push((stands, off, missing));
        tracing::info!(?stands, off, bright = bright(&now), was, missing, eye = ?exposure::sight(), "photo in pieces: the light so far");
        let (long, frames) = (since.elapsed(), now.frame.saturating_sub(first));
        let ripe = long >= pace.light[0] && frames >= pace.frames && missing == 0 && stands.is_some_and(|by| by <= LIGHT_STANDS);
        let up = long >= pace.light[1];
        if ripe && off <= again[0] || up {
            let now = drawn.insert(picture(now));
            let alike = pieces::alike_at(&picture_of(before), now);
            tracing::info!(took_ms = long.as_millis() as u64, frames, ?looks, ?alike, "photo in pieces: the light after the change");
            if !draws_all(&is, before.size) {
                return Err(format!("the game stopped drawing every pixel: {is:?}"));
            }
            if !(off <= again[1]) {
                return Err(format!("the light did not come back within {} s ({off:.0} of 255 off, it was {was:.0} bright)", long.as_secs()));
            }
            if missing > 0 {
                return Err(format!("the game still prepares {missing} of its programs"));
            }
            if alike.is_some_and(|how| how < 0.5) {
                return Err("the scene looks different at full size".into());
            }
            return Ok(resets);
        }
        last = Some(now);
    }
}

/// How much a picture changed from one look to the next: its light (of 255) and how much finer it is drawn (a part of what it was), each on the average
/// of all parts of it and in the part where that is most.
#[derive(Clone, Copy, Debug)]
struct Change {
    light: [f32; 2],
    finer: [f32; 2],
}

/// Below that it stands still.
const LIGHT: [f32; 2] = [0.4, 3.0];
const FINER: [f32; 2] = [0.01, 0.08];

impl Change {
    fn is_none(&self) -> bool {
        // (What is no number is not still.)
        self.light[0] <= LIGHT[0] && self.light[1] <= LIGHT[1] && self.finer[0] <= FINER[0] && self.finer[1] <= FINER[1]
    }
}

/// The picture once it does not change any more: the light follows what is seen, textures come from the disk, and what is seen is drawn finer with every
/// frame.
fn settled(held: &Held, pace: &Pace, next: &impl Fn(u64, bool) -> Result<bare::Look, String>) -> Result<(bare::Look, Change, Duration), String> {
    let since = Instant::now();
    let still = || held.moved().map_or(Ok(()), Err);
    let first = bare::so_far() + SHOWN;
    std::thread::sleep(pace.settles);
    let mut before = next(first, false)?;
    let mut looks = Vec::new();
    loop {
        still()?;
        std::thread::sleep(pace.again);
        let now = next(bare::so_far() + 1, false)?;
        still()?;
        let changed = change(&before, &now);
        looks.push(changed);
        let done = changed.is_none();
        if done || since.elapsed() >= pace.piece {
            tracing::info!(?looks, done, cuts = held.cuts(), "photo in pieces: looked at");
            return Ok((now, changed, since.elapsed()));
        }
        before = now;
    }
}

/// How much two pictures differ, in parts of 32 by 32 texels.
fn change(a: &bare::Look, b: &bare::Look) -> Change {
    const LONG: usize = 32;
    if a.size != b.size {
        return Change { light: [f32::INFINITY; 2], finer: [f32::INFINITY; 2] };
    }
    let [w, h] = a.size.map(|n| n as usize);
    let across = w.div_ceil(LONG);
    // Of each part: how much lighter each colour is, how many texels, and how far each texel of the one and of the other is from the one beside it.
    let mut sums = vec![[0i64; 6]; across * h.div_ceil(LONG)];
    let beside = |row: &[u8], x: usize| if x + 1 < w { (0..3).map(|c| i64::from(row[3 * x + c].abs_diff(row[3 * x + 3 + c]))).sum() } else { 0 };
    for (y, (p, q)) in a.texels.chunks_exact(3 * w).zip(b.texels.chunks_exact(3 * w)).enumerate() {
        for x in 0..w {
            let sum = &mut sums[y / LONG * across + x / LONG];
            (0..3).for_each(|c| sum[c] += i64::from(q[3 * x + c]) - i64::from(p[3 * x + c]));
            sum[3] += 1;
            sum[4] += beside(p, x);
            sum[5] += beside(q, x);
        }
    }
    let light: Vec<f32> = sums.iter().map(|s| (0..3).map(|c| (s[c] as f32 / s[3].max(1) as f32).abs()).fold(0.0, f32::max)).collect();
    // (In an even part a little grain is no detail.)
    let finer = |before: i64, now: i64, n: i64| (now - before) as f32 / (before as f32 + 3.0 * n.max(1) as f32);
    let all = sums.iter().fold([0; 3], |all, s| [all[0] + s[4], all[1] + s[5], all[2] + s[3]]);
    let most = sums.iter().map(|s| finer(s[4], s[5], s[3])).fold(0.0, f32::max);
    Change { light: [light.iter().sum::<f32>() / light.len().max(1) as f32, light.iter().copied().fold(0.0, f32::max)], finer: [finer(all[0], all[1], all[2]), most] }
}

// ---- What is kept of the first ones ------------------------------------------------------------------------------------------------------

/// Where what this photo is made of goes, if it is one of the first `PHOTO4K_RAW`.
fn raw_folder(photo: &Path) -> Option<PathBuf> {
    let (most, all) = kept_in("photo-4k")?;
    let there = std::fs::read_dir(&all).map_or(0, |all| all.flatten().count());
    (there < most).then(|| all.join(photo.file_stem().unwrap_or_default()))
}

/// How many the player wants kept, and that folder: in `PHOTO4K_KEEP_DIR`, or beside the log.
fn kept_in(name: &str) -> Option<(usize, PathBuf)> {
    let most: usize = set("PHOTO4K_RAW")?.trim().parse().ok()?;
    let log = crate::log::file()?;
    let folder = std::env::var_os("PHOTO4K_KEEP_DIR").filter(|of| !of.is_empty()).map_or_else(|| log.parent().map(PathBuf::from), |of| Some(PathBuf::from(of)))?;
    Some((most, folder.join(name)))
}

/// Where what there was of those that came to nothing goes.
fn failed_ones() -> Option<PathBuf> {
    kept_in("photo-4k-failed").filter(|(most, _)| *most > 0).map(|(_, all)| all)
}

/// There are so many of them; an older one makes room for the next.
const FAILED: usize = 3;

fn keep_failed(of: &Taken, why: &str, all: &Path, photo: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(all)?;
    // (Their names begin with when they were taken.)
    let mut there: Vec<PathBuf> = std::fs::read_dir(all)?.flatten().map(|e| e.path()).filter(|p| p.join(WHY).is_file()).collect();
    there.sort();
    let too_many = (there.len() + 1).saturating_sub(FAILED);
    there[..too_many].iter().for_each(|old| forget(old));
    let folder = all.join(photo.file_stem().unwrap_or_default());
    // (Half of one would never make room.)
    keep(of, &folder).and_then(|()| std::fs::write(folder.join(WHY), why)).inspect_err(|_| forget(&folder))
}

/// Removes what [`keep_failed`] wrote, and the folder if there is nothing else in it.
fn forget(folder: &Path) {
    let ours = |name: &str| [WHOLE, BARE, DRAWN, VIEWS, WHY].contains(&name) || name.starts_with("piece-") && name.ends_with(".ppm");
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if file.file_name().to_str().is_some_and(ours) {
            let _ = std::fs::remove_file(file.path());
        }
    }
    let _ = std::fs::remove_dir(folder);
}

const WHOLE: &str = "whole.ppm";
const BARE: &str = "whole-without-interface.ppm";
const DRAWN: &str = "whole-every-pixel.ppm";
const VIEWS: &str = "views.txt";
const WHY: &str = "why.txt";

fn numbers(view: &View) -> String {
    let all = [&view.right[..], &view.ahead, &view.above, &[view.angle]].concat();
    all.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(" ")
}

/// The pictures as they came, and the views they were drawn from.
fn keep(of: &Taken, folder: &Path) -> std::io::Result<()> {
    let write = |name: &str, p: &Picture| {
        let head = format!("P6\n{} {}\n255\n", p.size[0], p.size[1]);
        std::fs::write(folder.join(name), [head.as_bytes(), &p.texels].concat())
    };
    std::fs::create_dir_all(folder)?;
    write(WHOLE, &of.whole)?;
    if let Some(bare) = &of.bare {
        write(BARE, bare)?;
    }
    if let Some(drawn) = &of.drawn {
        write(DRAWN, drawn)?;
    }
    let mut views = format!("{} {:?} {}\n", of.parts, of.shape, numbers(&of.view));
    for piece in &of.pieces {
        let [x, y] = piece.at;
        write(&format!("piece-{x}-{y}.ppm"), &piece.picture)?;
        views += &format!("{x} {y} {}\n", numbers(&piece.view));
    }
    std::fs::write(folder.join(VIEWS), views)
}

#[cfg(test)]
#[path = "photo_4k_tests.rs"]
mod tests;
