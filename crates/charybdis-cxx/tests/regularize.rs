//! The proof of every cxx-regularize pass (docs/cxx-passes.md).
//!
//! Per pass, every case directory `tools/cxx-regularize/tests/<pass>/<case>/`
//! holds `input.cpp` and `expected.cpp` (and `findings.txt` when the pass
//! refuses something). The pass must turn the input into the expected file
//! byte for byte, report exactly the findings, change nothing when run
//! again, and, when the input is a whole program, the original and the
//! rewritten program built with clang++ -std=c++23 must print the same bytes
//! and end the same way. The composed test runs the whole pipeline to its
//! fixpoint on every program and checks the same law.
//!
//! The tool comes from `$CHARYBDIS_CXX_REGULARIZE` (set by the nix dev shell
//! and the flake's checks). `CXXR_BLESS=1` rewrites the expected files from
//! the tool's output: review the diff before committing it.

use charybdis_cxx::rewrite::{self, Options};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn tests_dir() -> PathBuf {
    repo().join("tools/cxx-regularize/tests")
}

fn runtime_dir() -> PathBuf {
    repo().join("crates/charybdis-cxx/runtime")
}

fn scratch(tag: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("cxxr-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cxx() -> String {
    std::env::var("CHARYBDIS_CXX").unwrap_or_else(|_| "clang++".to_string())
}

fn bless() -> bool {
    std::env::var_os("CXXR_BLESS").is_some()
}

/// How a program ended.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    stdout: Vec<u8>,
    code: Option<i32>,
    signal: Option<i32>,
}

fn build(src: &Path, exe: &Path) -> Result<(), String> {
    let out = Command::new(cxx())
        .args(["-std=c++23", "-w", "-O1", "-I"])
        .arg(runtime_dir())
        .arg(src)
        .arg("-o")
        .arg(exe)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", cxx()))?;
    if !out.status.success() {
        return Err(format!(
            "{} does not build:\n{}",
            src.display(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

fn run(exe: &Path) -> Result<Outcome, String> {
    let mut child = Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", exe.display()))?;
    let mut stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut buf);
        buf
    });
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{} did not finish in 30 s", exe.display()));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Ok(Outcome {
        stdout: reader.join().unwrap(),
        code: status.code(),
        signal: status.signal(),
    })
}

/// The behavioural law: both programs print the same bytes and end the
/// same way.
fn differential(original: &Path, rewritten: &Path) -> Result<(), String> {
    let work = scratch("diff");
    let a = work.join("original");
    let b = work.join("rewritten");
    build(original, &a)?;
    build(rewritten, &b)?;
    let oa = run(&a)?;
    let ob = run(&b)?;
    let _ = std::fs::remove_dir_all(&work);
    if oa != ob {
        return Err(format!(
            "behaviour differs:\n  original:  {:?} {:?} {:?}\n  rewritten: {:?} {:?} {:?}",
            String::from_utf8_lossy(&oa.stdout),
            oa.code,
            oa.signal,
            String::from_utf8_lossy(&ob.stdout),
            ob.code,
            ob.signal
        ));
    }
    Ok(())
}

fn is_program(src: &str) -> bool {
    src.contains("int main(")
}

fn findings_text(findings: &[charybdis_cxx::Finding]) -> String {
    let mut out = String::new();
    for f in findings {
        let mut f = f.clone();
        if let Some(name) = Path::new(&f.loc.0).file_name() {
            f.loc.0 = name.to_string_lossy().into_owned();
        }
        out.push_str(&f.to_string());
        out.push('\n');
    }
    out
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn check_case(pass: &str, case: &Path) -> Result<(), String> {
    let input = case.join("input.cpp");
    let expected = case.join("expected.cpp");
    let findings = case.join("findings.txt");
    let work = scratch(pass);
    let file = work.join("input.cpp");
    std::fs::copy(&input, &file).map_err(|e| e.to_string())?;
    std::fs::write(work.join("charybdis.hpp"), charybdis_cxx::CXX_RUNTIME).unwrap();
    let whole = !case.join("not-whole-program").exists();
    let flags = vec!["-std=c++23".to_string()];
    let first = rewrite::run_pass(pass, &file, &work, &flags, whole)?;
    let got = read(&file);
    let got_findings = findings_text(&first.findings);
    if bless() {
        std::fs::write(&expected, &got).unwrap();
        if got_findings.is_empty() {
            let _ = std::fs::remove_file(&findings);
        } else {
            std::fs::write(&findings, &got_findings).unwrap();
        }
    }
    let want = read(&expected);
    if got != want {
        return Err(format!(
            "output differs from expected.cpp (actual output in {})",
            file.display()
        ));
    }
    let want_findings = if findings.exists() {
        read(&findings)
    } else {
        String::new()
    };
    if got_findings != want_findings {
        return Err(format!(
            "findings differ:\n--- want\n{want_findings}--- got\n{got_findings}"
        ));
    }
    let again = rewrite::run_pass(pass, &file, &work, &flags, whole)?;
    if again.changes != 0 {
        return Err(format!(
            "not idempotent: a second run made {} changes:\n{}",
            again.changes,
            read(&file)
        ));
    }
    if is_program(&read(&input)) {
        differential(&input, &expected)?;
    }
    let _ = std::fs::remove_dir_all(&work);
    Ok(())
}

fn cases(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("input.cpp").exists())
        .collect();
    out.sort();
    out
}

