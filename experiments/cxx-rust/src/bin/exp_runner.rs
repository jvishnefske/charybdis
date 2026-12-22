//! Thin CLI runner for `experiments/cxx-rust/run-all.sh`; the logic is
//! `cxx_rust_exp::runner::run`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = cxx_rust_exp::runner::run(&args);
    print!("{}", out.stdout);
    eprint!("{}", out.stderr);
    ExitCode::from(out.code)
}
