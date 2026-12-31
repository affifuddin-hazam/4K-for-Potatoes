//! What the window shows, in memory: with the game's interface over it or without. The picture is taken as the game hands it to the screen
//! (`shell/grab.h`), so anything a launcher or another mod draws into it is there too; ViceHook's messages have a window of their own and are not.
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A picture: red, green and blue, eight bits each, no room between the rows.
pub(crate) struct Look {
    pub(crate) frame: u64,
    pub(crate) size: [u32; 2],
    pub(crate) texels: Vec<u8>,
    /// Something of the engine's interface lies over it, or may.
    pub(crate) covered: bool,
}

/// The game goes on while the photo is taken: its menus are back, and have to be seen to be left out.
pub(crate) static GOES_ON: AtomicBool = AtomicBool::new(false);
/// So many pictures after the interface was asked to stay out it does, or cannot be made to.
const GONE: u64 = 12;

#[cfg(not(test))]
mod window {
    use std::ffi::{CStr, c_char};
    unsafe extern "C" {
        fn shell_open(why: *mut c_char, cap: i32) -> i32;
        fn shell_close();
        fn shell_is_stuck() -> i32;
        fn shell_hide(on: i32);
        fn shell_blanked() -> u32;
        fn shell_shown() -> u32;
        fn shell_ask();
        fn shell_state() -> i32;
        fn shell_why() -> *const c_char;
        fn shell_passed() -> *const c_char;
        fn shell_size(w: *mut u32, h: *mut u32);
        fn shell_read(to: *mut u8);
        fn shell_forget();
    }
    // SAFETY (all of them): our own library, which takes any order of calls from one thread at a time; the lock in `next` sees to that.
    pub(super) fn open() -> Result<(), String> {
        let mut why = [0u8; 128];
        match unsafe { shell_open(why.as_mut_ptr().cast(), 128) } {
            0 => Ok(()),
            _ => Err(CStr::from_bytes_until_nul(&why).unwrap_or_default().to_string_lossy().into_owned()),
        }
    }
    pub(super) fn close() -> bool {
        unsafe { shell_close() };
        unsafe { shell_is_stuck() == 0 }
    }
    pub(super) fn hide(on: bool) {
        unsafe { shell_hide(on.into()) }
    }
    pub(super) fn blanked() -> u32 {
        unsafe { shell_blanked() }
    }
    pub(super) fn shown() -> u64 {
        u64::from(unsafe { shell_shown() })
    }
    pub(super) fn ask() {
        unsafe { shell_ask() }
    }
    pub(super) fn forget() {
        unsafe { shell_forget() }
    }
    pub(super) fn passed() -> String {
        unsafe { CStr::from_ptr(shell_passed()) }.to_string_lossy().into_owned()
    }
    pub(super) fn is_there() -> bool {
        unsafe { shell_state() != 0 }
    }
    pub(super) fn got() -> Option<Result<([u32; 2], Vec<u8>), String>> {
        match unsafe { shell_state() } {
            0 => None,
            1 => {
                let (mut w, mut h) = (0, 0);
                unsafe { shell_size(&mut w, &mut h) };
                let mut texels = vec![0; 3 * w as usize * h as usize];
                unsafe { shell_read(texels.as_mut_ptr()) };
                Some(Ok(([w, h], texels)))
            }
            _ => Some(Err(unsafe { CStr::from_ptr(shell_why()) }.to_string_lossy().into_owned())),
        }
    }
}

/// The window's pictures can be had as long as this lives.
pub(crate) struct Open(());

#[cfg(not(test))]
impl Open {
    pub(crate) fn new() -> Result<Open, String> {
        window::open().map(|()| Open(())).map_err(|why| format!("the window's picture cannot be read: {why}"))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        #[cfg(not(test))]
        {
            window::hide(false);
            HIDDEN.store(false, Release);
            if !window::close() {
                tracing::warn!("something put its hooks over ours: they stay, and do nothing");
            }
        }
    }
}

/// The player sees the game's menus again.
pub(crate) fn shows_all_again() {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    if HIDDEN.swap(false, AcqRel) {
        window::hide(false);
    }
}

