//! The differential ledger: how far each corpus program gets, proved by
//! running it.
//!
//! For every program the harness
//!
//! 1. builds the original with clang and records stdout and exit code;
//! 2. regularizes it, builds the output with clang and compares
//!    (`equiv`: behaviour preserved);
//! 3. requires the checker to accept the output, both in memory and after
//!    parsing the emitted file again (`regular`);
//! 4. with Scylla available, translates the output (`scylla-reject`
//!    otherwise), builds the Rust (`rustc-reject` otherwise), runs it and
//!    compares again (`ok`, or `wrong`).
//!
//! A ledger file records one line per program:
//! `name  c-stage  blocker  rust-stage`. The check is a two-way ratchet: a
//! program that gets less far fails, and so does one that gets further
//! without the ledger being updated. A program whose regularized C behaves
//! differently from the original (`MISCOMPILE`) always fails and cannot be
//! recorded.

use crate::out;
use charybdis_frontend::project;
use charybdis_passes::pipeline;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Result for one program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Program name (file stem or directory name).
    pub name: String,
    /// `none`, `equiv`, `regular` or `MISCOMPILE`.
    pub c_stage: String,
    /// Why the program stopped where it did: a rule id or a short tag; `-`
    /// when it is regular.
    pub blocker: String,
    /// `-` (not attempted), `scylla-reject`, `rustc-reject`, `wrong`, `ok`,
    /// or `?` (unknown: the C stages changed since Scylla last ran).
    pub rust_stage: String,
}

impl Row {
    fn line(&self) -> String {
        format!(
            "{} {} {} {}",
            self.name, self.c_stage, self.blocker, self.rust_stage
        )
    }
}

/// Captured behaviour of a run.
#[derive(Debug, PartialEq, Eq)]
struct Behaviour {
    stdout: Vec<u8>,
    code: Option<i32>,
}

