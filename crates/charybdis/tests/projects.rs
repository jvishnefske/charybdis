//! PRJ-1, PRJ-2: real multi-file projects go through the front end and
//! through every rewrite pass without a change in behaviour.
//!
//! The projects are unmodified upstream sources pinned as flake inputs:
//! bzip2 1.0.8 (a program) and zlib 1.3.2 (a library, driven by its own
//! `test/example.c` and `test/minigzip.c`). The translation units are
//! discovered from `make -n` output, linked into one program and written
//! back as C twice: as linked (`emit`) and after all rewrite passes
//! (`regularize --partial`). Both files are built with clang and must do
//! exactly what the original build does on every scenario.
//!
//! Each row of corpus/ledger/projects.txt records how many findings stand
//! between a project and the Scylla subset. It is a two-way ratchet like
//! the program ledgers; update it with `./scripts/ledger.sh --update`.

mod common;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A project and how to exercise it.
struct Spec {
    name: &'static str,
    /// Environment variable that holds the source directory.
    source_var: &'static str,
    /// Translation units of the project, without `.c`.
    units: &'static [&'static str],
    /// Compiler flags of every unit, as its Makefile passes them.
    flags: &'static [&'static str],
    /// The lines the merged file must begin with after its banner: the
    /// feature-test macros of the units.
    defines: &'static [&'static str],
    /// Programs outside the project that are linked against it, relative to
    /// the source directory, without `.c`. Empty when the project has its
    /// own `main`.
    drivers: &'static [&'static str],
    scenarios: Vec<Scenario>,
}

/// One run: which executable, its arguments and its standard input.
struct Scenario {
    name: &'static str,
    /// Driver, or `""` for the project's own program.
    exe: &'static str,
    args: &'static [&'static str],
    stdin: Input,
    /// What the original build must do, so that the comparison is not
    /// between three programs that all fail the same way.
    expect: Expect,
}

enum Expect {
    /// Exit code 0.
    Success,
    /// Exit code 0 and exactly this output.
    Stdout(Vec<u8>),
    /// A non-zero exit code.
    Failure,
}

enum Input {
    Bytes(Vec<u8>),
    /// What the original build printed in an earlier scenario, cut to the
    /// given number of percent.
    OutputOf(&'static str, usize),
}

fn cli(args: &[&str]) -> (u8, String, String) {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    charybdis::run(&a)
}

/// What a run did: stdout and exit code. `None` when it did not finish.
type Behaviour = Option<(Vec<u8>, Option<i32>)>;

/// Runs `exe` in a fresh directory of its own (some programs write files).
fn behaviour(exe: &Path, args: &[&str], input: &[u8]) -> Behaviour {
    let cwd = exe.with_extension("cwd");
    let _ = std::fs::remove_dir_all(&cwd);
    std::fs::create_dir_all(&cwd).unwrap();
    let mut child = Command::new(exe)
        .current_dir(&cwd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let data = input.to_vec();
    // A program that stops reading early closes the pipe: not an error here.
    let writer = std::thread::spawn(move || drop(stdin.write_all(&data)));
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait().unwrap() {
            Some(s) => break s,
            None if start.elapsed() > Duration::from_secs(120) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    writer.join().unwrap();
    Some((reader.join().unwrap(), status.code()))
}

/// Builds `exe` from groups of sources, each group compiled with its own
/// flags. At `-O0`: nothing is inlined away, so a function the output
/// fails to define is a link error here.
fn build(dir: &Path, groups: &[(&[PathBuf], &[&str])], exe: &str) -> PathBuf {
    let clang = charybdis_frontend::clang();
    let mut objects = Vec::new();
    for (sources, flags) in groups {
        for source in *sources {
            let object = dir.join(format!("{exe}-{}.o", objects.len()));
            let status = Command::new(&clang)
                .current_dir(dir)
                .args(["-w", "-O0", "-c"])
                .args(*flags)
                .arg(source)
                .arg("-o")
                .arg(&object)
                .status()
                .unwrap();
            assert!(
                status.success(),
                "clang could not compile {} for {exe}",
                source.display()
            );
            objects.push(object);
        }
    }
    let out = dir.join(exe);
    let status = Command::new(&clang)
        .args(&objects)
        .arg("-o")
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success(), "clang could not link {exe}");
    out
}

/// 300 kB that compress in several blocks: text-like runs mixed with
/// pseudo-random bytes (a fixed linear congruential sequence).
fn sample_input() -> Vec<u8> {
    let mut v = Vec::new();
    let mut x: u32 = 12345;
    while v.len() < 300_000 {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let run = 1 + (x >> 16) % 40;
        if (x >> 8) & 3 == 0 {
            for _ in 0..run {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                v.push((x >> 16) as u8);
            }
        } else {
            let word = format!("block{} ", (x >> 20) % 97);
            for _ in 0..run {
                v.extend_from_slice(word.as_bytes());
            }
        }
    }
    v
}

fn findings(report: &str) -> usize {
    report.lines().filter(|l| l.contains(": [R-")).count()
}

fn copy(from: &Path, to: &Path) {
    // Not `fs::copy`: the nix store is read-only and so would the copy be.
    std::fs::write(to, std::fs::read(from).unwrap()).unwrap();
}

/// Runs every stage for one project and checks its ledger row.
fn check(spec: &Spec) {
    let var = spec.source_var;
    let src = PathBuf::from(
        std::env::var(var).unwrap_or_else(|_| panic!("{var} is not set: run inside `nix develop`")),
    );
    // The project's files go to `p/`; drivers, outputs and executables stay
    // beside it, so only the project's own units are project code.
    let work = common::scratch(spec.name);
    let dir = work.join("p");
    std::fs::create_dir_all(&dir).unwrap();
    for entry in std::fs::read_dir(&src).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|x| x == "c" || x == "h") {
            copy(&path, &dir.join(entry.file_name()));
        }
    }
    let d = dir.to_str().unwrap();

