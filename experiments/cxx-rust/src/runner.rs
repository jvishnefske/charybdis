//! The experiment runner behind `exp_runner` (used by `run-all.sh`): the
//! whole command line as a function from arguments to exit code, stdout and
//! stderr, so it is tested in-process like `charybdis::run`.

use crate::slice_ir::{Diag, Program};
use crate::{clang_spike, q1_probe, rd_parser, roundtrip_pivot};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

/// What a run printed and how it ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

impl Outcome {
    fn usage(msg: &str) -> Self {
        Self {
            code: 2,
            stdout: String::new(),
            stderr: format!("{msg}\n"),
        }
    }

    fn diags(diags: &[Diag]) -> Self {
        let mut stderr = String::new();
        for d in diags {
            let _ = writeln!(stderr, "{d}");
        }
        Self {
            code: 1,
            stdout: String::new(),
            stderr,
        }
    }
}

/// Runs one subcommand; `args` excludes the program name.
pub fn run(args: &[String]) -> Outcome {
    if args.len() < 2 {
        return Outcome::usage(
            "usage: exp_runner <q1-probe|build-pch|spike-rd|spike-clang> <args...>",
        );
    }
    match args[0].as_str() {
        "q1-probe" => {
            let r = q1_probe::probe_c_frontend(Path::new(&args[1]));
            Outcome {
                code: 0,
                stdout: format!(
                    "clang_json={} ir_import={} ir_clean={} unsup={} unk={}\n",
                    usize::from(r.clang_json_ok),
                    usize::from(r.c_ir_import_ok),
                    usize::from(r.c_ir_clean),
                    r.unsupported_count,
                    r.unknown_type_count
                ),
                stderr: String::new(),
            }
        }
        "build-pch" => {
            if args.len() < 3 {
                return Outcome::usage("usage: exp_runner build-pch <header> <pch_out>");
            }
            match clang_spike::build_pch(Path::new(&args[1]), Path::new(&args[2])) {
                Ok(()) => Outcome::default(),
                Err(e) => Outcome {
                    code: 1,
                    stdout: String::new(),
                    stderr: format!("{e}\n"),
                },
            }
        }
        "spike-rd" => run_rd(&args[1..]),
        "spike-clang" => run_clang(&args[1..]),
        other => Outcome::usage(&format!("unknown subcommand: {other}")),
    }
}

fn find_opt(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn emit_report(
    prog: Program,
    file: &str,
    parse_us: u128,
    json_bytes: usize,
    args: &[String],
) -> Outcome {
    let rt = match roundtrip_pivot(prog, file) {
        Ok(r) => r,
        Err(diags) => return Outcome::diags(&diags),
    };
    let mut stderr = String::new();
    for (flag, text) in [("--out-rs", &rt.rust_code), ("--out-cxx", &rt.cxx_code)] {
        if let Some(p) = find_opt(args, flag) {
            if let Err(e) = std::fs::write(&p, text) {
                let _ = writeln!(stderr, "{p}: {e}");
            }
        }
    }
    let ok = rt.ir1_eq_ir2 && rt.ir2_eq_ir3 && rt.rust1_eq_rust2 && !rt.has_unsafe;
    Outcome {
        code: if ok && stderr.is_empty() { 0 } else { 1 },
        stdout: format!(
            "ok parse_us={parse_us} json_bytes={json_bytes} ir1_eq_ir2={} ir2_eq_ir3={} r1_eq_r2={} unsafe={}\n",
            usize::from(rt.ir1_eq_ir2),
            usize::from(rt.ir2_eq_ir3),
            usize::from(rt.rust1_eq_rust2),
            usize::from(rt.has_unsafe),
        ),
        stderr,
    }
}

fn run_rd(args: &[String]) -> Outcome {
    let file = &args[0];
    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => return Outcome::diags(&[Diag::new(file, 1, 1, "E-IO", e.to_string())]),
    };
    let t0 = Instant::now();
    match rd_parser::parse_cxx_rd(&src, file) {
        Ok(prog) => emit_report(prog, file, t0.elapsed().as_micros(), 0, args),
        Err(diags) => Outcome::diags(&diags),
    }
}

fn run_clang(args: &[String]) -> Outcome {
    if args.len() < 2 {
        return Outcome::usage("usage: exp_runner spike-clang <file> <include_dir> [--pch <pch>]");
    }
    let file = &args[0];
    let pch = find_opt(args, "--pch");
    let t0 = Instant::now();
    match clang_spike::parse_cxx_clang(
        Path::new(file),
        Path::new(&args[1]),
        pch.as_deref().map(Path::new),
    ) {
        Ok((prog, bytes)) => emit_report(prog, file, t0.elapsed().as_micros(), bytes, args),
        Err(diags) => Outcome::diags(&diags),
    }
}
