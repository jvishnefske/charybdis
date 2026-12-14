//! Builds and runs C++ and Rust programs for the behavioural law (L2,
//! docs/bijection.md §2).
//!
//! The two builds use exactly the flags the law names: the C++ side is
//! `clang++ -std=c++23 -O1` with the runtime header next to the program, the
//! Rust side is `rustc --edition 2021 -C panic=abort -C overflow-checks=on
//! -C opt-level=1` with the runtime module `cb.rs` next to `main.rs`. A run
//! records everything the law compares (stdout, and the exit code or the
//! signal) plus stderr for diagnosis, which the law does not compare: a Rust
//! panic message and a C++ abort say different things on stderr.
//!
//! The environment variables `CHARYBDIS_CLANGXX` and `CHARYBDIS_RUSTC`
//! override the compilers (default `clang++` and `rustc` on `PATH`).

use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How a program ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Everything written to stdout.
    pub stdout: Vec<u8>,
    /// The exit code, or `None` when killed by a signal.
    pub code: Option<i32>,
    /// The signal that killed it, if any.
    pub signal: Option<i32>,
    /// True when the run exceeded its time limit and the harness killed it
    /// (then `signal` is SIGKILL). Such a run is never equal to another
    /// under [`compare`].
    pub timed_out: bool,
    /// Everything written to stderr. For diagnosis only; [`compare`]
    /// ignores it.
    pub stderr: Vec<u8>,
}

/// SIGABRT on Linux: what `std::abort()` and a Rust panic under
/// `panic = "abort"` end with.
pub const SIGABRT: i32 = 6;

/// SIGKILL on Linux: what the harness sends a program that runs too long.
pub const SIGKILL: i32 = 9;

impl Outcome {
    /// True when the program was killed by SIGABRT (and not by the
    /// harness).
    pub fn aborted(&self) -> bool {
        self.signal == Some(SIGABRT) && !self.timed_out
    }

    /// A one-line description of how the program ended.
    pub fn status(&self) -> String {
        if self.timed_out {
            "timed out (killed by the harness)".to_string()
        } else if let Some(c) = self.code {
            format!("exit code {c}")
        } else if let Some(s) = self.signal {
            format!("killed by signal {s}")
        } else {
            "ended without a status".to_string()
        }
    }
}

fn compiler(var: &str, default: &str) -> String {
    std::env::var(var)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn write_file(path: &Path, contents: &str) -> Result<(), String> {
    std::fs::write(path, contents).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn run_compiler(mut cmd: Command, what: &str) -> Result<(), String> {
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run {what}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{what} failed ({}):\n{}{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ))
    }
}

/// Builds a C++ program of the subset: writes `src` to `dir/main.cpp` and
/// the runtime header to `dir/charybdis.hpp`, compiles with
/// `clang++ -std=c++23 -O1 -I dir`, and returns the executable's path
/// (`dir/main_cxx`). The error is the compiler's output.
pub fn build_cxx(src: &str, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let main = dir.join("main.cpp");
    write_file(&main, src)?;
    write_file(&dir.join("charybdis.hpp"), crate::CXX_RUNTIME)?;
    let exe = dir.join("main_cxx");
    let cxx = compiler("CHARYBDIS_CLANGXX", "clang++");
    let mut cmd = Command::new(&cxx);
    cmd.arg("-std=c++23")
        .arg("-O1")
        .arg("-I")
        .arg(dir)
        .arg("-o")
        .arg(&exe)
        .arg(&main);
    run_compiler(cmd, &cxx)?;
    Ok(exe)
}

/// Builds a Rust program of the image: writes `src` to `dir/main.rs` and
/// the runtime module to `dir/cb.rs`, compiles with `rustc --edition 2021
/// -C panic=abort -C overflow-checks=on -C opt-level=1`, and returns the
/// executable's path (`dir/main_rs`). The error is the compiler's output.
pub fn build_rust(src: &str, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let main = dir.join("main.rs");
    write_file(&main, src)?;
    write_file(&dir.join("cb.rs"), crate::RUST_RUNTIME)?;
    let exe = dir.join("main_rs");
    let rustc = compiler("CHARYBDIS_RUSTC", "rustc");
    let mut cmd = Command::new(&rustc);
    cmd.args(["--edition", "2021", "-C", "panic=abort"])
        .args(["-C", "overflow-checks=on", "-C", "opt-level=1"])
        .arg("-o")
        .arg(&exe)
        .arg(&main);
    run_compiler(cmd, &rustc)?;
    Ok(exe)
}

fn drain(r: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = r {
            // A read error ends the capture; what was read so far is kept.
            let _ = r.read_to_end(&mut buf);
        }
        buf
    })
}

