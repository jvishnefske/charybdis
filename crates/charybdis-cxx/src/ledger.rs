//! The differential ledger of the C++ track (`scripts/cxx-ledger.sh`).
//!
//! For every program under `corpus/cxx/<group>/` the harness
//!
//! 1. builds the original with clang++ and runs it (`orig`: exit status and
//!    a hash of stdout);
//! 2. rewrites it into regular C++ with the LibTooling passes, builds and
//!    runs the result and compares (`reg`: `same`, `unchanged` when the
//!    passes left the file as it was, `MISCOMPILE` otherwise);
//! 3. imports the rewritten program (`subset`: `in`, or `out` with the first
//!    finding's rule in `blocker`);
//! 4. prints its Rust (φ), builds it with rustc and runs it (`rust`: `same`,
//!    `WRONG`, `rustc-fail`; L2), after checking it has no `unsafe` token and no
//!    `allow` beyond the prelude (`UNSAFE` otherwise; L4);
//! 5. checks both round trips byte for byte and that the canonical C++
//!    behaves like the original (`l1`: `ok`, `FAIL`, `WRONG-CANON`).
//!
//! Programs under `reject/` are checked as written (no rewriting): they must
//! stay outside the subset with the rule their first line names
//! (`// expect: R-...`); the ledger records the findings.
//!
//! The ledger file is a two-way ratchet: every row must equal the recorded
//! one, so a regression fails and so does progress that was not recorded.
//! `MISCOMPILE`, `WRONG`, `FAIL`, `WRONG-CANON` and a reject program that
//! loses its expected rule fail always and cannot be recorded.

use crate::harness::{self, Outcome};
use crate::{cli, cxx_import, rewrite, rust_print};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The groups of the corpus, in order.
pub const GROUPS: &[&str] = &["s0", "s1", "external", "rewrite", "reject"];

/// One program's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// `group/stem`.
    pub name: String,
    /// The original's behaviour: `exit<N>:<hash>` or `sig<N>:<hash>`, or
    /// `build-fail`, `timeout`.
    pub orig: String,
    /// `same`, `unchanged`, `MISCOMPILE`, `tool-fail`, `build-fail` or `-`.
    pub reg: String,
    /// `in`, `out` or `-`.
    pub subset: String,
    /// `same`, `WRONG`, `rustc-fail` or `-` (L2).
    pub rust: String,
    /// `ok`, `FAIL`, `WRONG-CANON` or `-` (L1).
    pub l1: String,
    /// The first finding's rule and the number of findings (`R-X*3`), or `-`.
    pub blocker: String,
}

impl Row {
    /// The ledger line.
    pub fn line(&self) -> String {
        format!(
            "{} {} {} {} {} {} {}",
            self.name, self.orig, self.reg, self.subset, self.rust, self.l1, self.blocker
        )
    }

    /// Parses a ledger line.
    pub fn parse(line: &str) -> Option<Row> {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != 7 {
            return None;
        }
        Some(Row {
            name: f[0].into(),
            orig: f[1].into(),
            reg: f[2].into(),
            subset: f[3].into(),
            rust: f[4].into(),
            l1: f[5].into(),
            blocker: f[6].into(),
        })
    }

    /// Why this row can never be recorded, if it cannot.
    pub fn unrecordable(&self) -> Option<String> {
        if self.reg == "MISCOMPILE" {
            return Some("the rewritten C++ behaves differently from the original".into());
        }
        if self.rust == "UNSAFE" {
            return Some("the Rust has an `unsafe` token or an extra `allow` (L4)".into());
        }
        if self.rust == "WRONG" {
            return Some("the Rust behaves differently from the original (L2)".into());
        }
        if self.l1 == "FAIL" {
            return Some("a round trip is not the identity (L1)".into());
        }
        if self.l1 == "WRONG-CANON" {
            return Some("the canonical C++ behaves differently from the original".into());
        }
        None
    }
}

