//! The C++ track's differential ledger over corpus/cxx (see
//! crates/charybdis-cxx/src/ledger.rs): every program gets exactly as far
//! as corpus/ledger/cxx.txt says, no stage changes behaviour, and every
//! reject sample keeps its rule. Update with `CHARYBDIS_UPDATE_LEDGER=1`
//! (`scripts/cxx-ledger.sh --update`).

use std::path::PathBuf;

#[test]
fn cxx_corpus_ledger() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let update = std::env::var("CHARYBDIS_UPDATE_LEDGER").is_ok_and(|v| v == "1");
    let work = std::env::temp_dir().join(format!("charybdis-cxx-ledger-{}", std::process::id()));
    let res = charybdis_cxx::ledger::check(
        &repo.join("corpus/cxx"),
        &repo.join("corpus/ledger/cxx.txt"),
        &work,
        update,
    );
    let _ = std::fs::remove_dir_all(&work);
    let (report, ok) = res.unwrap();
    println!("{report}");
    assert!(ok, "{report}");
}

/// The ratchet on a two-program corpus: recording, then every way a row
/// can disagree with the file (a change, a row not recorded, a recorded
/// row whose program is gone, a reject sample without its rule).
#[test]
fn the_ledger_is_a_two_way_ratchet() {
    use charybdis_cxx::ledger;
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = std::env::temp_dir().join(format!("charybdis-cxx-ratchet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let corpus = root.join("corpus");
    for g in ["s0", "reject"] {
        std::fs::create_dir_all(corpus.join(g)).unwrap();
    }
    std::fs::copy(
        repo.join("corpus/cxx/external/gcd_lcm.cpp"),
        corpus.join("s0/gcd_lcm.cpp"),
    )
    .unwrap();
    std::fs::copy(
        repo.join("corpus/cxx/reject/control_goto.cpp"),
        corpus.join("reject/control_goto.cpp"),
    )
    .unwrap();
    let file = root.join("ledger.txt");
    let work = root.join("work");

    // Nothing recorded yet: both rows are unrecorded progress.
    let (report, ok) = ledger::check(&corpus, &file, &work, false).unwrap();
    assert!(
        !ok && report.contains("not recorded: s0/gcd_lcm"),
        "{report}"
    );
    // Recorded, then the same run agrees.
    let (report, ok) = ledger::check(&corpus, &file, &work, true).unwrap();
    assert!(ok && report.contains("ledger updated"), "{report}");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("s0/gcd_lcm exit0:") && text.contains(" in same ok -"),
        "{text}"
    );
    assert!(
        text.contains("reject/control_goto") && text.contains("R-CXX-CONTROL"),
        "{text}"
    );
    assert!(text.contains("# 2 programs:"));
    let (_, ok) = ledger::check(&corpus, &file, &work, false).unwrap();
    assert!(ok);

    // A recorded row that differs fails (here: claims more than is true).
    std::fs::write(&file, text.replace(" in same ok -", " in WRONG ok -")).unwrap();
    let (report, ok) = ledger::check(&corpus, &file, &work, false).unwrap();
    assert!(!ok && report.contains("changed: s0/gcd_lcm"), "{report}");

    // A recorded program that is gone fails.
    std::fs::write(
        &file,
        format!("{text}s0/vanished exit0:00000000 unchanged in same ok -\n"),
    )
    .unwrap();
    let (report, ok) = ledger::check(&corpus, &file, &work, false).unwrap();
    assert!(
        !ok && report.contains("recorded but missing from the corpus: s0/vanished"),
        "{report}"
    );

    // A reject sample that does not name its rule, or names one it does
    // not produce, fails always, even when updating.
    let goto = corpus.join("reject/control_goto.cpp");
    let src = std::fs::read_to_string(&goto).unwrap();
    let body = src.split_once('\n').unwrap().1.to_string();
    std::fs::write(&goto, &body).unwrap();
    let (report, ok) = ledger::check(&corpus, &file, &work, true).unwrap();
    assert!(
        !ok && report.contains("no `// expect: RULE` first line"),
        "{report}"
    );
    std::fs::write(&goto, format!("// expect: R-CXX-UNION\n{body}")).unwrap();
    let (report, ok) = ledger::check(&corpus, &file, &work, true).unwrap();
    assert!(
        !ok && report.contains("expected a finding R-CXX-UNION"),
        "{report}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
