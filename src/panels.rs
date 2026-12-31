//! What the player is told. Photo Studio stops the game's scripts, and ViceHook's messages were only seen once it was left (2026-12-31), so there is a
//! small window of our own over the game's: it takes no key, no click and no focus, stands on a thread of its own, and is not in the picture, which is
//! taken from what the game itself shows. One message at a time: a new one takes the old one's place.
use std::ptr::{null, null_mut};
use std::sync::{Mutex, Once, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// What goes on stands until the next message, but no longer than this if none comes.
const GOES_ON: Duration = Duration::from_secs(60);
const NOTICE: Duration = Duration::from_secs(10);

#[derive(Clone, PartialEq)]
struct Said {
    text: String,
    until: Instant,
}
static SAID: Mutex<Option<Said>> = Mutex::new(None);

fn say(text: &str, stands: Duration) {
    *SAID.lock().unwrap_or_else(PoisonError::into_inner) = Some(Said { text: text.into(), until: Instant::now() + stands });
    static ONCE: Once = Once::new();
    if !cfg!(test) {
        ONCE.call_once(|| {
            if let Err(e) = std::thread::Builder::new().name("photo4k-messages".into()).spawn(run) {
                tracing::warn!("no messages: {e}");
            }
        });
    }
}

/// What there is to say now.
fn now() -> Option<Said> {
    let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    if said.as_ref().is_some_and(|said| said.until <= Instant::now()) {
        *said = None;
    }
    said.clone()
}

/// Said while it goes on.
pub(crate) fn goes_on(text: &str) {
    tracing::info!("told: {text}");
    say(text, GOES_ON);
}

pub(crate) fn notice(title: &str, text: impl AsRef<str>) {
    tracing::info!("told: {title}: {}", text.as_ref());
    say(&format!("{title}: {}", text.as_ref()), NOTICE);
}

pub(crate) fn is_over() {}

/// The game's window, if it is the one in front. (Nothing here sends it a message: the game may be waiting for the photo.)
fn games() -> Option<RECT> {
    // SAFETY: questions about windows.
    unsafe {
        let front = GetForegroundWindow();
        let mut of = 0;
        GetWindowThreadProcessId(front, &mut of);
        let mut at = RECT::default();
        (!front.is_null() && of == GetCurrentProcessId() && GetWindowRect(front, &mut at) != 0 && at.right - at.left >= 320 && at.bottom - at.top >= 240).then_some(at)
    }
}

fn run() {
    let Some(window) = Window::new() else {
        tracing::warn!("no messages: Windows makes no window for them");
        return;
    };
    let mut shown: Option<(String, [i32; 4])> = None;
    loop {
        window.hears();
        let wanted = now().and_then(|said| games().map(|at| (said.text, [at.left, at.top, at.right, at.bottom])));
        if wanted != shown {
            match &wanted {
                Some((text, at)) => {
                    if !window.put(text, *at) {
                        tracing::warn!("a message is not shown");
                    }
                }
                None => window.hide(),
            }
            shown = wanted;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Texels of a message, blue, green, red and how solid, each already multiplied by that.
struct Drawn {
    size: [i32; 2],
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    texels: *mut u32,
}

impl Drop for Drawn {
    fn drop(&mut self) {
        // SAFETY: made in `draw`, used by nobody else.
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// A dark plate with light text, no wider than `most`; `high` is the height of its letters.
fn draw(text: &str, most: i32, high: i32) -> Option<Drawn> {
    const PLATE: [u32; 3] = [20, 18, 18];
    const SOLID: u32 = 215;
    let text: Vec<u16> = text.encode_utf16().collect();
    let (across, down) = (high, high * 6 / 10);
    let how = DT_CENTER | DT_WORDBREAK | DT_NOPREFIX;
    // SAFETY: drawing into a bitmap of our own; what is selected goes back before it is deleted.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let font = CreateFontW(-high, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, ANTIALIASED_QUALITY as _, 0, windows_sys::w!("Segoe UI"));
        let font_before = SelectObject(dc, font);
        let mut room = RECT { left: 0, top: 0, right: (most - 2 * across).max(1), bottom: 0 };
        DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut room, how | DT_CALCRECT);
        let size = [room.right + 2 * across, room.bottom + 2 * down];
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size[0], biHeight: -size[1], biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut texels = null_mut();
        let bitmap = CreateDIBSection(dc, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut texels, null_mut(), 0);
        if bitmap.is_null() || texels.is_null() {
            SelectObject(dc, font_before);
            DeleteObject(font);
            DeleteDC(dc);
            return None;
        }
        let before = SelectObject(dc, bitmap);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, 0x00FF_FFFF);
        let mut place = RECT { left: across, top: down, right: across + room.right, bottom: down + room.bottom };
        DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut place, how);
        GdiFlush();
        SelectObject(dc, font_before);
        DeleteObject(font);
        let drawn = Drawn { size, dc, bitmap, before, texels: texels.cast() };
        // (White on nothing so far: each texel says how much of it is letter.)
        for texel in std::slice::from_raw_parts_mut(drawn.texels, (size[0] * size[1]) as usize) {
            let letter = (*texel >> 8) & 0xFF;
            let solid = SOLID + (255 - SOLID) * letter / 255;
            let [b, g, r] = PLATE.map(|plate| plate * SOLID / 255 * (255 - letter) / 255 + letter * 245 / 255);
            *texel = solid << 24 | r << 16 | g << 8 | b;
        }
        Some(drawn)
    }
}

struct Window(HWND);

impl Window {
    fn new() -> Option<Window> {
        extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            // SAFETY: what Windows gave us.
            unsafe { DefWindowProcW(window, message, w, l) }
        }
        // SAFETY: a class and a window of our own, on the thread that keeps them.
        let window = unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let us = GetModuleHandleW(null());
            let name = windows_sys::w!("Photo4K message");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: us, lpszClassName: name, ..Default::default() });
            let more = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            CreateWindowExW(more, name, name, WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), us, null())
        };
        (!window.is_null()).then_some(Window(window))
    }

    fn hears(&self) {
        // SAFETY: this thread's messages.
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
    }

    /// In the middle, a little below the upper edge of `over`.
    fn put(&self, text: &str, over: [i32; 4]) -> bool {
        let (w, h) = (over[2] - over[0], over[3] - over[1]);
        let Some(drawn) = draw(text, w * 7 / 10, (h / 45).max(12)) else { return false };
        let at = POINT { x: over[0] + (w - drawn.size[0]) / 2, y: over[1] + h / 9 };
        let size = SIZE { cx: drawn.size[0], cy: drawn.size[1] };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        // SAFETY: our own window and bitmap.
        unsafe {
            let done = UpdateLayeredWindow(self.0, null_mut(), &at, &size, drawn.dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA) != 0;
            SetWindowPos(self.0, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            done
        }
    }

    fn hide(&self) {
        // SAFETY: our own window.
        unsafe { ShowWindow(self.0, SW_HIDE) };
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: our own window, on its thread.
        unsafe { DestroyWindow(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "Only the normal photo was saved: the ground is wet from the rain. Time stands still in here: leave Photo Studio, let it dry, then try again";

    #[test]
    fn a_message_is_a_plate_with_letters_and_a_long_one_takes_more_lines() {
        let short = draw("4K photo: piece 3 of 16, hold still", 1344, 24).unwrap();
        let long = draw(LONG, 700, 24).unwrap();
        assert!(short.size[0] < 1344 && long.size[0] <= 700, "{:?} {:?}", short.size, long.size);
        assert!(long.size[1] > short.size[1] * 3 / 2, "{:?} {:?}", short.size, long.size);
        for drawn in [&short, &long] {
            // SAFETY: as many as it has.
            let texels = unsafe { std::slice::from_raw_parts(drawn.texels, (drawn.size[0] * drawn.size[1]) as usize) };
            assert_eq!(texels[0] >> 24, 215, "the plate");
            let letters = texels.iter().filter(|t| *t >> 24 > 250).count();
            assert!(letters > 300 && letters < texels.len() / 3, "{letters} of {}", texels.len());
            assert!(texels.iter().all(|t| [16, 8, 0].iter().all(|by| t >> by & 0xFF <= t >> 24)), "no colour is more than how solid it is");
        }
    }

    #[test]
    fn the_window_shows_and_goes_and_takes_no_focus() {
        // SAFETY: questions about windows.
        unsafe {
            let front = GetForegroundWindow();
            let window = Window::new().expect("a window");
            assert!(window.put(LONG, [0, 0, 1920, 1080]));
            window.hears();
            assert_ne!(IsWindowVisible(window.0), 0);
            assert_ne!(GetForegroundWindow(), window.0);
            let mut at = RECT::default();
            GetWindowRect(window.0, &mut at);
            assert!(at.top == 120 && (at.left + at.right - 1920).abs() <= 1, "{} {} {}", at.left, at.top, at.right);
            window.hide();
            assert_eq!(IsWindowVisible(window.0), 0);
            let _ = front;
        }
    }

    #[test]
    fn the_newest_message_stands_and_then_goes() {
        say("one", Duration::from_secs(60));
        say("two", Duration::from_millis(30));
        assert!(now().is_none_or(|said| said.text != "one"));
        std::thread::sleep(Duration::from_millis(40));
        assert!(now().is_none_or(|said| said.text != "two"));
    }
}
