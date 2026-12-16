//! Replays every checked-in `import_tu` fuzz seed through the same pipeline as
//! `fuzz/fuzz_targets/import_tu.rs` so fuzz regressions are caught by
//! `cargo test`.

use charybdis_frontend::{import::import_tu, link::link};
use charybdis_ir::print;
use charybdis_passes::{check::check, pipeline::regularize};
use std::path::Path;

fn run_import_tu_seed(path: &Path) {
    let data = std::fs::read(path).unwrap();
    let (&selector, json) = data.split_first().expect("non-empty seed");
    let json = core::str::from_utf8(json).expect("utf-8 JSON seed");
    let all_user = selector & 1 == 1;
    let is_user = move |f: &str| all_user || f == "t.c";
    let tu = import_tu(json, "t.c", &is_user)
        .unwrap_or_else(|e| panic!("{}: import_tu failed: {e}", path.display()));
    let (mut program, _diagnostics) = link("fuzz", vec![tu]);
    let _ = print::program(&program);
    let _ = check(&program);
    let _ = regularize(&mut program);
    let _ = print::program(&program);
}

#[test]
fn import_tu_fuzz_seeds_do_not_panic() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/corpus/import_tu");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let path = entry.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("seed-"))
        {
            count += 1;
            run_import_tu_seed(&path);
        }
    }
    assert!(
        count >= 5,
        "expected at least 5 import_tu seeds, got {count}"
    );
}
