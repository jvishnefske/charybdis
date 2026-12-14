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
