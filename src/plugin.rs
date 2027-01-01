//! How it begins: loaded by ViceHook, it looks whether this is the game it knows, and puts its functions before the game's.
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::*;

use crate::{engine, hooks, log, player, render};

const STAMP: u32 = 1_794_606_036;
const LENGTH: u32 = 0x0B06_D000;
/// The game's call for a screenshot, `(user, *result)`: Photo Studio's save, from one place only (+0x223c9d9).
const SCREENSHOT: usize = 0x55D_E988;
static ENGINES_SCREENSHOT: AtomicUsize = AtomicUsize::new(0);

extern "system" fn screenshot(user: usize, result: usize) -> i32 {
    // SAFETY: what was at this place before, with what the caller gave.
    let before: extern "system" fn(usize, usize) -> i32 = unsafe { std::mem::transmute(ENGINES_SCREENSHOT.load(Acquire)) };
    // (The launcher's own photo first, and in any case.)
    let said = before(user, result);
    tracing::info!("Photo Studio saves, the launcher says {said:#x}");
    if said >= 0 {
        let _ = std::panic::catch_unwind(|| match folder() {
            Ok(folder) => player::photo_4k::take(&folder.join(format!("{}.png", log::now("-")))),
            Err(why) => tracing::warn!("no 4K photo: {why}"),
        });
    }
    said
}

/// `Pictures\Grand Theft Auto VI`, wherever Windows has the pictures.
fn folder() -> Result<PathBuf, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath};
    let mut raw = std::ptr::null_mut();
    // SAFETY: a question; the answer is copied and given back.
    let pictures = unsafe {
        let said = SHGetKnownFolderPath(&FOLDERID_Pictures, 0, std::ptr::null_mut(), &mut raw);
        let of = (said >= 0 && !raw.is_null()).then(|| PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(raw, (0..).take_while(|&i| *raw.add(i) != 0).count()))));
        CoTaskMemFree(raw as *const c_void);
        of
    };
    let folder = pictures.ok_or("Windows does not say where the pictures are")?.join("Grand Theft Auto VI");
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(folder)
}

/// A program or library in memory, all of it that can be read.
unsafe fn has(image: usize, text: &[u8]) -> bool {
    use windows_sys::Win32::System::Memory::*;
    // SAFETY: a mapped image's header; then only pages that Windows says can be read.
    unsafe {
        let head = image + ((image + 0x3C) as *const u32).read_unaligned() as usize;
        let end = image + ((head + 0x50) as *const u32).read_unaligned() as usize;
        let mut at = image;
        while at < end {
            let mut of: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            if VirtualQuery(at as *const c_void, &mut of, size_of::<MEMORY_BASIC_INFORMATION>()) == 0 {
                break;
            }
            let next = of.BaseAddress as usize + of.RegionSize;
            // (Texts are in pages that are only read.)
            if of.State == MEM_COMMIT && of.Protect == PAGE_READONLY {
                let bytes = std::slice::from_raw_parts(at as *const u8, next.min(end) - at);
                if bytes.windows(text.len()).any(|w| w[0] == text[0] && w == text) {
                    return true;
                }
            }
            at = next;
        }
        false
    }
}

/// Why this is left to the launcher; none: it does not make such photos.
fn launchers_own() -> Option<&'static str> {
    if std::env::var("PHOTO4K_FORCE").is_ok_and(|v| v.trim() == "1") {
        return None;
    }
    let off = std::env::var("LARP_PHOTO_PIECES").is_ok_and(|v| ["0", "off", "no", "false"].contains(&v.trim().to_ascii_lowercase().as_str()));
    // SAFETY: questions about what is loaded; images that stay loaded.
    unsafe {
        let native = GetModuleHandleW(windows_sys::w!("tequila_native.dll"));
        if !off && !native.is_null() && has(native as usize, b"4K photo saved") {
            return Some("this launcher makes 4K photos itself (LARP_PHOTO_PIECES=0 turns that off)");
        }
        let program = GetModuleHandleW(std::ptr::null());
        has(program as usize, b"photo-native.ini").then_some("this launcher draws a photo at full size itself (photo-native.ini), and the two would get in each other's way")
    }
}

/// A function of ViceHook's.
fn vicehooks(name: &std::ffi::CStr) -> Option<unsafe extern "system" fn() -> isize> {
    // SAFETY: questions about a library that stays loaded.
    unsafe {
        let of = GetModuleHandleW(windows_sys::w!("ViceHook.dll"));
        (!of.is_null()).then(|| GetProcAddress(of, name.as_ptr().cast())).flatten()
    }
}

/// The game runs its scripts: the launcher has long put its own functions in, and ours come before them.
static RUNS: AtomicBool = AtomicBool::new(false);
static WAIT: AtomicUsize = AtomicUsize::new(0);