/// Runs `exe` inside `dir` (corpus programs create files) and captures its
/// behaviour; `None` when it does not finish within `limit`.
fn run_timed(exe: &Path, dir: &Path, limit: Duration) -> Option<Behaviour> {
    let mut child = Command::new(exe)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut out, &mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait().ok()? {
            Some(s) => break s,
            None if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    Some(Behaviour {
        stdout: reader.join().ok()?,
        code: status.code(),
    })
}

fn quiet(cmd: &mut Command) -> bool {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Appends `int main(void) { return _main(); }` support for programs that
/// follow the `_main` convention.
fn shim(dir: &Path, entry: &str, returns: bool) -> Option<PathBuf> {
    if entry == "main" {
        return None;
    }
    let path = dir.join("cb_shim.c");
    let text = if returns {
        format!("int {entry}(void);\nint main(void) {{ return {entry}(); }}\n")
    } else {
        format!("void {entry}(void);\nint main(void) {{ {entry}(); return 0; }}\n")
    };
    std::fs::write(&path, text).ok()?;
    Some(path)
}

const RUN_LIMIT: Duration = Duration::from_secs(20);

/// Runs every stage for the program at `src` (a `.c` file or a directory),
/// using `work` for outputs.
pub fn run_program(src: &Path, work: &Path, with_scylla: bool) -> Row {
    let name = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let row = |c: &str, blocker: &str, rust: &str| Row {
        name: name.clone(),
        c_stage: c.into(),
        blocker: blocker.into(),
        rust_stage: rust.into(),
    };
    let _ = std::fs::remove_dir_all(work);
    if std::fs::create_dir_all(work).is_err() {
        return row("none", "io", "-");
    }
    let Ok(proj) = project::open(src, &[]) else {
        return row("none", "project", "-");
    };
    let (mut program, link_diags) = match charybdis_frontend::load(&proj) {
        Ok(x) => x,
        Err(_) => return row("none", "frontend", "-"),
    };
    if let Some(d) = link_diags.first() {
        return row("none", &d.rule, "-");
    }
    let Some((entry, returns)) = out::entry(&program) else {
        return row("none", "no-entry", "-");
    };
    let clang = charybdis_frontend::clang();

    // 1. The original.
    let orig = work.join("orig");
    let mut cc = Command::new(&clang);
    cc.arg("-w").arg("-o").arg(&orig);
    for u in &proj.units {
        cc.args(&u.flags);
    }
    cc.args(proj.units.iter().map(|u| &u.file));
    cc.args(shim(work, entry, returns));
    if !quiet(&mut cc) {
        return row("none", "original-does-not-build", "-");
    }
    // Each run gets its own empty directory: a file one run leaves behind
    // must not change what the next one does.
    let run = |exe: &Path, tag: &str| {
        let dir = work.join(tag);
        std::fs::create_dir_all(&dir).ok()?;
        run_timed(exe, &dir, RUN_LIMIT)
    };
    let Some(expected) = run(&orig, "run-orig") else {
        return row("none", "original-timeout", "-");
    };

    // 2. Regularize, build, compare.
    let report = pipeline::regularize(&mut program);
    let outdir = work.join("out");
    let Ok(module) = out::write_project(&program, report.uses_runtime, &outdir) else {
        return row("none", "io", "-");
    };
    let blocker = report
        .remaining
        .first()
        .map(|d| d.rule.clone())
        .unwrap_or_else(|| "-".into());
    let cfile = outdir.join(format!("{module}.c"));
    let regd = work.join("reg");
    let mut cc = Command::new(&clang);
    cc.arg("-w").arg("-o").arg(&regd).arg(&cfile);
    if report.uses_runtime {
        cc.arg(outdir.join("charybdis_rt.c"));
    }
    cc.args(shim(work, entry, returns));
    if !quiet(&mut cc) {
        // Refused loudly: unsupported nodes do not compile.
        let b = if blocker == "-" {
            "output-does-not-build"
        } else {
            &blocker
        };
        return row("none", b, "-");
    }
    if run(&regd, "run-reg").as_ref() != Some(&expected) {
        return row("MISCOMPILE", &blocker, "-");
    }
    if !report.remaining.is_empty() {
        return row("equiv", &blocker, "-");
    }

    // 3. The emitted file, parsed again, must still be regular.
    let recheck = project::open(&cfile, &[])
        .and_then(|pr| charybdis_frontend::load(&pr))
        .map(|(p2, d2)| {
            let mut all = d2;
            all.extend(charybdis_passes::check::check(&p2));
            all
        });
    match recheck {
        Ok(d) if d.is_empty() => {}
        Ok(d) => return row("equiv", &format!("recheck:{}", d[0].rule), "-"),
        Err(_) => return row("equiv", "recheck:frontend", "-"),
    }
    if !with_scylla {
        return row("regular", "-", "-");
    }

    // 4. Scylla, rustc, run.
    let mut sc = Command::new("scylla");
    sc.current_dir(&outdir).args(out::scylla_args(&module));
    let rs = outdir.join("rust/src").join(format!("{module}.rs"));
    if !quiet(&mut sc) || !rs.is_file() {
        return row("regular", "-", "scylla-reject");
    }
    let bin = work.join("rust-bin");
    let mut rc = Command::new("rustc");
    rc.args(["--edition", "2021", "-A", "warnings", "-o"])
        .arg(&bin)
        .arg(outdir.join("rust/src/main.rs"));
    if !quiet(&mut rc) {
        return row("regular", "-", "rustc-reject");
    }
    if run(&bin, "run-rust").as_ref() == Some(&expected) {
        row("regular", "-", "ok")
    } else {
        row("regular", "-", "wrong")
    }
}

/// The programs of a corpus directory: every `.c` file and every
/// subdirectory, sorted by name.
pub fn programs(corpus: &Path) -> Result<Vec<PathBuf>, String> {
    let rd = std::fs::read_dir(corpus).map_err(|e| format!("{}: {e}", corpus.display()))?;
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() || p.extension().is_some_and(|x| x == "c"))
        .collect();
    v.sort();
    Ok(v)
}

/// Runs the whole corpus, in parallel, in deterministic order.
pub fn run_corpus(corpus: &Path, work: &Path, with_scylla: bool) -> Result<Vec<Row>, String> {
    let progs = programs(corpus)?;
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let rows = std::sync::Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..threads.min(progs.len().max(1)) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some(src) = progs.get(i) else { break };
                let r = run_program(src, &work.join(format!("p{i}")), with_scylla);
                rows.lock().unwrap().insert(i, r);
            });
        }
    });
    Ok(rows.into_inner().unwrap().into_values().collect())
}