/// FNV-1a, 32 bits, of the program's stdout: enough to pin an output in a
/// one-line row.
fn hash(bytes: &[u8]) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in bytes {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

fn behaviour(o: &Outcome) -> String {
    if o.timed_out {
        return "timeout".into();
    }
    match (o.code, o.signal) {
        (Some(c), _) => format!("exit{c}:{}", hash(&o.stdout)),
        (None, Some(s)) => format!("sig{s}:{}", hash(&o.stdout)),
        _ => "timeout".into(),
    }
}

const RUN_LIMIT: Duration = Duration::from_secs(10);

/// The rule a reject program names on its first line (`// expect: R-...`).
pub fn expected_rule(src: &str) -> Option<String> {
    src.lines()
        .next()?
        .strip_prefix("// expect:")
        .map(|r| r.trim().to_string())
}

/// Runs every stage for one program, using `work` as scratch space.
pub fn run_program(group: &str, src: &Path, work: &Path) -> Row {
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut row = Row {
        name: format!("{group}/{stem}"),
        orig: "-".into(),
        reg: "-".into(),
        subset: "-".into(),
        rust: "-".into(),
        l1: "-".into(),
        blocker: "-".into(),
    };
    let _ = std::fs::remove_dir_all(work);
    if std::fs::create_dir_all(work).is_err() {
        row.orig = "io".into();
        return row;
    }
    let Ok(text) = std::fs::read_to_string(src) else {
        row.orig = "io".into();
        return row;
    };

    // 1. The original.
    let expected = match harness::build_cxx(&text, &work.join("orig")) {
        Ok(exe) => {
            let o = harness::run(&exe, &[], RUN_LIMIT);
            row.orig = behaviour(&o);
            Some(o)
        }
        Err(_) => {
            row.orig = "build-fail".into();
            None
        }
    };

    // 2. Rewrite into the subset, build, compare. A reject sample is
    // checked as written: its row records the findings on the original.
    let regdir = work.join("reg");
    let regularized = if group == "reject" {
        None
    } else {
        match rewrite::regularize(src, &regdir, &rewrite::Options::default()) {
            Ok(rep) => match rep.files.first().map(std::fs::read_to_string) {
                Some(Ok(t)) => Some(t),
                _ => {
                    row.reg = "tool-fail".into();
                    None
                }
            },
            Err(_) => {
                row.reg = "tool-fail".into();
                None
            }
        }
    };
    if let Some(reg_text) = &regularized {
        if reg_text == &text {
            row.reg = "unchanged".into();
        } else {
            match harness::build_cxx(reg_text, &work.join("regbuild")) {
                Ok(exe) => {
                    let o = harness::run(&exe, &[], RUN_LIMIT);
                    row.reg = match &expected {
                        Some(e) if harness::compare(e, &o).is_ok() => "same".into(),
                        Some(_) => "MISCOMPILE".into(),
                        None => "-".into(),
                    };
                }
                Err(_) => row.reg = "build-fail".into(),
            }
        }
    }

    // 3. The subset checker on the rewritten program (or the original when
    // the rewriting failed).
    let checked = work.join(format!("{stem}.cpp"));
    let input = regularized.as_deref().unwrap_or(&text);
    if std::fs::write(&checked, input).is_err() {
        return row;
    }
    let core = match cxx_import::import(&checked) {
        Ok(p) => {
            row.subset = "in".into();
            p
        }
        Err(f) => {
            row.subset = "out".into();
            row.blocker = match f.first() {
                Some(d) if f.len() > 1 => format!("{}*{}", d.rule, f.len()),
                Some(d) => d.rule.clone(),
                None => "unknown".into(),
            };
            return row;
        }
    };

    // 4. φ, rustc, run, compare (L2). L4 first: no `unsafe` token, and no
    // lint allowed beyond the prelude's.
    let rust = rust_print::print(&core);
    if let Err(why) = l4(&rust) {
        row.rust = "UNSAFE".into();
        row.blocker = why;
        return row;
    }
    match harness::build_rust(&rust, &work.join("rust")) {
        Ok(exe) => {
            let o = harness::run(&exe, &[], RUN_LIMIT);
            row.rust = match &expected {
                Some(e) if harness::compare(e, &o).is_ok() => "same".into(),
                Some(_) => "WRONG".into(),
                None => "-".into(),
            };
        }
        Err(_) => row.rust = "rustc-fail".into(),
    }

    // 5. L1, and the canonical C++ behaves like the original.
    let rt = cli::roundtrip_core(&core, &work.join("l1"));
    row.l1 = if !rt.ok() {
        "FAIL".into()
    } else {
        match harness::build_cxx(&rt.cxx, &work.join("canon")) {
            Ok(exe) => {
                let o = harness::run(&exe, &[], RUN_LIMIT);
                match &expected {
                    Some(e) if harness::compare(e, &o).is_err() => "WRONG-CANON".into(),
                    _ => "ok".into(),
                }
            }
            Err(_) => "WRONG-CANON".into(),
        }
    };
    row
}

/// L4 on one Rust output: no `unsafe` token anywhere, and no `allow` other
/// than the prelude's single `#![allow(arithmetic_overflow,
/// unconditional_panic)]`.
pub fn l4(rust: &str) -> Result<(), String> {
    let words = rust.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
    if words.into_iter().any(|w| w == "unsafe") {
        return Err("unsafe-token".into());
    }
    let allows = rust.matches("allow(").count();
    let prelude = rust
        .matches("#![allow(arithmetic_overflow, unconditional_panic)]")
        .count();
    if allows != 1 || prelude != 1 {
        return Err("extra-allow".into());
    }
    Ok(())
}

/// The programs of a corpus group, sorted.
pub fn programs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "cpp"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Runs the whole corpus (in parallel) and returns the rows in order.
pub fn run_corpus(corpus: &Path, work: &Path) -> Vec<Row> {
    let mut jobs: Vec<(String, PathBuf)> = Vec::new();
    for g in GROUPS {
        for p in programs(&corpus.join(g)) {
            jobs.push((g.to_string(), p));
        }
    }
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(16);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some((g, p)) = jobs.get(i) else { break };
                let row = run_program(g, p, &work.join(format!("p{i}")));
                results.lock().unwrap().insert(i, row);
            });
        }
    });
    results.into_inner().unwrap().into_values().collect()
}

