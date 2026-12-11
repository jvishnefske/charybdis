//! Command line entry point for charybdis.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (code, out, err) = charybdis::run(&args);
    print!("{out}");
    eprint!("{err}");
    ExitCode::from(code)
}
