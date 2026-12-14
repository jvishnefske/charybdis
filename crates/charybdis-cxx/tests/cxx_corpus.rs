//! The C++ importer on the corpus (corpus/cxx):
//!
//! - every program of s0, s1 and external is in S: it imports, its
//!   canonical form (`cxx_print` of the import) imports to the same tree
//!   and prints to the same text, and the canonical form, built against
//!   the precompiled runtime, prints the recorded bytes and ends the
//!   recorded way (corpus/cxx/expected);
//! - every reject sample is rejected with the rule its first line names,
//!   when that rule belongs to the importer or to the subset checker.

use charybdis_cxx::cxx_import::{self, import, import_source};
use charybdis_cxx::cxx_print::print;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/cxx");

fn programs(dir: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(Path::new(CORPUS).join(dir))
        .map(|d| {
            d.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "cpp"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Runs `f` on every item on all cores; the failures, in order.
fn par<T: Sync>(items: &[T], f: impl Fn(&T) -> Option<String> + Sync) -> Vec<String> {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..n {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(it) = items.get(i) else { break };
                if let Some(e) = f(it) {
                    out.lock().expect("lock").push((i, e));
                }
            });
        }
    });
    let mut v = out.into_inner().expect("lock");
    v.sort();
    v.into_iter().map(|(_, e)| e).collect()
}

/// Builds and runs canonical C++; the stdout and a final `exit: n` /
/// `signal: n` line, in the format of corpus/cxx/expected.
fn run(src: &str, name: &str) -> Result<String, String> {
    let pch = cxx_import::pch()?;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cxx_corpus");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cpp = dir.join(format!("{name}.cpp"));
    let exe = dir.join(name);
    std::fs::write(&cpp, src).map_err(|e| e.to_string())?;
    let out = Command::new(cxx_import::clangxx())
        .args(cxx_import::compile_flags(&pch))
        .arg("-o")
        .arg(&exe)
        .arg(&cpp)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "does not build:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let r = Command::new(&exe).output().map_err(|e| e.to_string())?;
    let mut s = String::from_utf8_lossy(&r.stdout).into_owned();
    match (r.status.code(), r.status.signal()) {
        (Some(c), _) => s.push_str(&format!("exit: {c}\n")),
        (None, Some(sig)) => s.push_str(&format!("signal: {sig}\n")),
        _ => s.push_str("?\n"),
    }
    Ok(s)
}

fn accepted(dir: &str) {
    let files = programs(dir);
    assert!(!files.is_empty(), "no programs in corpus/cxx/{dir}");
    let failures = par(&files, |path| {
        let name = path.file_stem()?.to_string_lossy().into_owned();
        let p = match import(path) {
            Ok(p) => p,
            Err(fs) => {
                return Some(format!(
                    "{name}: rejected:\n{}",
                    fs.iter()
                        .map(|f| format!("  {f}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                ))
            }
        };
        let canon = print(&p);
        match import_source(&canon, &format!("{name}.cpp")) {
            Ok(q) if q == p => {}
            Ok(_) => {
                return Some(format!(
                    "{name}: the canonical form imports differently\n{canon}"
                ))
            }
            Err(fs) => {
                return Some(format!(
                    "{name}: the canonical form is rejected: {}\n{canon}",
                    fs.iter()
                        .map(|f| f.to_string())
                        .collect::<Vec<_>>()
                        .join("; ")
                ))
            }
        }
        let want =
            std::fs::read_to_string(Path::new(CORPUS).join(format!("expected/{dir}/{name}.out")))
                .ok()?;
        match run(&canon, &format!("{dir}_{name}")) {
            Ok(got) if got == want => None,
            Ok(got) => Some(format!(
                "{name}: canonical form prints\n{got}\nexpected\n{want}"
            )),
            Err(e) => Some(format!("{name}: {e}\n{canon}")),
        }
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn s0_programs_are_in_the_subset() {
    accepted("s0");
}

#[test]
fn s1_programs_are_in_the_subset() {
    accepted("s1");
}

#[test]
fn external_programs_are_in_the_subset() {
    accepted("external");
}

#[test]
fn reject_samples_name_their_rule() {
    let known: Vec<&str> = cxx_import::RULES
        .iter()
        .chain(charybdis_cxx::check::RULES)
        .map(|(r, _)| *r)
        .collect();
    let files = programs("reject");
    let failures = par(&files, |path| {
        let src = std::fs::read_to_string(path).ok()?;
        let rule = src.lines().next()?.strip_prefix("// expect: ")?.trim();
        if !known.contains(&rule) {
            // A rule of a checker not written yet.
            return None;
        }
        let name = path.file_name()?.to_string_lossy().into_owned();
        match import(path) {
            Ok(_) => Some(format!("{name}: accepted, expected {rule}")),
            Err(fs) if fs.iter().any(|f| f.rule == rule) => None,
            Err(fs) => Some(format!(
                "{name}: expected {rule}, got {}",
                fs.iter()
                    .map(|f| f.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            )),
        }
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn rewrite_inputs_are_outside_the_subset() {
    // Ordinary C++ for the rewriting passes: each is outside S.
    let files = programs("rewrite");
    assert!(!files.is_empty());
    let failures = par(&files, |path| {
        import(path)
            .is_ok()
            .then(|| format!("{}: accepted", path.display()))
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
