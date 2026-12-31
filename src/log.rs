//! What it did, in `Photo4K.log` beside the plugin; anew with every start.
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static FILE: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn file() -> Option<&'static Path> {
    FILE.get().map(PathBuf::as_path)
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
