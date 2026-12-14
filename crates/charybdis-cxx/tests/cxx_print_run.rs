//! The C++ printer on whole programs: every S0 fixture printed by
//! `cxx_print::print` builds with clang++ against the runtime header, and
//! the binary prints exactly the recorded bytes and ends the recorded way.
//!
//! The compiler is `$CHARYBDIS_CLANGXX`, or `clang++` from `PATH`.

mod cxx_programs;

use charybdis_cxx::cxx_print::print;
use cxx_programs::{s0_programs, Fixture};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const RUNTIME: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/runtime");

fn clangxx() -> String {
    std::env::var("CHARYBDIS_CLANGXX").unwrap_or_else(|_| "clang++".into())
}

fn work_dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cxx_print_run");
    std::fs::create_dir_all(&dir).expect("create the work directory");
    dir
}

/// Prints, builds and runs one fixture; `Err` describes the first
/// difference.
fn check(f: &Fixture, dir: &Path) -> Result<(), String> {
    let src = print(&f.program);
    let cpp = dir.join(format!("{}.cpp", f.name));
    let exe = dir.join(f.name);
    std::fs::write(&cpp, &src).map_err(|e| format!("write {}: {e}", cpp.display()))?;
    let build = Command::new(clangxx())
        .args(["-std=c++23", "-w", "-I", RUNTIME, "-o"])
        .arg(&exe)
        .arg(&cpp)
        .output()
        .map_err(|e| format!("run {}: {e}", clangxx()))?;
    if !build.status.success() {
        return Err(format!(
            "does not compile:\n{}\n--- source ---\n{src}",
            String::from_utf8_lossy(&build.stderr)
        ));
    }
    let run = Command::new(&exe)
        .output()
        .map_err(|e| format!("run {}: {e}", exe.display()))?;
    let ended = match (run.status.code(), run.status.signal()) {
        (Some(c), _) => c,
        (None, Some(s)) => -s,
        (None, None) => i32::MIN,
    };
    if run.stdout != f.stdout.as_bytes() || ended != f.exit {
        return Err(format!(
            "expected exit {} and stdout {:?}\n     got exit {ended} and stdout {:?}\n--- source ---\n{src}",
            f.exit,
            f.stdout,
            String::from_utf8_lossy(&run.stdout)
        ));
    }
    Ok(())
}

#[test]
fn every_fixture_builds_and_runs_as_recorded() {
    let fixtures = s0_programs();
    let dir = work_dir();
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(fixtures.len());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(f) = fixtures.get(i) else { break };
                if let Err(e) = check(f, &dir) {
                    failures
                        .lock()
                        .expect("no thread panics holding the lock")
                        .push(format!("[{}] {e}", f.name));
                }
            });
        }
    });
    let failures = failures.into_inner().expect("no thread panicked");
    assert!(
        failures.is_empty(),
        "{} of {} fixtures failed:\n\n{}",
        failures.len(),
        fixtures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn fixture_names_are_unique() {
    let fixtures = s0_programs();
    let mut names: Vec<&str> = fixtures.iter().map(|f| f.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), fixtures.len());
}

#[test]
fn print_is_deterministic_and_starts_with_the_header() {
    for f in s0_programs() {
        let a = print(&f.program);
        assert_eq!(a, print(&f.program), "{}", f.name);
        assert!(
            a.starts_with("#include \"charybdis.hpp\"\n\n"),
            "{}: {a}",
            f.name
        );
    }
}