fn check_pass(pass: &str) {
    let all = cases(&tests_dir().join(pass));
    assert!(!all.is_empty(), "no cases for pass {pass}");
    let failures: Vec<String> = all
        .iter()
        .filter_map(|c| {
            check_case(pass, c)
                .err()
                .map(|e| format!("{}: {e}", c.display()))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

macro_rules! pass_tests {
    ($($name:ident => $pass:literal),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                check_pass($pass);
            }
        )*

        /// Every pass the driver runs has a test here, and the tool knows
        /// exactly the driver's passes.
        #[test]
        fn every_pass_is_registered_and_tested() {
            let tested: Vec<&str> = vec![$($pass),*];
            let mut driver: Vec<&str> = rewrite::PASSES.to_vec();
            driver.sort();
            let mut t = tested.clone();
            t.sort();
            assert_eq!(driver, t, "rewrite::PASSES and the tested passes differ");
            let out = Command::new(rewrite::tool_path())
                .arg("--list-passes")
                .output()
                .expect("cxx-regularize (set CHARYBDIS_CXX_REGULARIZE)");
            assert!(out.status.success());
            let listed: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|l| l.split('\t').next().unwrap().to_string())
                .collect();
            assert_eq!(listed, driver, "the tool's passes and rewrite::PASSES differ");
        }
    };
}

pass_tests! {
    include => "include",
    comma => "comma",
    for_loops => "for",
    incdec => "incdec",
    default_args => "default-args",
    overloads => "overloads",
    auto => "auto",
    aliases => "aliases",
    uninit => "uninit",
    heap => "heap",
    span => "span",
    arrays => "arrays",
    outptr => "outptr",
    null => "null",
    casts => "casts",
    arith => "arith",
    int_types => "int-types",
    const_ => "const",
    templates => "templates",
}

/// Every program among the pass cases, and the pipeline cases, through the
/// whole pipeline to its fixpoint: it converges and keeps behaviour. The
/// pipeline cases are also golden.
#[test]
fn pipeline_reaches_a_fixpoint_and_keeps_behaviour() {
    let mut programs: Vec<(PathBuf, bool)> = Vec::new();
    for pass in rewrite::PASSES {
        for c in cases(&tests_dir().join(pass)) {
            if is_program(&read(&c.join("input.cpp"))) {
                programs.push((c, false));
            }
        }
    }
    for c in cases(&tests_dir().join("pipeline")) {
        programs.push((c, true));
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = AtomicUsize::new(0);
    let failures = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some((case, golden)) = programs.get(i) else {
                    break;
                };
                if let Err(e) = check_pipeline(case, *golden) {
                    failures
                        .lock()
                        .unwrap()
                        .push(format!("{}: {e}", case.display()));
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn check_pipeline(case: &Path, golden: bool) -> Result<(), String> {
    let input = case.join("input.cpp");
    let out = scratch("pipeline");
    let report = rewrite::regularize(&input, &out, &Options::default())?;
    if !report.converged {
        return Err(format!("no fixpoint after {} rounds", report.rounds));
    }
    let file = out.join("input.cpp");
    if !out.join("charybdis.hpp").exists() {
        return Err("charybdis.hpp not copied next to the output".to_string());
    }
    if golden {
        let got = read(&file);
        let got_findings = findings_text(&report.findings);
        if bless() {
            std::fs::write(case.join("expected.cpp"), &got).unwrap();
            std::fs::write(case.join("findings.txt"), &got_findings).unwrap();
        }
        if got != read(&case.join("expected.cpp")) {
            return Err(format!(
                "pipeline output differs from expected.cpp (actual output in {})",
                file.display()
            ));
        }
        let want_findings = read(&case.join("findings.txt"));
        if got_findings != want_findings {
            return Err(format!(
                "findings differ:\n--- want\n{want_findings}--- got\n{got_findings}"
            ));
        }
    }
    differential(&input, &file)?;
    let _ = std::fs::remove_dir_all(&out);
    Ok(())
}

/// The driver on a project: a compilation database with two units, one of
/// them in a subdirectory and including a project header.
#[test]
fn a_project_is_rewritten_unit_by_unit() {
    let d = scratch("project");
    std::fs::create_dir_all(d.join("src/lib")).unwrap();
    std::fs::write(d.join("src/lib/util.h"), "int twice(int x);\n").unwrap();
    std::fs::write(
        d.join("src/lib/util.cpp"),
        "#include \"util.h\"\nint twice(int x) { return x * 2; }\n",
    )
    .unwrap();
    std::fs::write(
        d.join("src/main.cpp"),
        "#include \"lib/util.h\"\nint main() { long r = twice(21); return r == 42 ? 0 : 1; }\n",
    )
    .unwrap();
    let dir = d.display();
    std::fs::write(
        d.join("compile_commands.json"),
        format!(
            r#"[{{"directory": "{dir}", "file": "src/main.cpp", "command": "clang++ -std=c++23 -Isrc -c src/main.cpp -o main.o"}},
               {{"directory": "{dir}", "file": "src/lib/util.cpp", "command": "clang++ -std=c++23 -c src/lib/util.cpp -o util.o"}}]"#
        ),
    )
    .unwrap();
    let out = d.join("out");
    let report = rewrite::regularize(&d, &out, &Options::default()).unwrap();
    assert!(report.converged);
    assert_eq!(report.files.len(), 2);
    assert!(out.join("src/charybdis.hpp").exists());
    assert!(out.join("src/lib/charybdis.hpp").exists());
    let main = read(&out.join("src/main.cpp"));
    assert!(main.starts_with("#include \"charybdis.hpp\"\n"), "{main}");
    assert!(main.contains("std::int64_t r"), "{main}");
    // A directory without a compilation database.
    assert!(rewrite::regularize(&d.join("nope"), &out, &Options::default()).is_err());
}