/// All there is of a script: it says that scripts run, and then only waits, as ViceHook wants it.
extern "C" fn script() {
    RUNS.store(true, Release);
    // SAFETY: ViceHook's `scriptWait`, stored before the script was registered, on the script's own fiber.
    let wait: extern "C" fn(u32) = unsafe { std::mem::transmute(WAIT.load(Acquire)) };
    loop {
        wait(60_000);
    }
}

unsafe extern "C" {
    fn shell_names_vicehook() -> *const c_void;
}

/// Loaded before ViceHook: so long it is waited for. Once it knows the game it loads its own plugins; then it is our turn.
const WAITS: Duration = Duration::from_secs(600);
const IT_LOADS: Duration = Duration::from_secs(5);

fn register_later(module: usize) -> Option<()> {
    let since = Instant::now();
    tracing::info!("ViceHook is not there yet: waiting for it");
    while since.elapsed() < WAITS {
        std::thread::sleep(Duration::from_millis(500));
        let Some(ask) = vicehooks(c"getGameBase") else { continue };
        // SAFETY: ViceHook's, a plain question.
        let ask: extern "C" fn() -> usize = unsafe { std::mem::transmute(ask) };
        if ask() != 0 {
            std::thread::sleep(IT_LOADS);
            tracing::info!("loaded before ViceHook, which is there now");
            return register(module);
        }
    }
    None
}

fn register(module: usize) -> Option<()> {
    WAIT.store(vicehooks(c"scriptWait")? as usize, Release);
    // SAFETY: ViceHook's `scriptRegister(module, main)`, which plugins call from here.
    unsafe {
        let register: extern "C" fn(usize, extern "C" fn()) = std::mem::transmute(vicehooks(c"scriptRegister")?);
        register(module, script);
    }
    Some(())
}

fn begin() -> Result<(), String> {
    // SAFETY: a function of ViceHook's, which loaded us; then the header of the image it names.
    let base = unsafe {
        let ask = vicehooks(c"getGameBase").ok_or("ViceHook is not there, or too old")?;
        let ask: extern "C" fn() -> usize = std::mem::transmute(ask);
        let base = ask();
        if base == 0 {
            return Err("ViceHook does not know where the game is".into());
        }
        let head = base + ((base + 0x3C) as *const u32).read_unaligned() as usize;
        let [stamp, length] = [8, 0x50].map(|at| ((head + at) as *const u32).read_unaligned());
        if (stamp, length) != (STAMP, LENGTH) {
            return Err(format!("another build of the game ({stamp}, {length:#x}); this is for 1.0.2.1"));
        }
        base
    };
    if let Some(why) = launchers_own() {
        return Err(why.into());
    }
    // SAFETY: the build was compared, and each place is again. None is in effect before all are there.
    unsafe {
        render::upscaler::install(base)?;
        engine::install(base)?;
        hooks::before(base + SCREENSHOT, &hooks::hex("488bc4574883ec3048c740e8feffffff"), screenshot as *const () as usize, &ENGINES_SCREENSHOT, "the screenshot")?;
    }
    hooks::all_in().inspect_err(|_| hooks::all_out())
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: *mut c_void, reason: u32, _: *mut c_void) -> i32 {
    if reason == windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH {
        let module = module as usize;
        // (Stays for good: the game's threads may be inside our functions at any time. A reload of the plugins finds it as it is.)
        // SAFETY: our own library's names.
        let path = unsafe {
            let mut us = std::ptr::null_mut();
            GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN, DllMain as *const () as *const u16, &mut us);
            let mut name = [0u16; 1024];
            let n = GetModuleFileNameW(module as _, name.as_mut_ptr(), 1024) as usize;
            PathBuf::from(String::from_utf16_lossy(&name[..n]))
        };
        // (A reload of the plugins may bring a second copy of us under another name: one is enough.)
        let us = std::process::id().to_string();
        if std::env::var("PHOTO4K_LOADED").is_ok_and(|of| of == us) {
            return 1;
        }
        // SAFETY: Windows keeps the environment under a lock of its own.
        unsafe { std::env::set_var("PHOTO4K_LOADED", &us) };
        // SAFETY: an address.
        std::hint::black_box(unsafe { shell_names_vicehook() });
        let registered = register(module).is_some();
        std::thread::spawn(move || {
            log::begin(path.with_extension("log"));
            tracing::info!("Photo 4K {}, built for GTA VI 1.0.2.1", env!("CARGO_PKG_VERSION"));
            if !registered && register_later(module).is_none() {
                tracing::warn!("off: ViceHook is not there, or too old");
                return;
            }
            while !RUNS.load(Acquire) {
                std::thread::sleep(Duration::from_millis(500));
            }
            match std::panic::catch_unwind(begin) {
                Ok(Ok(())) => tracing::info!("ready: save in Photo Studio as ever"),
                Ok(Err(why)) => tracing::warn!("off: {why}"),
                Err(_) => tracing::error!("off: something broke"),
            }
        });
    }
    1
}