/// Parses a ledger file. A line whose first non-blank character is `#` is
/// a comment, indented or not.
pub fn parse(text: &str) -> Result<Vec<Row>, String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            match w.as_slice() {
                [n, c, b, r] => Ok(Row {
                    name: n.to_string(),
                    c_stage: c.to_string(),
                    blocker: b.to_string(),
                    rust_stage: r.to_string(),
                }),
                _ => Err(format!("bad ledger line: {l}")),
            }
        })
        .collect()
}

/// Renders a ledger file.
pub fn render(corpus: &str, rows: &[Row]) -> String {
    let mut s = format!(
        "# charybdis differential ledger for {corpus}\n\
         # name c-stage blocker rust-stage   (see crates/charybdis/src/ledger.rs)\n\
         # {}\n",
        summary(rows)
    );
    for r in rows {
        writeln!(s, "{}", r.line()).unwrap();
    }
    s
}

/// One-line totals per stage.
pub fn summary(rows: &[Row]) -> String {
    let count = |f: &dyn Fn(&Row) -> bool| rows.iter().filter(|r| f(r)).count();
    format!(
        "{} programs: {} behaviour-preserved, {} regular, {} accepted by Scylla, {} Rust-equivalent",
        rows.len(),
        count(&|r| r.c_stage == "equiv" || r.c_stage == "regular"),
        count(&|r| r.c_stage == "regular"),
        count(&|r| matches!(r.rust_stage.as_str(), "rustc-reject" | "wrong" | "ok")),
        count(&|r| r.rust_stage == "ok"),
    )
}

/// Merges fresh results with the recorded ones. Without Scylla the Rust
/// column of a program is kept when its C columns did not change and
/// becomes `?` when they did.
pub fn merge(observed: Vec<Row>, recorded: &[Row], with_scylla: bool) -> Vec<Row> {
    if with_scylla {
        return observed;
    }
    observed
        .into_iter()
        .map(|mut o| {
            o.rust_stage = match recorded.iter().find(|r| r.name == o.name) {
                Some(r) if r.c_stage == o.c_stage && r.blocker == o.blocker => r.rust_stage.clone(),
                _ if o.c_stage == "regular" => "?".into(),
                _ => "-".into(),
            };
            o
        })
        .collect()
}

/// Compares merged results with the recorded ledger. Returns the list of
/// differences; empty means the ledger holds.
pub fn diff(merged: &[Row], recorded: &[Row]) -> Vec<String> {
    let mut out = Vec::new();
    for m in merged {
        if m.c_stage == "MISCOMPILE" {
            out.push(format!(
                "{}: MISCOMPILE: the regularized C behaves differently from the original",
                m.name
            ));
            continue;
        }
        match recorded.iter().find(|r| r.name == m.name) {
            None => out.push(format!("{}: not in the ledger (now: {})", m.name, m.line())),
            Some(r) if r != m => out.push(format!(
                "{}: recorded `{}`, now `{}`",
                m.name,
                r.line(),
                m.line()
            )),
            Some(_) => {}
        }
    }
    for r in recorded {
        if !merged.iter().any(|m| m.name == r.name) {
            out.push(format!("{}: in the ledger but not in the corpus", r.name));
        }
    }
    out
}

