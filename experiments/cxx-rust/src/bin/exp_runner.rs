//! Thin CLI runner for `experiments/cxx-rust/run-all.sh`.

use cxx_rust_exp::{clang_spike, q1_probe, rd_parser, roundtrip_pivot};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: exp_runner <q1-probe|build-pch|spike-rd|spike-clang> <args...>");
        return ExitCode::from(2);
    }
    match args[1].as_str() {
        "q1-probe" => {
            let r = q1_probe::probe_c_frontend(Path::new(&args[2]));
            println!(
                "clang_json={} ir_import={} ir_clean={} unsup={} unk={}",
                usize::from(r.clang_json_ok),
                usize::from(r.c_ir_import_ok),
                usize::from(r.c_ir_clean),
                r.unsupported_count,
                r.unknown_type_count
            );
            ExitCode::SUCCESS
        }
        "build-pch" => {
            if args.len() < 4 {
                eprintln!("usage: exp_runner build-pch <header> <pch_out>");
                return ExitCode::from(2);
            }
            match clang_spike::build_pch(Path::new(&args[2]), Path::new(&args[3])) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "spike-rd" => run_rd(&args[2..]),
        "spike-clang" => run_clang(&args[2..]),
        other => {
            eprintln!("unknown subcommand: {other}");
            ExitCode::from(2)
        }
    }
}

fn find_opt(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn emit_report(
    prog: cxx_rust_exp::slice_ir::Program,
    file: &str,
    parse_us: u128,
    json_bytes: usize,
    args: &[String],
) -> ExitCode {
    let rt = match roundtrip_pivot(prog, file) {
        Ok(r) => r,
        Err(diags) => {
            for d in diags {
                eprintln!("{d}");
            }
            return ExitCode::FAILURE;
        }
    };
    if let Some(p) = find_opt(args, "--out-rs") {
        let _ = std::fs::write(p, &rt.rust_code);
    }
    if let Some(p) = find_opt(args, "--out-cxx") {
        let _ = std::fs::write(p, &rt.cxx_code);
    }
    println!(
        "ok parse_us={parse_us} json_bytes={json_bytes} ir1_eq_ir2={} ir2_eq_ir3={} r1_eq_r2={} unsafe={}",
        usize::from(rt.ir1_eq_ir2),
        usize::from(rt.ir2_eq_ir3),
        usize::from(rt.rust1_eq_rust2),
        usize::from(rt.has_unsafe),
    );
    if rt.ir1_eq_ir2 && rt.ir2_eq_ir3 && rt.rust1_eq_rust2 && !rt.has_unsafe {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run_rd(args: &[String]) -> ExitCode {
    let file = &args[0];
    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{file}:1:1: [E-IO] {e}");
            return ExitCode::FAILURE;
        }
    };
    let t0 = Instant::now();
    match rd_parser::parse_cxx_rd(&src, file) {
        Ok(prog) => emit_report(prog, file, t0.elapsed().as_micros(), 0, args),
        Err(diags) => {
            for d in diags {
                eprintln!("{d}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run_clang(args: &[String]) -> ExitCode {
    if args.len() < 2 {
        eprintln!("usage: exp_runner spike-clang <file> <include_dir> [--pch <pch>]");
        return ExitCode::from(2);
    }
    let file = &args[0];
    let inc = Path::new(&args[1]);
    let pch = find_opt(args, "--pch");
    let t0 = Instant::now();
    match clang_spike::parse_cxx_clang(Path::new(file), inc, pch.as_deref().map(Path::new)) {
        Ok((prog, bytes)) => emit_report(prog, file, t0.elapsed().as_micros(), bytes, args),
        Err(diags) => {
            for d in diags {
                eprintln!("{d}");
            }
            ExitCode::FAILURE
        }
    }
}
