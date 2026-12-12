//! `charybdis report`: how much of a project can become safe Rust today.
//!
//! A real project is not regular as a whole. The question that has an
//! answer is per function: is this function, with everything it calls and
//! names, inside the Scylla subset, as written or after the rewrite
//! passes? Each function is judged on its own slice
//! ([`charybdis_passes::slice`]), by the same pipeline and checker that
//! `regularize --entry <function>` runs, so a function reported as
//! translatable is one that command writes out without findings.

use charybdis_ir::Program;
use charybdis_passes::{check, pipeline, slice};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Rules that name something Scylla has no construct for (no null pointer,
/// no union, no call through a pointer, no C library). No rewrite of the
/// shape of the code removes them; the data or the interface would have to
/// change. Every other rule is about shape, which a rewrite pass can fix
/// in principle, whether or not one exists yet.
pub const TARGET_RULES: &[&str] = &[
    "R-NULL",
    "R-PTRCAST",
    "R-PTR-CMP",
    "R-UNION",
    "R-BITFIELD",
    "R-FNPTR",
    "R-FNPTR-CALL",
    "R-EXTERN-FN",
    "R-EXTERN-GLOBAL",
    "R-VARIADIC",
    "R-TYPE",
    "R-UNSUPPORTED",
];

/// What the pipeline makes of one function's slice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// In the subset as written.
    Regular,
    /// In the subset after the rewrite passes.
    Rewritable,
    /// Not in the subset; the rules of the findings that remain.
    Blocked(BTreeSet<String>),
}

/// One defined function of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionReport {
    /// Function name.
    pub name: String,
    /// `file:line` of its definition.
    pub at: String,
    /// Number of defined functions in its slice, itself included.
    pub slice: usize,
    /// Verdict on the slice.
    pub verdict: Verdict,
}

/// Judges every function the project defines.
pub fn analyse(p: &Program) -> Vec<FunctionReport> {
    let names: Vec<&str> = p.defined_functions().map(|f| f.name.as_str()).collect();
    let judge = |name: &str| -> Option<FunctionReport> {
        let f = p.function(name)?;
        let mut s = slice::slice(p, name)?;
        let size = s.defined_functions().count();
        let verdict = if check::check(&s).is_empty() {
            Verdict::Regular
        } else {
            let remaining = pipeline::regularize(&mut s).remaining;
            if remaining.is_empty() {
                Verdict::Rewritable
            } else {
                Verdict::Blocked(remaining.into_iter().map(|d| d.rule).collect())
            }
        };
        Some(FunctionReport {
            name: name.to_string(),
            at: format!("{}:{}", f.loc.file, f.loc.line),
            slice: size,
            verdict,
        })
    };
    // Each slice is independent; a large project has thousands.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = names.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = names
            .chunks(chunk)
            .map(|part| scope.spawn(|| part.iter().filter_map(|n| judge(n)).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a slice analysis panicked"))
            .collect()
    })
}

/// Number of functions that are regular as written, regular after
/// rewriting, and blocked.
pub fn totals(report: &[FunctionReport]) -> (usize, usize, usize) {
    let count = |want: fn(&Verdict) -> bool| report.iter().filter(|f| want(&f.verdict)).count();
    (
        count(|v| *v == Verdict::Regular),
        count(|v| *v == Verdict::Rewritable),
        count(|v| matches!(v, Verdict::Blocked(_))),
    )
}