/// Runs `exe` with `args`, stdin empty, and reports how it ended. The
/// core file size limit is 0 (the program is started through `sh -c
/// 'ulimit -c 0; exec ...'`), so an abort leaves no core file. A kernel
/// whose `core_pattern` pipes to a handler (systemd-coredump) still runs
/// the handler, which costs tens of milliseconds per abort; only the
/// program itself can opt out (`prctl(PR_SET_DUMPABLE, 0)`), which a
/// program of the subset cannot. A program still running after `timeout` is killed and
/// reported with `timed_out`. A program that cannot be started at all is
/// reported as exit code 127 with the reason on stderr, as a shell would.
pub fn run(exe: &Path, args: &[&str], timeout: Duration) -> Outcome {
    let spawned = Command::new("sh")
        .arg("-c")
        .arg("ulimit -c 0; exec \"$0\" \"$@\"")
        .arg(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            return Outcome {
                stdout: Vec::new(),
                code: Some(127),
                signal: None,
                timed_out: false,
                stderr: format!("cannot start sh for {}: {e}", exe.display()).into_bytes(),
            }
        }
    };
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if start.elapsed() >= timeout => {
                timed_out = true;
                // The process may have ended between the two calls; either
                // way `wait` below collects it.
                let _ = child.kill();
                break child.wait().ok();
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(2)),
            Err(_) => break child.wait().ok(),
        }
    };
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    Outcome {
        stdout,
        code: status.and_then(|s| s.code()),
        signal: status.and_then(|s| s.signal()),
        timed_out,
        stderr,
    }
}

/// Compares two runs the way law L2 does: the same stdout bytes and the
/// same ending (the same exit code, or the same signal). A run that timed
/// out never matches. The error describes the first difference: the
/// status of each side, and for stdout the first differing line with the
/// lines before it.
pub fn compare(a: &Outcome, b: &Outcome) -> Result<(), String> {
    let mut problems = Vec::new();
    if a.timed_out || b.timed_out {
        problems.push(format!(
            "a run timed out: left {}, right {}",
            a.status(),
            b.status()
        ));
    } else if (a.code, a.signal) != (b.code, b.signal) {
        problems.push(format!(
            "they end differently: left {}, right {}",
            a.status(),
            b.status()
        ));
    }
    if a.stdout != b.stdout {
        problems.push(stdout_diff(&a.stdout, &b.stdout));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

/// The first differing line of two outputs, with up to three lines of
/// context before it.
fn stdout_diff(a: &[u8], b: &[u8]) -> String {
    let la: Vec<&[u8]> = a.split_inclusive(|&c| c == b'\n').collect();
    let lb: Vec<&[u8]> = b.split_inclusive(|&c| c == b'\n').collect();
    let first = la
        .iter()
        .zip(lb.iter())
        .position(|(x, y)| x != y)
        .unwrap_or(la.len().min(lb.len()));
    let show = |l: Option<&&[u8]>| match l {
        Some(l) => format!("{:?}", String::from_utf8_lossy(l)),
        None => "<end of output>".to_string(),
    };
    let mut s = format!(
        "stdout differs at line {} (left {} bytes, right {} bytes):\n",
        first + 1,
        a.len(),
        b.len()
    );
    for (i, l) in la
        .iter()
        .enumerate()
        .take(first)
        .skip(first.saturating_sub(3))
    {
        s.push_str(&format!("    {:>5}   {}\n", i + 1, show(Some(l))));
    }
    s.push_str(&format!("  - {:>5}   {}\n", first + 1, show(la.get(first))));
    s.push_str(&format!("  + {:>5}   {}", first + 1, show(lb.get(first))));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(stdout: &str, code: Option<i32>, signal: Option<i32>) -> Outcome {
        Outcome {
            stdout: stdout.as_bytes().to_vec(),
            code,
            signal,
            timed_out: false,
            stderr: Vec::new(),
        }
    }

    #[test]
    fn equal_outcomes_compare_equal_whatever_stderr_says() {
        let a = outcome("1\n2\n", Some(0), None);
        let mut b = a.clone();
        b.stderr = b"panicked".to_vec();
        assert_eq!(compare(&a, &b), Ok(()));
    }

    #[test]
    fn a_different_line_is_shown_with_context() {
        let a = outcome("1\n2\n3\n4\n5\n", Some(0), None);
        let b = outcome("1\n2\n3\n4\n6\n", Some(0), None);
        let e = compare(&a, &b).unwrap_err();
        assert!(e.contains("line 5"), "{e}");
        assert!(e.contains("\"5\\n\"") && e.contains("\"6\\n\""), "{e}");
        assert!(e.contains("\"4\\n\"") && !e.contains("\"1\\n\""), "{e}");
    }

    #[test]
    fn a_shorter_output_shows_its_end() {
        let a = outcome("1\n2\n", Some(0), None);
        let b = outcome("1\n", Some(0), None);
        let e = compare(&a, &b).unwrap_err();
        assert!(e.contains("line 2") && e.contains("<end of output>"), "{e}");
    }

    #[test]
    fn different_endings_are_reported() {
        let a = outcome("", Some(3), None);
        let b = outcome("", None, Some(SIGABRT));
        let e = compare(&a, &b).unwrap_err();
        assert!(e.contains("exit code 3") && e.contains("signal 6"), "{e}");
        assert!(compare(&a, &outcome("", Some(4), None)).is_err());
    }

    #[test]
    fn a_timeout_never_matches() {
        let mut a = outcome("", None, Some(SIGKILL));
        a.timed_out = true;
        let e = compare(&a, &a.clone()).unwrap_err();
        assert!(e.contains("timed out"), "{e}");
        assert!(!a.aborted());
    }

    #[test]
    fn a_missing_executable_is_exit_127() {
        let o = run(
            Path::new("/nonexistent/charybdis-no-such-program"),
            &[],
            Duration::from_secs(5),
        );
        assert_eq!(o.code, Some(127), "{o:?}");
    }
}
