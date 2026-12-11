//! The charybdis command line, as a library so every command is testable.

use charybdis_frontend::project;
use charybdis_ir::{print, Diagnostic, Program};
use std::fmt::Write;
use std::path::PathBuf;

const USAGE: &str = "\
charybdis: whole-project C to the regular C subset Scylla translates to Rust

Usage: charybdis <command> [options] <project> [-- <compiler flags>]

<project> is a compile_commands.json, a directory (with or without one) or
a single .c file.

Commands:
  check-regular <project>   report every construct outside the Scylla subset
  emit <project>            print the linked whole program as one C file
  compdb <make-n-log>       turn `make -n` output into compile_commands.json
  version                   print the version
";

/// Parsed command line: positional arguments and compiler flags after `--`.
struct Args {
    pos: Vec<String>,
    flags: Vec<String>,
}

fn parse(args: &[String]) -> Args {
    let split = args.iter().position(|a| a == "--").unwrap_or(args.len());
    Args {
        pos: args[..split].to_vec(),
        flags: args.get(split + 1..).unwrap_or(&[]).to_vec(),
    }
}

/// Loads and links the project named on the command line.
pub fn load(path: &str, flags: &[String]) -> Result<(Program, Vec<Diagnostic>), String> {
    let proj = project::open(&PathBuf::from(path), flags)?;
    charybdis_frontend::load(&proj)
}

fn report(diags: &[Diagnostic], out: &mut String) {
    for d in diags {
        writeln!(out, "{d}").unwrap();
    }
}

fn command(a: &Args, out: &mut String) -> Result<u8, String> {
    match (a.pos.first().map(String::as_str), a.pos.get(1)) {
        (Some("version"), _) => {
            writeln!(out, "charybdis {}", env!("CARGO_PKG_VERSION")).unwrap();
            Ok(0)
        }
        (Some("check-regular"), Some(path)) => {
            let (program, mut diags) = load(path, &a.flags)?;
            diags.extend(charybdis_passes::check::check(&program));
            report(&diags, out);
            if diags.is_empty() {
                writeln!(
                    out,
                    "regular: {} function(s) in the Scylla subset",
                    program.defined_functions().count()
                )
                .unwrap();
                Ok(0)
            } else {
                writeln!(out, "not regular: {} finding(s)", diags.len()).unwrap();
                Ok(1)
            }
        }
        (Some("emit"), Some(path)) => {
            let (program, diags) = load(path, &a.flags)?;
            if !diags.is_empty() {
                let mut e = String::new();
                report(&diags, &mut e);
                return Err(e);
            }
            out.push_str(&print::program(&program));
            Ok(0)
        }
        (Some("compdb"), Some(log)) => {
            let text = std::fs::read_to_string(log).map_err(|e| format!("{log}: {e}"))?;
            let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
            let units = project::from_make_dry_run(&text, &cwd);
            out.push_str(&project::to_compile_commands(&units));
            Ok(0)
        }
        _ => Err(USAGE.to_string()),
    }
}

/// Runs a command; returns `(exit code, stdout, stderr)`.
///
/// Exit codes: 0 success, 1 the project is outside the subset, 2 usage or
/// front-end error.
pub fn run(args: &[String]) -> (u8, String, String) {
    let a = parse(args);
    let mut out = String::new();
    match command(&a, &mut out) {
        Ok(code) => (code, out, String::new()),
        Err(e) => {
            let e = if e.ends_with('\n') {
                e
            } else {
                format!("{e}\n")
            };
            (2, out, e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn version_prints_the_tool_name() {
        let (code, out, _) = run(&s(&["version"]));
        assert_eq!(code, 0);
        assert!(out.starts_with("charybdis "));
    }

    #[test]
    fn unknown_commands_print_usage_and_fail() {
        let (code, _, err) = run(&s(&["frobnicate"]));
        assert_eq!(code, 2);
        assert!(err.contains("Usage: charybdis"));
        let (code, _, _) = run(&[]);
        assert_eq!(code, 2);
    }

    #[test]
    fn flags_after_double_dash_go_to_the_compiler() {
        let a = parse(&s(&["emit", "x.c", "--", "-DA", "-Iinc"]));
        assert_eq!(a.pos, s(&["emit", "x.c"]));
        assert_eq!(a.flags, s(&["-DA", "-Iinc"]));
    }

    #[test]
    fn missing_project_is_a_front_end_error() {
        let (code, _, err) = run(&s(&["check-regular", "/nonexistent/charybdis/x.c"]));
        assert_eq!(code, 2);
        assert!(!err.is_empty());
    }
}