    // The compilation database comes from what `make -n -w` prints.
    let mut log = format!("make: Entering directory '{d}'\n");
    for unit in spec.units {
        log.push_str(&format!(
            "gcc -Wall -O2 -g {} -c {unit}.c\n",
            spec.flags.join(" ")
        ));
    }
    log.push_str("ar rc lib.a *.o\n");
    let log_file = work.join("make.log");
    std::fs::write(&log_file, log).unwrap();
    let (code, db, err) = cli(&["compdb", log_file.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    std::fs::write(dir.join("compile_commands.json"), db).unwrap();

    // Front end: the linked program as one file.
    let (code, merged, err) = cli(&["emit", d]);
    assert_eq!(code, 0, "{err}");
    let merged_file = work.join("merged.c");
    let top: Vec<&str> = merged.lines().skip(1).take(spec.defines.len()).collect();
    assert_eq!(top, spec.defines, "feature-test macros of the merged file");
    std::fs::write(&merged_file, merged).unwrap();

    // Checker before, rewrite passes, checker after.
    let (code, before, err) = cli(&["check-regular", d]);
    assert_eq!(code, 1, "{err}");
    let out = work.join("out");
    let (code, after, err) = cli(&["regularize", d, "-o", out.to_str().unwrap(), "--partial"]);
    assert_eq!(code, 1, "{err}");
    let mut rewritten = vec![out.join(format!("{}.c", charybdis::out::module_name("p")))];
    let runtime = out.join("charybdis_rt.c");
    if runtime.is_file() {
        rewritten.push(runtime);
    }
    let original: Vec<PathBuf> = spec
        .units
        .iter()
        .map(|u| dir.join(format!("{u}.c")))
        .collect();

    // One executable per driver, or one for the project's own `main`, each
    // built from the original units, the merged file and the rewritten file.
    let include = format!("-I{d}");
    let mut flags: Vec<&str> = spec.flags.to_vec();
    flags.push(&include);
    let programs: Vec<(&str, Vec<PathBuf>)> = if spec.drivers.is_empty() {
        vec![("", Vec::new())]
    } else {
        spec.drivers
            .iter()
            .map(|name| {
                let file = work.join(format!("{}.c", name.replace('/', "_")));
                copy(&src.join(format!("{name}.c")), &file);
                (*name, vec![file])
            })
            .collect()
    };
    // The original units and the drivers get the project's flags. The
    // merged and the rewritten file get none: what the units were compiled
    // with has to be in the file itself.
    let mut exes: BTreeMap<&str, [PathBuf; 3]> = BTreeMap::new();
    for (name, driver) in &programs {
        let stem = format!("exe-{}", name.replace('/', "_"));
        let make = |sources: &[PathBuf], own_flags: &[&str], kind: &str| {
            build(
                &work,
                &[(sources, own_flags), (driver.as_slice(), &flags)],
                &format!("{stem}-{kind}"),
            )
        };
        exes.insert(
            name,
            [
                make(&original, &flags, "original"),
                make(std::slice::from_ref(&merged_file), &[], "merged"),
                make(&rewritten, &[], "rewritten"),
            ],
        );
    }

    let mut outputs: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    let mut failures = Vec::new();
    for s in &spec.scenarios {
        let [original, merged, rewritten] = &exes[s.exe];
        let stdin = match &s.stdin {
            Input::Bytes(b) => b.clone(),
            Input::OutputOf(earlier, percent) => {
                let o = &outputs[earlier];
                o[..o.len() * percent / 100].to_vec()
            }
        };
        let expected = behaviour(original, s.args, &stdin);
        let Some((stdout, code)) = &expected else {
            panic!("{}: the original did not finish", s.name)
        };
        let as_expected = match &s.expect {
            Expect::Success => *code == Some(0),
            Expect::Stdout(bytes) => *code == Some(0) && stdout == bytes,
            Expect::Failure => code.is_some_and(|c| c != 0),
        };
        assert!(
            as_expected,
            "{}: the original build misbehaves (exit {code:?})",
            s.name
        );
        outputs.insert(s.name, stdout.clone());
        if behaviour(merged, s.args, &stdin) != expected {
            failures.push(format!("merged C differs on `{}`", s.name));
        }
        if behaviour(rewritten, s.args, &stdin) != expected {
            failures.push(format!("rewritten C differs on `{}`", s.name));
        }
    }
    // A behaviour difference is a miscompile: it fails here and can never
    // be recorded.
    assert!(failures.is_empty(), "MISCOMPILE: {}", failures.join("; "));

    // PRJ-5: the per-function report, and what real Scylla and rustc make
    // of every function it calls translatable.
    let project = charybdis_frontend::project::open(&dir, &[]).unwrap();
    let (program, diags) = charybdis_frontend::load(&project).unwrap();
    assert!(diags.is_empty(), "{diags:?}");
    let report = charybdis::report::analyse(&program);
    let (regular, rewritable, blocked) = charybdis::report::totals(&report);
    assert_eq!(regular + rewritable + blocked, report.len());
    let slices = slice_rows(spec.name, &program, &report, &work);
    let _ = std::fs::remove_dir_all(&work);

    let row = format!(
        "{} {} equiv equiv {} {} {} {regular} {rewritable}",
        spec.name,
        spec.units.len(),
        findings(&before),
        findings(&after),
        report.len(),
    );
    record(
        "projects.txt",
        "# charybdis project ledger (crates/charybdis/tests/projects.rs)\n\
         # name units merged-c rewritten-c findings-before findings-after \
         functions regular-as-written regular-after-rewriting\n",
        spec.name,
        vec![row],
    );
    record(
        "slices.txt",
        "# functions `charybdis report` calls translatable, each with everything it calls\n\
         # project function verdict rust-stage   (ok: Scylla accepts the slice and rustc \
         builds it; ?: not run with Scylla yet)\n",
        spec.name,
        slices,
    );
}

/// One row per translatable function: `project function verdict rust`.
/// With Scylla (`CHARYBDIS_E2E=1`) the Rust stage is run; without it the
/// recorded stage is carried over for a function whose verdict did not
/// change, and is `?` for one that is new.
fn slice_rows(
    project: &str,
    program: &charybdis_ir::Program,
    report: &[charybdis::report::FunctionReport],
    work: &Path,
) -> Vec<String> {
    use charybdis::report::Verdict;
    let with_scylla = std::env::var("CHARYBDIS_E2E").is_ok_and(|v| v == "1");
    let recorded = std::fs::read_to_string(common::repo().join("corpus/ledger/slices.txt"))
        .unwrap_or_default();
    let mut rows = Vec::new();
    for f in report {
        let verdict = match f.verdict {
            Verdict::Regular => "regular",
            Verdict::Rewritable => "rewritable",
            Verdict::Blocked(_) => continue,
        };
        let key = format!("{project} {} {verdict} ", f.name);
        let rust = if with_scylla {
            rust_stage(program, &f.name, work).to_string()
        } else {
            recorded
                .lines()
                .find_map(|l| l.strip_prefix(&key))
                .unwrap_or("?")
                .to_string()
        };
        rows.push(format!("{key}{rust}"));
    }
    rows.sort();
    rows
}

/// What `regularize --entry <function>` writes, through real Scylla and
/// rustc (as a library crate: a slice has no `main` to run).
fn rust_stage(program: &charybdis_ir::Program, function: &str, work: &Path) -> &'static str {
    let mut slice = charybdis_passes::slice::slice(program, function).unwrap();
    slice.name = function.to_string();
    let rewritten = charybdis_passes::pipeline::regularize(&mut slice);
    assert!(rewritten.remaining.is_empty(), "{function} is not regular");
    let out = work.join(format!("slice-{function}"));
    let module = charybdis::out::write_project(&slice, rewritten.uses_runtime, &out).unwrap();
    let quiet = |c: &mut Command| {
        c.stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    let mut scylla = Command::new("scylla");
    scylla
        .current_dir(&out)
        .args(charybdis::out::scylla_args(&module));
    if !quiet(&mut scylla) || !out.join(format!("rust/src/{module}.rs")).is_file() {
        return "scylla-reject";
    }
    let mut rustc = Command::new("rustc");
    rustc
        .args([
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "-A",
            "warnings",
            "-o",
        ])
        .arg(out.join("slice.rlib"))
        .arg(out.join("rust/src/lib.rs"));
    if quiet(&mut rustc) {
        "ok"
    } else {
        "rustc-reject"
    }
}

/// Checks the rows of one project against a ledger file, or records them
/// when `CHARYBDIS_UPDATE_LEDGER=1`.
fn record(file: &str, header: &str, project: &str, rows: Vec<String>) {
    // The projects run as parallel tests and share the ledger files.
    static LEDGER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LEDGER.lock().unwrap_or_else(|e| e.into_inner());
    let path = common::repo().join("corpus/ledger").join(file);
    let recorded = std::fs::read_to_string(&path).unwrap_or_default();
    let of_project = |l: &&str| l.split(' ').next() == Some(project);
    if std::env::var("CHARYBDIS_UPDATE_LEDGER").is_ok_and(|v| v == "1") {
        let mut all: Vec<String> = recorded
            .lines()
            .filter(|l| !l.starts_with('#') && !of_project(l))
            .map(str::to_string)
            .collect();
        all.extend(rows);
        all.sort();
        std::fs::write(&path, format!("{header}{}\n", all.join("\n"))).unwrap();
        return;
    }
    let was: Vec<&str> = recorded.lines().filter(of_project).collect();
    assert_eq!(
        was, rows,
        "{file}: recorded (left) and measured (right) differ; \
         update with `nix develop .#e2e -c ./scripts/ledger.sh --update`"
    );
}

fn scenario(
    name: &'static str,
    exe: &'static str,
    args: &'static [&'static str],
    stdin: Input,
    expect: Expect,
) -> Scenario {
    Scenario {
        name,
        exe,
        args,
        stdin,
        expect,
    }
}

#[test]
fn bzip2() {
    let input = sample_input();
    check(&Spec {
        name: "bzip2",
        source_var: "BZIP2_SRC",
        units: &[
            "blocksort",
            "huffman",
            "crctable",
            "randtable",
            "compress",
            "decompress",
            "bzlib",
            "bzip2",
        ],
        flags: &["-D_FILE_OFFSET_BITS=64"],
        defines: &["#define _FILE_OFFSET_BITS 64"],
        drivers: &[],
        scenarios: vec![
            scenario(
                "compress",
                "",
                &["-c"],
                Input::Bytes(input.clone()),
                Expect::Success,
            ),
            scenario(
                "compress -1",
                "",
                &["-1", "-c"],
                Input::Bytes(input.clone()),
                Expect::Success,
            ),
            scenario(
                "compress -9",
                "",
                &["-9", "-c"],
                Input::Bytes(input.clone()),
                Expect::Success,
            ),
            scenario(
                "compress nothing",
                "",
                &["-c"],
                Input::Bytes(Vec::new()),
                Expect::Success,
            ),
            scenario(
                "decompress",
                "",
                &["-dc"],
                Input::OutputOf("compress", 100),
                Expect::Stdout(input.clone()),
            ),
            scenario(
                "test",
                "",
                &["-t"],
                Input::OutputOf("compress -9", 100),
                Expect::Success,
            ),
            scenario(
                "truncated",
                "",
                &["-dc"],
                Input::OutputOf("compress", 50),
                Expect::Failure,
            ),
            scenario(
                "garbage",
                "",
                &["-dc"],
                Input::Bytes(input[..5000].to_vec()),
                Expect::Failure,
            ),
        ],
    });
}

#[test]
fn zlib() {
    let input = sample_input();
    const GZ: &str = "test/minigzip";
    check(&Spec {
        name: "zlib",
        source_var: "ZLIB_SRC",
        units: &[
            "adler32", "crc32", "deflate", "infback", "inffast", "inflate", "inftrees", "trees",
            "zutil", "compress", "uncompr", "gzclose", "gzlib", "gzread", "gzwrite",
        ],
        flags: &[
            "-D_LARGEFILE64_SOURCE=1",
            "-DHAVE_UNISTD_H",
            "-DHAVE_STDARG_H",
        ],
        // gzguts.h adds the second one before its first include.
        defines: &[
            "#define _LARGEFILE64_SOURCE 1",
            "#define _LARGEFILE_SOURCE 1",
        ],
        drivers: &["test/example", GZ],
        scenarios: vec![
            // zlib's own self-test of every API group.
            scenario(
                "example",
                "test/example",
                &[],
                Input::Bytes(Vec::new()),
                Expect::Success,
            ),
            scenario(
                "gzip",
                GZ,
                &[],
                Input::Bytes(input.clone()),
                Expect::Success,
            ),
            scenario(
                "gzip -9",
                GZ,
                &["-9"],
                Input::Bytes(input.clone()),
                Expect::Success,
            ),
            scenario(
                "gzip -1",
                GZ,
                &["-1"],
                Input::Bytes(input.clone()),
                Expect::Success,
            ),
            scenario(
                "gunzip",
                GZ,
                &["-d"],
                Input::OutputOf("gzip", 100),
                Expect::Stdout(input.clone()),
            ),
            scenario(
                "gunzip -9",
                GZ,
                &["-d"],
                Input::OutputOf("gzip -9", 100),
                Expect::Stdout(input.clone()),
            ),
            scenario(
                "truncated",
                GZ,
                &["-d"],
                Input::OutputOf("gzip", 50),
                Expect::Success,
            ),
            scenario(
                "garbage",
                GZ,
                &["-d"],
                Input::Bytes(input[..5000].to_vec()),
                Expect::Success,
            ),
        ],
    });
}

/// The input the scenarios compress is the same on every run and varied
/// enough to exercise more than one coding path.
#[test]
fn sample_input_is_compressible_and_deterministic() {
    let a = sample_input();
    assert_eq!(a, sample_input());
    assert!(a.len() >= 300_000);
    let distinct: std::collections::BTreeSet<u8> = a.iter().copied().collect();
    assert!(distinct.len() > 200, "not enough byte variety");
}

/// One Makefile often builds several programs (Lua: `lua` and `luac`).
/// Linked together they define `main` twice; the finding says what to do,
/// and `--exclude` does it.
#[test]
fn a_build_with_two_programs_is_reported_and_can_be_narrowed() {
    let dir = common::scratch("two-mains");
    std::fs::write(dir.join("lib.c"), "int twice(int x) { return x + x; }\n").unwrap();
    std::fs::write(
        dir.join("tool.c"),
        "int twice(int x);\nint main(void) { return twice(2) - 4; }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("other.c"),
        "int twice(int x);\nint main(void) { return twice(3) - 6; }\n",
    )
    .unwrap();
    let d = dir.to_str().unwrap();

    let (code, out, _) = cli(&["check-regular", d]);
    assert_eq!(code, 1);
    let finding = out.lines().find(|l| l.contains("[R-DUPDEF]")).unwrap();
    assert!(finding.contains("`main` is also defined at"), "{finding}");
    assert!(finding.contains("--exclude <file>"), "{finding}");

    let (code, out, err) = cli(&["check-regular", d, "--exclude", "other.c"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("regular: 2 function(s)"), "{out}");

    // The other program, written as one C file that still has both
    // functions.
    let (code, merged, err) = cli(&["emit", d, "--exclude", "tool.c"]);
    assert_eq!(code, 0, "{err}");
    assert!(merged.contains("twice(3) - 6") && merged.contains("return x + x;"));

    let (code, _, err) = cli(&["check-regular", d, "--exclude", "missing.c"]);
    assert_eq!(code, 2);
    assert!(err.contains("--exclude missing.c: no translation unit has that path"));
    let (code, _, err) = cli(&["check-regular", d, "--exclude"]);
    assert_eq!(code, 2);
    assert!(err.contains("--exclude needs a file"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `strerror_r` returns `int` by default and `char *` under `_GNU_SOURCE`;
/// tested against 0, the two print different things. The program reports
/// which one it was compiled against.
const STRERROR_PROBE: &str = "#include <string.h>\n\
    #include <errno.h>\n\
    int probe(void) {\n\
    \x20 char buf[64] = \"?\";\n\
    \x20 if (strerror_r(EINVAL, buf, sizeof buf) != 0) return 1;\n\
    \x20 return buf[0] == 'I' ? 0 : 2;\n\
    }\n";

/// FE-8: a feature-test macro defined after the first system include has
/// no effect on the C library, so the merged file must not define it
/// before its includes.
#[test]
fn a_feature_macro_defined_too_late_is_not_moved_to_the_top() {
    let work = common::scratch("late-macro");
    let dir = work.join("p");
    std::fs::create_dir_all(&dir).unwrap();
    let source = format!(
        "#include <stdio.h>\n#define _GNU_SOURCE\n{STRERROR_PROBE}\
         int main(void) {{ return probe(); }}\n"
    );
    std::fs::write(dir.join("a.c"), source).unwrap();
    let (code, merged, err) = cli(&["emit", dir.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    assert!(!merged.contains("_GNU_SOURCE"), "{merged}");
    let merged_file = work.join("merged.c");
    std::fs::write(&merged_file, merged).unwrap();
    let original = build(&work, &[(&[dir.join("a.c")], &[])], "original");
    let again = build(&work, &[(&[merged_file], &[])], "merged");
    let expected = behaviour(&original, &[], b"");
    assert_eq!(expected, Some((Vec::new(), Some(0))), "the XSI strerror_r");
    assert_eq!(behaviour(&again, &[], b""), expected);
    let _ = std::fs::remove_dir_all(&work);
}

/// FE-8: when units disagree on a feature-test macro and a function the
/// program calls is declared differently because of it, the merged file
/// cannot be right for both. That is a finding, never silent output.
#[test]
fn units_that_see_a_libc_function_differently_are_reported() {
    let dir = common::scratch("macro-conflict");
    // Only b.c includes <string.h>, so no two units declare `strerror_r`
    // differently: the mismatch shows only when the merged file, which
    // defines `_GNU_SOURCE` for a.c's sake, is parsed again.
    std::fs::write(
        dir.join("a.c"),
        "#define _GNU_SOURCE\n#include <stdlib.h>\nint probe(void);\n\
         int main(void) { return probe() + abs(0); }\n",
    )
    .unwrap();
    std::fs::write(dir.join("b.c"), STRERROR_PROBE).unwrap();
    let d = dir.to_str().unwrap();
    let (code, out, _) = cli(&["check-regular", d]);
    assert_eq!(code, 1);
    let finding = out
        .lines()
        .find(|l| l.contains("[R-DECL-MISMATCH]"))
        .unwrap_or_else(|| panic!("no finding in:\n{out}"));
    assert!(
        finding.contains("`strerror_r` is `int (int, char *, "),
        "{finding}"
    );
    assert!(finding.contains("and `char *(int, char *, "), "{finding}");
    // Nothing is written.
    let (code, merged, err) = cli(&["emit", d]);
    assert_eq!((code, merged.as_str()), (2, ""));
    assert!(err.contains("[R-DECL-MISMATCH]"));

    // Both units include <string.h>: the linker sees the two declarations.
    std::fs::write(
        dir.join("a.c"),
        "#define _GNU_SOURCE\n#include <string.h>\nint probe(void);\n\
         int main(void) { char b[8]; return probe() + (strerror_r(0, b, 8) == b); }\n",
    )
    .unwrap();
    let (code, out, _) = cli(&["check-regular", d]);
    assert_eq!(code, 1);
    assert!(
        out.contains("[R-DECL-MISMATCH] `strerror_r` is declared with another type at"),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// RPT-1, RPT-2: `report` judges each function with everything it calls,
/// and `--entry` writes out exactly the slice the report judged.
#[test]
fn report_and_entry_agree_on_what_can_be_translated() {
    let work = common::scratch("report");
    let dir = work.join("p");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lib.c"),
        "typedef struct { int lo; int hi; } range;\n\
         static int clamp(range r, int v) { if (v > r.hi) { return r.hi; } return v; }\n\
         int scale(int v) {\n\
         \x20 range r = { 0, 9 };\n\
         \x20 switch (v) { case 1: return 10; }\n\
         \x20 return clamp(r, v);\n\
         }\n\
         const char *name(void) { return \"x\"; }\n\
         int user(void) { return name()[0] + scale(1); }\n",
    )
    .unwrap();
    let d = dir.to_str().unwrap();

    let (code, text, err) = cli(&["report", d]);
    assert_eq!(code, 0, "{err}");
    let line = |start: &str| {
        text.lines()
            .find(|l| l.trim_start().starts_with(start))
            .unwrap_or_else(|| panic!("no line starting `{start}` in:\n{text}"))
    };
    assert_eq!(line("p:"), "p: 4 functions");
    assert!(line("in the subset as written").ends_with(" 1"));
    assert!(line("in the subset after rewriting").ends_with(" 1"));
    assert!(line("blocked").ends_with(" 2"));
    // `user` has no string of its own: it is blocked by what it calls.
    assert!(line("R-STRING").contains("    2  shape"), "{text}");
    assert!(line("scale").contains("2 function(s)") && line("scale").contains("after rewriting"));
    assert!(line("clamp").contains("1 function(s)") && line("clamp").contains("as written"));

    // The slice of `scale`: itself, `clamp`, the struct they use; no string.
    let out = work.join("out");
    let (code, said, err) = cli(&[
        "regularize",
        d,
        "--entry",
        "scale",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{said}{err}");
    let c = std::fs::read_to_string(out.join("scale.c")).unwrap();
    assert!(c.contains("int scale(int v)") && c.contains("clamp(") && c.contains("range"));
    assert!(!c.contains("name") && !c.contains("user"), "{c}");
    assert!(c.contains("default:"), "the rewrite ran on the slice:\n{c}");
    // A slice has no `main`: the crate that hosts Scylla's output is a library.
    let lib = std::fs::read_to_string(out.join("rust/src/lib.rs")).unwrap();
    assert!(lib.contains("pub mod scale;"));

    let (code, findings, _) = cli(&["check-regular", d, "--entry", "user"]);
    assert_eq!(code, 1);
    assert!(findings.contains("[R-STRING]"));
    let (code, _, err) = cli(&["check-regular", d, "--entry", "nowhere"]);
    assert_eq!(code, 2);
    assert!(err.contains("--entry nowhere: the project does not define that function"));
    let (code, _, err) = cli(&["check-regular", d, "--entry"]);
    assert_eq!(code, 2);
    assert!(err.contains("--entry needs a function"));
    let _ = std::fs::remove_dir_all(&work);
}

/// RPT-1: a slice must not say more than the program it was cut from. Three
/// programs whose slices once looked translatable and were not (found by
/// review): a reader of a global that another function writes, a function
/// that calls `main`, and `_main` in a program whose `main` calls it twice.
#[test]
fn a_slice_does_not_forget_the_rest_of_the_program() {
    let work = common::scratch("slice-soundness");
    let blocked = |name: &str, source: &str, function: &str, rule: &str| {
        let dir = work.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.c"), source).unwrap();
        let d = dir.to_str().unwrap();
        let (code, text, err) = cli(&["report", d]);
        assert_eq!(code, 0, "{err}");
        let ready = text.split("Translatable today").nth(1).unwrap_or("");
        assert!(
            !ready.lines().any(|l| l.trim_start().starts_with(function)),
            "{name}: `{function}` is listed as translatable:\n{text}"
        );
        let out = dir.join("out");
        let (code, said, _) = cli(&[
            "regularize",
            d,
            "--entry",
            function,
            "-o",
            out.to_str().unwrap(),
        ]);
        assert_eq!(code, 1, "{name}: {said}");
        assert!(said.contains(&format!("[{rule}]")), "{name}: {said}");
        assert!(!out.exists(), "{name}: something was written");
    };
    // `get` returns 11 in the program; with `counter` and `limits` as
    // constants of its slice it would return 2.
    blocked(
        "outside-writes",
        "#include <stdint.h>\n\
         static uint32_t counter = 0u;\n\
         static uint32_t limits[2] = { 1u, 2u };\n\
         void bump(void) { counter = counter + 1u; limits[1] = 9u; }\n\
         uint32_t get(void) { return counter + limits[1]; }\n\
         int main(void) { bump(); bump(); return (int)get() - 11; }\n",
        "get",
        "R-EXTERN-GLOBAL",
    );
    // With `main` as the only root, `wrapper` itself was removed from its
    // own slice and its findings with it.
    blocked(
        "calls-main",
        "#include <stdint.h>\n\
         int main(void) { return 0; }\n\
         int wrapper(const uint8_t *s) { if (s == 0) { return 1; } return main() + (int)s[0]; }\n",
        "wrapper",
        "R-NULL",
    );
    // `main` calls `_main` twice and expects 2 the second time.
    blocked(
        "underscore-main",
        "#include <stdint.h>\n\
         static uint32_t calls = 0u;\n\
         int _main(void) { calls = calls + 1u; return (int)calls; }\n\
         int main(void) { _main(); return _main() - 2; }\n",
        "_main",
        "R-GLOBAL-MUT",
    );
    let _ = std::fs::remove_dir_all(&work);
}

/// RW-8: the globals of a library function outlive each call. The state
/// pass once made them a local of the function, so that `next()` returned
/// 1 on every call, and reported the result as regular. A library keeps
/// its globals; the checker says why it is not regular.
#[test]
fn a_library_function_called_again_remembers_its_globals() {
    let work = common::scratch("library-state");
    let dir = work.join("p");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lib.c"),
        "static int calls;\n\
         int next(void) {\n\
         \x20 static int step = 2;\n\
         \x20 calls = calls + 1;\n\
         \x20 step = step + calls;\n\
         \x20 return step;\n\
         }\n",
    )
    .unwrap();
    let driver = work.join("driver.c");
    std::fs::write(
        &driver,
        "#include <stdio.h>\nint next(void);\n\
         int main(void) { int a = next(); int b = next(); int c = next();\n\
         \x20 printf(\"%d %d %d\\n\", a, b, c); return c; }\n",
    )
    .unwrap();
    let d = dir.to_str().unwrap();

    let out = work.join("out");
    let (code, report, err) = cli(&["regularize", d, "-o", out.to_str().unwrap()]);
    assert_eq!(code, 1, "{report}{err}");
    assert!(report.contains("[R-GLOBAL-MUT]"), "{report}");
    assert!(!out.exists(), "nothing is written while findings remain");

    let (code, _, err) = cli(&["regularize", d, "-o", out.to_str().unwrap(), "--partial"]);
    assert_eq!(code, 1, "{err}");
    let original = build(
        &work,
        &[(&[dir.join("lib.c"), driver.clone()], &[])],
        "original",
    );
    let rewritten = build(&work, &[(&[out.join("p.c"), driver], &[])], "rewritten");
    let expected = behaviour(&original, &[], b"");
    assert_eq!(expected, Some((b"3 5 8\n".to_vec(), Some(8))));
    assert_eq!(behaviour(&rewritten, &[], b""), expected);
    let _ = std::fs::remove_dir_all(&work);
}

/// System headers stay outside the project: nothing in them is checked and
/// none of their definitions is copied into the output.
#[test]
fn system_headers_are_never_project_code() {
    let dir = common::scratch("sys-headers");
    std::fs::write(
        dir.join("a.c"),
        "#include <stdio.h>\n#include <fcntl.h>\nint main(void) { return 0; }\n",
    )
    .unwrap();
    let d = dir.to_str().unwrap();
    let (code, out, err) = cli(&["check-regular", d]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, merged, err) = cli(&["emit", d]);
    assert_eq!(code, 0, "{err}");
    assert!(
        !merged.contains("struct _IO_FILE {"),
        "glibc internals in the output"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