/// The report as text.
pub fn render(project: &str, report: &[FunctionReport]) -> String {
    let mut out = String::new();
    let (regular, rewritable, blocked) = totals(report);
    writeln!(out, "{project}: {} functions", report.len()).unwrap();
    writeln!(out, "  in the subset as written      {regular:>5}").unwrap();
    writeln!(out, "  in the subset after rewriting {rewritable:>5}").unwrap();
    writeln!(out, "  blocked                       {blocked:>5}").unwrap();
    writeln!(
        out,
        "A function counts with everything it calls and names (its slice)."
    )
    .unwrap();

    let mut by_rule: BTreeMap<&str, usize> = BTreeMap::new();
    for f in report {
        if let Verdict::Blocked(rules) = &f.verdict {
            for r in rules {
                *by_rule.entry(r).or_default() += 1;
            }
        }
    }
    if !by_rule.is_empty() {
        writeln!(
            out,
            "\nWhat blocks them (functions whose slice still has the rule after rewriting):"
        )
        .unwrap();
        let mut rules: Vec<(&str, usize)> = by_rule.into_iter().collect();
        rules.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        for (rule, n) in rules {
            let kind = if TARGET_RULES.contains(&rule) {
                "target: Scylla has no construct for it"
            } else {
                "shape: a rewrite could remove it"
            };
            writeln!(out, "  {rule:<22}{n:>5}  {kind}").unwrap();
        }
    }

    let mut ready: Vec<&FunctionReport> = report
        .iter()
        .filter(|f| !matches!(f.verdict, Verdict::Blocked(_)))
        .collect();
    if !ready.is_empty() {
        writeln!(
            out,
            "\nTranslatable today with `regularize --entry <function>`, largest slice first:"
        )
        .unwrap();
        ready.sort_by(|a, b| b.slice.cmp(&a.slice).then(a.name.cmp(&b.name)));
        for f in ready {
            let how = if f.verdict == Verdict::Regular {
                "as written"
            } else {
                "after rewriting"
            };
            writeln!(
                out,
                "  {:<32}{:>4} function(s)  {how:<16}{}",
                f.name, f.slice, f.at
            )
            .unwrap();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(name: &str, slice: usize, verdict: Verdict) -> FunctionReport {
        FunctionReport {
            name: name.into(),
            at: format!("{name}.c:1"),
            slice,
            verdict,
        }
    }
    fn blocked(rules: &[&str]) -> Verdict {
        Verdict::Blocked(rules.iter().map(|r| r.to_string()).collect())
    }

    #[test]
    fn the_report_counts_verdicts_ranks_rules_and_lists_what_is_ready() {
        let report = [
            f("leaf", 1, Verdict::Regular),
            f("kernel", 3, Verdict::Rewritable),
            f("parse", 2, blocked(&["R-NULL", "R-GOTO"])),
            f("main", 9, blocked(&["R-NULL", "R-STRING"])),
        ];
        assert_eq!(totals(&report), (1, 1, 2));
        let text = render("demo", &report);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "demo: 4 functions");
        assert!(lines[1].ends_with("    1") && lines[2].ends_with("    1"));
        assert!(lines[3].ends_with("    2"));
        // Most common rule first, ties by name; each with its kind.
        let rules: Vec<&str> = lines
            .iter()
            .filter(|l| l.starts_with("  R-"))
            .copied()
            .collect();
        assert_eq!(rules.len(), 3);
        assert!(rules[0].starts_with("  R-NULL") && rules[0].contains("    2  target"));
        assert!(rules[1].starts_with("  R-GOTO") && rules[1].contains("    1  shape"));
        assert!(rules[2].starts_with("  R-STRING"));
        // Ready functions, largest slice first.
        let kernel = lines
            .iter()
            .position(|l| l.starts_with("  kernel"))
            .unwrap();
        let leaf = lines.iter().position(|l| l.starts_with("  leaf")).unwrap();
        assert!(kernel < leaf);
        assert!(lines[kernel].contains("after rewriting") && lines[kernel].contains("kernel.c:1"));
        assert!(lines[leaf].contains("as written"));
        assert!(!text.contains("  parse") && !text.contains("  main"));
    }

    #[test]
    fn a_project_with_nothing_ready_says_so_by_omission() {
        let text = render("x", &[f("main", 1, blocked(&["R-STRING"]))]);
        assert!(text.contains("blocked                           1"));
        assert!(!text.contains("Translatable today"));
        let none = render("empty", &[]);
        assert!(none.starts_with("empty: 0 functions"));
        assert!(!none.contains("What blocks them"));
    }
}
