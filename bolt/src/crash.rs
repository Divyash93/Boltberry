//! What is left when the editor stops by itself: a small text file that says why.
//!
//! It stays on this computer. Nobody gets it unless its owner sends it.

use crate::editor::own_folder;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{SystemTime, UNIX_EPOCH};

/// How many reports and how many steps are kept.
const REPORTS: usize = 20;
const STEPS: usize = 25;

static LAST: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static DONE: AtomicBool = AtomicBool::new(false);

pub fn folder() -> Option<PathBuf> {
    Some(own_folder()?.join("crashes"))
}

/// Remembers what was done, so a report can say what came before.
pub fn step(what: &str) {
    if let Ok(mut last) = LAST.try_lock() {
        last.push_back(what.replace('\n', " "));
        if last.len() > STEPS {
            last.pop_front();
        }
    }
}

/// From now on, a report is written when this program stops by itself.
pub fn watch() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |e| {
        // A helper that has a problem may not end the program. The last report says it best.
        write(&format!("{e}\n\n{}", std::backtrace::Backtrace::force_capture()));
        before(e);
    }));
    #[cfg(windows)]
    memory::watch();
}

fn write(what: &str) -> Option<PathBuf> {
    let folder = folder()?;
    std::fs::create_dir_all(&folder).ok()?;
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs());
    let steps = LAST.try_lock().map(|l| l.iter().map(|s| format!("  {s}\n")).collect::<String>()).unwrap_or_default();
    let steps = if steps.is_empty() { "  nothing\n".into() } else { steps };
    let system = (std::env::consts::OS, std::env::consts::ARCH);
    let text = format!(
        "Boltberry {} stopped by itself.\nSystem: {} {}\nSeconds since 1970: {time}\n\nWhat the editor said before, the newest last:\n{steps}\nWhat happened:\n{what}\n",
        env!("CARGO_PKG_VERSION"), system.0, system.1
    );
    let file = folder.join(format!("{time}.txt"));
    std::fs::write(&file, text).ok()?;
    let _ = std::fs::write(folder.join("unread"), "");
    let mut all: Vec<_> = std::fs::read_dir(&folder).ok()?.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    all.sort();
    let old = all.len().saturating_sub(REPORTS);
    all[..old].iter().for_each(|f| drop(std::fs::remove_file(f)));
    Some(file)
}

/// True once after a report was written.
pub fn stopped_before() -> bool {
    folder().is_some_and(|f| std::fs::remove_file(f.join("unread")).is_ok())
}

/// Broken memory is no panic: Windows stops the program at once, but asks us before.
#[cfg(windows)]
mod memory {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    struct Record {
        code: u32,
        flags: u32,
        next: *const Record,
        address: *const c_void,
    }

    #[repr(C)]
    struct Pointers {
        record: *const Record,
        context: *const c_void,
    }

    type Filter = unsafe extern "system" fn(*const Pointers) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(filter: Option<Filter>) -> Option<Filter>;
        fn GetModuleHandleW(name: *const u16) -> *const c_void;
    }

    pub fn watch() {
        // Safe: the function lives as long as the program.
        unsafe { SetUnhandledExceptionFilter(Some(stopped)) };
    }

    unsafe extern "system" fn stopped(about: *const Pointers) -> i32 {
        if !DONE.swap(true, Relaxed) {
            // Safe: Windows gives a whole record, and it lives during this call.
            let (code, address, base) = unsafe {
                let record = &*(*about).record;
                (record.code, record.address as usize, GetModuleHandleW(std::ptr::null()) as usize)
            };
            let place = address.wrapping_sub(base);
            // A program is never this big. Machine code of scripts and drivers lie somewhere else.
            let place = if place < 1 << 28 { format!("in the program, at {place:#x}") } else { format!("outside of the program, at {address:#x}: in a script or a driver") };
            write(&format!("Windows stopped it with {code:#010x}, {place}"));
        }
        0 // Windows goes on as if nobody was asked.
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Only does something when the test below starts it.
    #[test]
    fn child() {
        let Ok(how) = std::env::var("BOLTBERRY_TEST_CRASH") else { return };
        watch();
        step("Moved Coin");
        if how == "panic" {
            panic!("a test\nof reports");
        }
        // Safe enough: this ends the program, which is what the test wants.
        unsafe { std::ptr::null_mut::<u32>().write_volatile(1) };
    }

    #[test]
    fn a_report_is_left_behind() {
        for (how, word) in [("panic", "a test\nof reports"), ("memory", "0xc0000005, in the program")] {
            let home = std::env::temp_dir().join(format!("boltberry-crash-{}-{how}", std::process::id()));
            let mut child = std::process::Command::new(std::env::current_exe().unwrap());
            let child = child.args(["--exact", "crash::tests::child"]).env("APPDATA", &home).env("BOLTBERRY_TEST_CRASH", how);
            assert!(!child.output().unwrap().status.success());
            let all: Vec<_> = std::fs::read_dir(home.join("Boltberry/crashes")).unwrap().flatten().map(|f| f.path()).collect();
            let report = all.iter().find(|p| p.extension().is_some()).unwrap();
            let text = std::fs::read_to_string(report).unwrap();
            assert!(text.contains(word) && text.contains("  Moved Coin\n"), "{text}");
            assert_eq!(all.len(), 2, "the report, and the mark that it is new");
            std::fs::remove_dir_all(home).unwrap();
        }
    }
}
