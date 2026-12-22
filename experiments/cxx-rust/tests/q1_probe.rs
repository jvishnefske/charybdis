//! Q1 probe: the existing C-track front end (charybdis-frontend's importer
//! and charybdis-ir) on C++ input. The doc's finding, "clean on 0/75 of the
//! micro-corpus, so a C++-aware IR is mandatory", is re-measured here, and
//! the probe's own verdicts are pinned on small inputs. Runs `clang++`.

use cxx_rust_exp::q1_probe::{probe_c_frontend, probe_clang_json, CFrontendProbe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn source(name: &str, src: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cxx-rust-q1-{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("scratch dir");
    let f = d.join(name);
    std::fs::write(&f, src).expect("write source");
    f
}

fn micro_corpus() -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/cxx-subset-micro");
    let mut files = Vec::new();
    for g in std::fs::read_dir(&root).expect("micro corpus") {
        let g = g.expect("entry").path();
        let group = g.file_name().unwrap().to_string_lossy().into_owned();
        if !g.is_dir() || !group.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        for f in std::fs::read_dir(&g).expect("group") {
            let f = f.expect("entry").path();
            if f.extension().is_some_and(|x| x == "cpp") {
                files.push(f);
            }
        }
    }
    files.sort();
    files
}

#[test]
fn the_c_track_is_clean_on_none_of_the_micro_corpus() {
    let files = micro_corpus();
    assert_eq!(files.len(), 75, "15 groups x 5 programs");
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| {
                while let Some(f) = files.get(next.fetch_add(1, Ordering::SeqCst)) {
                    let r = probe_c_frontend(f);
                    results.lock().unwrap().push((f.clone(), r));
                }
            });
        }
    });
    for (f, r) in results.into_inner().unwrap() {
        let f = f.display();
        assert!(r.clang_json_ok && r.c_ir_import_ok, "{f}: {r:?}");
        assert!(!r.c_ir_clean, "{f}: unexpectedly clean");
        assert!(r.unsupported_count + r.unknown_type_count > 0, "{f}: {r:?}");
    }
}

#[test]
fn plain_c_in_a_cpp_file_is_clean() {
    let f = source(
        "clean.cpp",
        "int add(int a, int b) { return a + b; }\nint main() { return add(1, 2) - 3; }\n",
    );
    let r = probe_c_frontend(&f);
    assert_eq!(
        r,
        CFrontendProbe {
            clang_json_ok: true,
            c_ir_import_ok: true,
            c_ir_clean: true,
            unsupported_count: 0,
            unknown_type_count: 0,
        }
    );
}

/// Every C statement kind is walked. Even plain C has one gap when read as
/// C++: passing `struct P` by value is an implicit copy constructor
/// (`CXXConstructExpr`), which the C-track importer has no model for.
#[test]
fn every_c_statement_is_walked_and_cxx_nodes_are_counted() {
    let every = source(
        "every.cpp",
        r#"typedef int myint;
struct P { int x; int y; };
enum E { A, B };
int g = 3;
myint f(struct P p, int n) {
  int s = 0;
  for (int i = 0; i < n; i++) {
    if (i == 2) continue; else s += i;
    if (s > 100) break;
  }
  while (s > 50) s--;
  do { s++; } while (s < 0);
  switch (n) { case 1: s += 1; break; default: ; }
  if (s < 0) goto out;
  s += (int)sizeof(struct P);
out:
  return s + p.x;
}
int main() { struct P p = {1, 2}; return f(p, 4) == 0; }
"#,
    );
    let r = probe_c_frontend(&every);
    assert!(r.c_ir_import_ok && !r.c_ir_clean, "{r:?}");
    assert_eq!((r.unsupported_count, r.unknown_type_count), (1, 0), "{r:?}");

    let cxx = source(
        "cxx.cpp",
        "#include <vector>\nstruct S { std::vector<int> v; };\n\
         int main() { S s; s.v.push_back(1); try { throw 1; } catch (...) {} return 0; }\n",
    );
    let r = probe_c_frontend(&cxx);
    assert!(r.c_ir_import_ok && !r.c_ir_clean, "{r:?}");
    assert_eq!(r.unsupported_count, 3, "{r:?}");
}

#[test]
fn a_file_clang_cannot_parse_or_json_the_importer_cannot_read_stop_early() {
    let missing = Path::new("/nonexistent/q1/none.cpp");
    let r = probe_c_frontend(missing);
    assert!(
        !r.clang_json_ok && !r.c_ir_import_ok && !r.c_ir_clean,
        "{r:?}"
    );

    let bad = source("bad.cpp", "int main() { return }\n");
    assert!(!probe_c_frontend(&bad).clang_json_ok);

    let r = probe_clang_json("{", Path::new("x.cpp"));
    assert!(
        r.clang_json_ok && !r.c_ir_import_ok && !r.c_ir_clean,
        "{r:?}"
    );

    // A translation unit without user definitions is not clean either.
    let r = probe_clang_json(
        r#"{"kind":"TranslationUnitDecl","inner":[]}"#,
        Path::new("x.cpp"),
    );
    assert!(r.c_ir_import_ok && !r.c_ir_clean, "{r:?}");
}
