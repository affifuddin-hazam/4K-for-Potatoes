//! What it did, in `Photo4K.log` beside the plugin; anew with every start.
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static FILE: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn file() -> Option<&'static Path> {
    FILE.get().map(PathBuf::as_path)
}

/// A setting of the player's: the environment's (`PHOTO4K_KEEP_DLSS`), or a line of `Photo4K.ini` beside the plugin (`keep_dlss = 1`), read anew each time.
pub(crate) fn set(name: &str) -> Option<String> {
    std::env::var(name).ok().or_else(|| line_of(&std::fs::read_to_string(file()?.with_extension("ini")).ok()?, name))
}

fn line_of(ini: &str, name: &str) -> Option<String> {
    let name = name.trim_start_matches("PHOTO4K_");
    ini.trim_start_matches('\u{feff}').lines().filter(|line| !line.trim_start().starts_with([';', '#'])).find_map(|line| {
        let (of, value) = line.split_once('=')?;
        of.trim().eq_ignore_ascii_case(name).then(|| value.split(';').next().unwrap_or_default().trim().to_owned()).filter(|value| !value.is_empty())
    })
}

#[test]
fn a_setting_is_a_line_of_the_file() {
    let ini = "\u{feff}[photo]\r\n; keep_dlss = 0\r\nKeep_DLSS = 1 ; as in the rain\r\npieces=\r\n";
    assert_eq!(line_of(ini, "PHOTO4K_KEEP_DLSS").as_deref(), Some("1"));
    assert_eq!((line_of(ini, "PHOTO4K_PIECES"), line_of("", "PHOTO4K_SHARPEN")), (None, None));
}

/// The time here, for a file's name or a line.
pub(crate) fn now(between: &str) -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: plain numbers, filled in by a plain question.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02}_{:02}{between}{:02}{between}{:02}{between}{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}

struct Log(Mutex<std::fs::File>);

impl tracing::Subscriber for Log {
    fn enabled(&self, of: &tracing::Metadata<'_>) -> bool {
        *of.level() <= tracing::Level::INFO
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct Line(String, String);
        impl tracing::field::Visit for Line {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                let _ = if field.name() == "message" { write!(self.0, "{value:?}") } else { write!(self.1, " {}={value:?}", field.name()) };
            }
        }
        let mut line = Line(String::new(), String::new());
        event.record(&mut line);
        let mut file = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(file, "{} {:5} {}{}", now(":"), event.metadata().level(), line.0, line.1);
    }
}

#[cfg_attr(test, allow(dead_code))]
pub(crate) fn begin(path: PathBuf) {
    if let Ok(file) = std::fs::File::create(&path) {
        let _ = tracing::subscriber::set_global_default(Log(Mutex::new(file)));
        let _ = FILE.set(path);
    }
}
