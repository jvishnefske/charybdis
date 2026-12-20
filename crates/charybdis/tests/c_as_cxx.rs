//! C corpus rewrites to C++: every program in `corpus/programs` compiles as
//! C++ (both C++17 and C++23) after regularization and prints/exits the same
//! as the original C11 program.

mod common;

use charybdis::ledger::programs;
use std::path::Path;
use std::process::Command;

fn clang() -> String {
    std::env::var("CHARYBDIS_CLANG").unwrap_or_else(|_| "clang".into())
}

fn clangxx() -> String {
    std::env::var("CHARYBDIS_CLANGXX").unwrap_or_else(|_| "clang++".into())
}

fn run_bin(bin: &Path) -> (Vec<u8>, Option<i32>) {
    let out = Command::new(bin)
        .output()
        .unwrap_or_else(|e| panic!("run {}: {e}", bin.display()));
    (out.stdout, out.status.code())
}

fn build_orig_c(prog: &Path, exe: &Path) {
    let mut cmd = Command::new(clang());
    cmd.args(["-w", "-std=c11"]);
    if prog.is_dir() {
        cmd.arg("-I").arg(prog);
        let mut files: Vec<_> = std::fs::read_dir(prog)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "c"))
            .collect();
        files.sort();
        for f in files {
            cmd.arg(f);
        }
    } else {
        cmd.arg("-I").arg(prog.parent().unwrap()).arg(prog);
    }
    let out = cmd.arg("-o").arg(exe).output().unwrap();
    assert!(
        out.status.success(),
        "C11 compile failed for {}:\n{}",
        prog.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn build_as_cxx(out_dir: &Path, stem: &str, std_flag: &str, exe: &Path) {
    let gen = out_dir.join(format!("{stem}.c"));
    let rt = out_dir.join("charybdis_rt.c");
    let rt_obj = out_dir.join(format!("rt_{std_flag}.o"));
    // Compile the C runtime as C11 to also verify `extern "C"` linkage in charybdis_rt.h.
    let mut link_inputs = vec![];
    if rt.exists() {
        let rt_out = Command::new(clang())
            .args(["-w", "-std=c11", "-I"])
            .arg(out_dir)
            .arg("-c")
            .arg(&rt)
            .arg("-o")
            .arg(&rt_obj)
            .output()
            .unwrap();
        assert!(
            rt_out.status.success(),
            "C11 compile of charybdis_rt.c failed:\n{}",
            String::from_utf8_lossy(&rt_out.stderr)
        );
        link_inputs.push(rt_obj);
    }
    let mut cmd = Command::new(clangxx());
    cmd.args(["-w", std_flag, "-x", "c++", "-I"])
        .arg(out_dir)
        .arg(&gen);
    for obj in &link_inputs {
        cmd.args(["-x", "none"]).arg(obj);
    }
    let out = cmd.arg("-o").arg(exe).output().unwrap();
    assert!(
        out.status.success(),
        "{std_flag} compile/link failed for {}:\n{}",
        gen.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn corpus_programs_compile_and_run_identically_as_cxx() {
    let corpus = common::repo().join("corpus/programs");
    let work = common::scratch("c-as-cxx");
    let progs = programs(&corpus).unwrap();
    assert!(
        progs.len() >= 5,
        "expected at least 5 programs in corpus/programs"
    );

    for prog in &progs {
        let name = prog.file_stem().unwrap().to_string_lossy().into_owned();
        let dir = work.join(&name);
        std::fs::create_dir_all(&dir).unwrap();

        let orig_exe = dir.join("orig");
        build_orig_c(prog, &orig_exe);
        let orig = run_bin(&orig_exe);

        let reg_dir = dir.join("reg");
        let project = charybdis_frontend::project::open(prog, &[]).unwrap();
        let (mut ir, diags) = charybdis_frontend::load(&project).unwrap();
        assert!(diags.is_empty(), "{name}: frontend diagnostics: {diags:?}");
        let report = charybdis_passes::pipeline::regularize(&mut ir);
        let stem = charybdis::out::write_project(&ir, report.uses_runtime, &reg_dir).unwrap();

        for std_flag in ["-std=c++17", "-std=c++23"] {
            let cxx_exe = dir.join(format!("cxx_{}", std_flag.trim_start_matches('-')));
            build_as_cxx(&reg_dir, &stem, std_flag, &cxx_exe);
            let cxx = run_bin(&cxx_exe);
            assert_eq!(
                cxx, orig,
                "{name} ({std_flag}): C++ output/exit differs from original C11"
            );
        }
    }

    let _ = std::fs::remove_dir_all(&work);
}
