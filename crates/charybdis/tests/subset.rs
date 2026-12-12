//! CHK-1, CHK-2: `check-regular` accepts every accept sample and reports
//! the expected rule, at a real location, for every reject sample.
//! These tests run real clang (from the dev shell).

mod common;

/// One entry of corpus/subset/samples.txt.
struct Sample {
    /// `None` for accept samples, the expected rule for reject samples.
    rule: Option<String>,
    /// Sample name (file stem).
    name: String,
    /// C source.
    source: String,
}

/// Parses corpus/subset/samples.txt.
fn samples() -> Vec<Sample> {
    let text = std::fs::read_to_string(common::repo().join("corpus/subset/samples.txt")).unwrap();
    let mut out: Vec<Sample> = Vec::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("=== ") {
            let w: Vec<&str> = h.split_whitespace().collect();
            let (rule, name) = match w.as_slice() {
                ["accept", n] => (None, n),
                ["reject", r, n] => (Some(r.to_string()), n),
                _ => panic!("bad sample header: {line}"),
            };
            out.push(Sample {
                rule,
                name: name.to_string(),
                source: String::new(),
            });
        } else if let Some(s) = out.last_mut() {
            s.source.push_str(line);
            s.source.push('\n');
        }
    }
    out
}

/// Runs the CLI in-process.
fn run(args: &[&str]) -> (u8, String, String) {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    charybdis::run(&a)
}

#[test]
fn accept_samples_are_regular() {
    let dir = common::scratch("accept");
    let mut failures = Vec::new();
    for s in samples().iter().filter(|s| s.rule.is_none()) {
        let f = dir.join(format!("{}.c", s.name));
        std::fs::write(&f, &s.source).unwrap();
        let (code, out, err) = run(&["check-regular", f.to_str().unwrap()]);
        if code != 0 {
            failures.push(format!("{}: exit {code}\n{out}{err}", s.name));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn reject_samples_report_their_rule_with_a_location() {
    let dir = common::scratch("reject");
    let mut failures = Vec::new();
    let mut n = 0;
    for s in samples() {
        let Some(rule) = &s.rule else { continue };
        n += 1;
        let f = dir.join(format!("{}.c", s.name));
        std::fs::write(&f, &s.source).unwrap();
        let (code, out, err) = run(&["check-regular", f.to_str().unwrap()]);
        let tag = format!("[{rule}]");
        let located = out
            .lines()
            .any(|l| l.contains(&tag) && l.contains(&format!("{}.c:", s.name)));
        if code != 1 || !located {
            failures.push(format!("{} ({rule}): exit {code}\n{out}{err}", s.name));
        }
    }
    assert!(n >= 30, "only {n} reject samples");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// CHK-3: the recorded run of real Scylla (scripts/validate-subset.sh)
/// covers every sample, and Scylla translated every accept sample to Rust
/// that returns 0. Reject samples may have any outcome; the ones that
/// Scylla translates wrongly are the soundness rules.
#[test]
fn recorded_scylla_outcomes_match_the_samples() {
    let text =
        std::fs::read_to_string(common::repo().join("corpus/subset/scylla-outcomes.txt")).unwrap();
    let rows: Vec<Vec<&str>> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split_whitespace().collect())
        .collect();
    for s in samples() {
        let row = rows.iter().find(|r| r[2] == s.name).unwrap_or_else(|| {
            panic!(
                "{} has no recorded Scylla outcome; rerun scripts/validate-subset.sh",
                s.name
            )
        });
        match &s.rule {
            None => assert_eq!(row[3], "ok", "accept sample {} is not ok in Scylla", s.name),
            Some(rule) => assert_eq!(row[1], rule, "stale record for {}", s.name),
        }
    }
    for wrong in [
        "nested_break",
        "no_default",
        "effectful_lvalue",
        "bitnot_narrow",
        "continue_skips_increment",
        "memset_nonzero",
        "fortified_memcpy",
        "memset_float_count",
        "memset_after_declaration",
    ] {
        let row = rows.iter().find(|r| r[2] == wrong).unwrap();
        assert!(
            row[3].starts_with("wrong:"),
            "{wrong}: Scylla no longer miscompiles this ({}); revisit the rule",
            row[3]
        );
    }
}

#[test]
fn scylla_unit_tests_pass_through_the_checker() {
    // Scylla's own unit tests (corpus/scylla-unit, Apache-2.0) are regular.
    let dir = common::repo().join("corpus/scylla-unit");
    let mut failures = Vec::new();
    let mut n = 0;
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "c") {
            continue;
        }
        n += 1;
        let (code, out, err) = run(&["check-regular", p.to_str().unwrap()]);
        if code != 0 {
            failures.push(format!("{}: exit {code}\n{out}{err}", p.display()));
        }
    }
    assert_eq!(n, 9);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