/// Runs a corpus against its ledger file. With `update` the file is
/// rewritten (never with a `MISCOMPILE`). Returns the report text and
/// whether the ledger holds.
pub fn check(
    corpus: &Path,
    ledger: &Path,
    work: &Path,
    with_scylla: bool,
    update: bool,
) -> Result<(String, bool), String> {
    let recorded = match std::fs::read_to_string(ledger) {
        Ok(t) => parse(&t)?,
        Err(_) if update => Vec::new(),
        Err(e) => return Err(format!("{}: {e}", ledger.display())),
    };
    let observed = run_corpus(corpus, work, with_scylla)?;
    let merged = merge(observed, &recorded, with_scylla);
    let mut report = format!("{}\n", summary(&merged));
    let miscompiled: Vec<&Row> = merged
        .iter()
        .filter(|r| r.c_stage == "MISCOMPILE")
        .collect();
    if update && miscompiled.is_empty() {
        let label = corpus
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        std::fs::write(ledger, render(&label, &merged))
            .map_err(|e| format!("{}: {e}", ledger.display()))?;
        writeln!(report, "ledger updated: {}", ledger.display()).unwrap();
        return Ok((report, true));
    }
    let d = diff(&merged, &recorded);
    for l in &d {
        writeln!(report, "{l}").unwrap();
    }
    Ok((report, d.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(name: &str, c: &str, b: &str, rust: &str) -> Row {
        Row {
            name: name.into(),
            c_stage: c.into(),
            blocker: b.into(),
            rust_stage: rust.into(),
        }
    }

    #[test]
    fn ledger_text_round_trips() {
        let rows = vec![r("a", "regular", "-", "ok"), r("b", "equiv", "R-GOTO", "-")];
        let text = render("demo", &rows);
        assert_eq!(parse(&text).unwrap(), rows);
        assert!(text.contains(
            "2 programs: 2 behaviour-preserved, 1 regular, 1 accepted by Scylla, 1 Rust-equivalent"
        ));
        assert!(parse("only two").is_err());
    }

    #[test]
    fn indented_comments_are_comments() {
        // Found by fuzz/ledger: an indented `#` line was read as a row named
        // `#`, which `render` then wrote as a comment.
        let text = "a regular - ok\n  # name c-stage blocker rust-stage\n\t#x\n";
        assert_eq!(parse(text).unwrap(), vec![r("a", "regular", "-", "ok")]);
    }

    #[test]
    fn ratchet_flags_regressions_progress_and_missing_rows() {
        let recorded = vec![
            r("a", "regular", "-", "ok"),
            r("b", "equiv", "R-GOTO", "-"),
            r("gone", "none", "x", "-"),
        ];
        let now = vec![
            r("a", "equiv", "R-NULL", "-"),
            r("b", "regular", "-", "ok"),
            r("new", "regular", "-", "ok"),
        ];
        let d = diff(&now, &recorded);
        assert_eq!(d.len(), 4, "{d:?}");
        assert!(diff(&recorded, &recorded).is_empty());
    }

    #[test]
    fn miscompiles_always_fail_even_when_recorded() {
        let rows = vec![r("a", "MISCOMPILE", "-", "-")];
        assert_eq!(diff(&rows, &rows).len(), 1);
    }

    #[test]
    fn without_scylla_the_rust_column_is_kept_or_marked_unknown() {
        let recorded = vec![r("a", "regular", "-", "ok"), r("b", "equiv", "R-GOTO", "-")];
        let observed = vec![
            r("a", "regular", "-", "-"),
            r("b", "regular", "-", "-"),
            r("c", "equiv", "R-NULL", "-"),
        ];
        let m = merge(observed.clone(), &recorded, false);
        assert_eq!(m[0].rust_stage, "ok");
        assert_eq!(m[1].rust_stage, "?");
        assert_eq!(m[2].rust_stage, "-");
        assert_eq!(merge(observed.clone(), &recorded, true), observed);
    }
}