static HIDDEN: AtomicBool = AtomicBool::new(false);
static ONE: Mutex<()> = Mutex::new(());

/// How many pictures the window has shown.
pub(crate) fn so_far() -> u64 {
    window::shown()
}

/// The next picture that is frame `from` or a later one, with the engine's interface or without. Waits for it, `time` at the most.
pub(crate) fn next(from: u64, interface: bool, time: Duration) -> Result<Look, String> {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let until = Instant::now() + time;
    let mut from = from;
    let hide = !interface;
    if HIDDEN.swap(hide, AcqRel) != hide {
        window::hide(hide);
        from = from.max(window::shown() + GONE);
    }
    let late = || format!("the window showed nothing new for {} s ({})", time.as_secs(), window::passed());
    let wait = |there: &dyn Fn() -> bool| {
        while !there() {
            if Instant::now() > until {
                return Err(late());
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        Ok(())
    };
    wait(&|| window::shown() >= from)?;
    let blanked = window::blanked();
    let before = window::shown();
    // (Each picture shown empties one view: none for some of them means that it is not kept out here.)
    if hide && GOES_ON.load(Acquire) {
        wait(&|| window::shown() >= before + 4)?;
        if window::blanked() == blanked {
            return Err("the game's menus cannot be kept out of the picture with this launcher".into());
        }
    }
    window::ask();
    let mut got = None;
    let waited = wait(&|| window::shown() > before && window::is_there());
    if waited.is_ok() {
        got = window::got();
    }
    let frame = window::shown();
    window::forget();
    waited?;
    let (size, texels) = got.ok_or_else(late)??;
    Ok(Look { frame, size, texels, covered: interface })
}

#[cfg(test)]
pub(crate) use tests::window;

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Mutex;

    /// (The window is the whole program's.)
    pub(crate) static ONE: Mutex<()> = Mutex::new(());

    pub(crate) struct Shown {
        frames: u64,
        wanted: bool,
        hidden: bool,
        blanked: u32,
        got: Option<([u32; 2], Vec<u8>)>,
        pub(crate) cannot_hide: bool,
    }
    pub(crate) static WINDOW: Mutex<Shown> = Mutex::new(Shown { frames: 0, wanted: false, hidden: false, blanked: 0, got: None, cannot_hide: false });

    /// The window shows one more: `picture` says its size, its texels and whether something lies over it, with the interface or without.
    pub(crate) fn shows(picture: impl FnOnce(bool) -> ([usize; 2], Vec<u8>, bool)) {
        let (wanted, hidden) = {
            let w = WINDOW.lock().unwrap();
            (w.wanted && w.got.is_none(), w.hidden)
        };
        let made = wanted.then(|| picture(!hidden));
        let mut w = WINDOW.lock().unwrap();
        w.frames += 1;
        w.blanked += u32::from(w.hidden && !w.cannot_hide);
        if let Some((size, texels, _)) = made {
            w.got = Some((size.map(|n| n as u32), texels));
        }
    }

    /// In place of the library's.
    pub(crate) mod window {
        use super::WINDOW;
        pub(crate) fn hide(on: bool) {
            let mut w = WINDOW.lock().unwrap();
            (w.hidden, w.blanked) = (on, 0);
        }
        pub(crate) fn blanked() -> u32 {
            WINDOW.lock().unwrap().blanked
        }
        pub(crate) fn shown() -> u64 {
            WINDOW.lock().unwrap().frames
        }
        pub(crate) fn ask() {
            let mut w = WINDOW.lock().unwrap();
            (w.wanted, w.got) = (true, None);
        }
        pub(crate) fn forget() {
            let mut w = WINDOW.lock().unwrap();
            (w.wanted, w.got) = (false, None);
        }
        pub(crate) fn passed() -> String {
            String::new()
        }
        pub(crate) fn is_there() -> bool {
            WINDOW.lock().unwrap().got.is_some()
        }
        pub(crate) fn got() -> Option<Result<([u32; 2], Vec<u8>), String>> {
            WINDOW.lock().unwrap().got.take().map(Ok)
        }
    }
}