/// The summary counts of a ledger.
pub fn summary(rows: &[Row]) -> String {
    let count = |f: &dyn Fn(&Row) -> bool| rows.iter().filter(|r| f(r)).count();
    let accepted = count(&|r| r.subset == "in");
    format!(
        "{} programs: {} rewritten with the same behaviour ({} needed no change), {} in the subset, \
         {} with Rust that behaves identically (L2), {} round trips exact (L1), {} rejected with findings",
        rows.len(),
        count(&|r| r.reg == "same" || r.reg == "unchanged"),
        count(&|r| r.reg == "unchanged"),
        accepted,
        count(&|r| r.rust == "same"),
        count(&|r| r.l1 == "ok"),
        count(&|r| r.subset == "out"),
    )
}

/// Renders a ledger file.
pub fn render(rows: &[Row]) -> String {
    let mut s = String::new();
    s.push_str("# charybdis C++ ledger (see crates/charybdis-cxx/src/ledger.rs)\n");
    s.push_str("# name orig reg subset rust(L2) l1 blocker\n");
    writeln!(s, "# {}", summary(rows)).unwrap();
    for r in rows {
        writeln!(s, "{}", r.line()).unwrap();
    }
    s
}

/// Compares fresh rows with a recorded ledger. Returns the report and
/// whether the check passed. With `update`, writes the ledger unless a row
/// is unrecordable.
pub fn check(
    corpus: &Path,
    ledger: &Path,
    work: &Path,
    update: bool,
) -> Result<(String, bool), String> {
    let rows = run_corpus(corpus, work);
    let mut report = String::new();
    let mut ok = true;
    for r in &rows {
        if let Some(why) = r.unrecordable() {
            writeln!(report, "{}: {why}  [{}]", r.name, r.line()).unwrap();
            ok = false;
        }
        if r.name.starts_with("reject/") {
            let src = corpus.join(format!("{}.cpp", r.name));
            let want = std::fs::read_to_string(&src)
                .ok()
                .and_then(|t| expected_rule(&t));
            match want {
                Some(rule) if r.subset == "out" && r.blocker.split('*').next() == Some(&rule) => {}
                Some(rule) => {
                    // The expected rule must be among the findings; the
                    // first is what the row records, so check them all.
                    let all = cxx_import::import(&src).err().unwrap_or_default();
                    if !all.iter().any(|d| d.rule == rule) {
                        writeln!(
                            report,
                            "{}: expected a finding {rule}, got [{}]",
                            r.name,
                            all.iter()
                                .map(|d| d.rule.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                        .unwrap();
                        ok = false;
                    }
                }
                None => {
                    writeln!(report, "{}: no `// expect: RULE` first line", r.name).unwrap();
                    ok = false;
                }
            }
        }
    }
    let recorded: BTreeMap<String, Row> = std::fs::read_to_string(ledger)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(Row::parse)
        .map(|r| (r.name.clone(), r))
        .collect();
    let fresh: BTreeMap<String, &Row> = rows.iter().map(|r| (r.name.clone(), r)).collect();
    let mut drift = false;
    for r in &rows {
        match recorded.get(&r.name) {
            Some(old) if old == r => {}
            Some(old) => {
                writeln!(report, "changed: {}\n    now: {}", old.line(), r.line()).unwrap();
                drift = true;
            }
            None => {
                writeln!(report, "not recorded: {}", r.line()).unwrap();
                drift = true;
            }
        }
    }
    for name in recorded.keys() {
        if !fresh.contains_key(name) {
            writeln!(report, "recorded but missing from the corpus: {name}").unwrap();
            drift = true;
        }
    }
    if update && ok {
        std::fs::write(ledger, render(&rows)).map_err(|e| e.to_string())?;
        writeln!(report, "ledger updated").unwrap();
    } else if drift {
        ok = false;
    }
    writeln!(report, "{}", summary(&rows)).unwrap();
    Ok((report, ok))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str) -> Row {
        Row {
            name: name.into(),
            orig: "exit0:01234567".into(),
            reg: "same".into(),
            subset: "in".into(),
            rust: "same".into(),
            l1: "ok".into(),
            blocker: "-".into(),
        }
    }

    #[test]
    fn rows_round_trip_through_their_line() {
        let r = row("s0/a");
        assert_eq!(Row::parse(&r.line()), Some(r));
        assert_eq!(Row::parse("too few fields"), None);
    }

    #[test]
    fn behaviour_differences_can_never_be_recorded() {
        assert!(row("x").unrecordable().is_none());
        for (field, bad) in [
            ("reg", "MISCOMPILE"),
            ("rust", "WRONG"),
            ("rust", "UNSAFE"),
            ("l1", "FAIL"),
            ("l1", "WRONG-CANON"),
        ] {
            let mut r = row("x");
            match field {
                "reg" => r.reg = bad.into(),
                "rust" => r.rust = bad.into(),
                _ => r.l1 = bad.into(),
            }
            assert!(r.unrecordable().is_some(), "{bad}");
        }
    }

    #[test]
    fn l4_finds_unsafe_and_extra_allows() {
        let ok = "#![allow(arithmetic_overflow, unconditional_panic)]\nfn f() {}\n";
        assert!(l4(ok).is_ok());
        assert!(l4(&format!("{ok}fn g() {{ unsafe {{}} }}")).is_err());
        assert!(l4(&format!("{ok}#[allow(dead_code)]\nfn g() {{}}")).is_err());
        assert!(l4("fn f() {}").is_err());
        // A word that merely contains it is no token.
        assert!(l4(&format!("{ok}fn not_unsafe_x() {{}}")).is_ok());
    }

    #[test]
    fn expected_rule_is_read_from_the_first_line() {
        assert_eq!(
            expected_rule("// expect: R-CXX-POINTER\nint main() {}"),
            Some("R-CXX-POINTER".into())
        );
        assert_eq!(expected_rule("int main() {}"), None);
    }

    #[test]
    fn outputs_are_hashed_stably() {
        assert_eq!(hash(b""), "811c9dc5");
        assert_ne!(hash(b"a"), hash(b"b"));
        let o = Outcome {
            stdout: b"hi\n".to_vec(),
            code: Some(3),
            signal: None,
            timed_out: false,
            stderr: vec![],
        };
        assert!(behaviour(&o).starts_with("exit3:"));
        let o = Outcome {
            stdout: vec![],
            code: None,
            signal: Some(6),
            timed_out: false,
            stderr: vec![],
        };
        assert_eq!(behaviour(&o), "sig6:811c9dc5");
    }
}
