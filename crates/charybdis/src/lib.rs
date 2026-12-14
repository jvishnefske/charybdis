//! The charybdis command line, as a library so every command is testable.

pub mod ledger;
pub mod out;
pub mod report;

use charybdis_frontend::project;
use charybdis_ir::{print, Diagnostic, Program};
use std::fmt::Write;
use std::path::PathBuf;

const USAGE: &str = "\
charybdis: whole-project C to the regular C subset Scylla translates to Rust

Usage: charybdis <command> [options] <project> [-- <compiler flags>]

<project> is a compile_commands.json, a directory (with or without one) or
a single .c file. `--exclude <file>` leaves a translation unit out (repeat
it; needed when one build makes several programs). `--entry <function>`
keeps only that function and what it calls and names.

Commands:
  check-regular <project>   report every construct outside the Scylla subset
  report <project>          per function: in the subset, after rewriting, or
                            blocked and by which rules
  emit <project>            print the linked whole program as one C file
  regularize <project> -o <dir> [--partial]
                            rewrite into the subset and write the output
                            project (C file, runtime, Scylla invocation)
  ledger <corpus> --ledger <file> [--scylla] [--update]
                            run the differential ledger over a corpus
  compdb <make-n-log>       turn `make -n` output into compile_commands.json
  cxx <command> ...         the C++ track: regular C++ <-> safe Rust
                            (`charybdis cxx help`; docs/bijection.md)
  version                   print the version
";

/// Parsed command line: positional arguments and compiler flags after `--`.
struct Args {
    pos: Vec<String>,
    /// `-x` / `--name` options with their value, if they take one.
    opts: Vec<(String, Option<String>)>,
    flags: Vec<String>,
}

/// Options that take a value.
const VALUED: &[&str] = &["-o", "--ledger", "--exclude", "--entry"];

fn parse(args: &[String]) -> Args {
    let split = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let mut pos = Vec::new();
    let mut opts = Vec::new();
    let mut it = args[..split].iter();
    while let Some(a) = it.next() {
        if VALUED.contains(&a.as_str()) {
            opts.push((a.clone(), it.next().cloned()));
        } else if a.starts_with('-') {
            opts.push((a.clone(), None));
        } else {
            pos.push(a.clone());
        }
    }
    Args {
        pos,
        opts,
        flags: args.get(split + 1..).unwrap_or(&[]).to_vec(),
    }
}

impl Args {
    fn has(&self, name: &str) -> bool {
        self.opts.iter().any(|(n, _)| n == name)
    }
    fn opt<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        self.all(name).next()
    }
    /// Every value given for an option that may be repeated.
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.opts
            .iter()
            .filter(move |(n, _)| n == name)
            .filter_map(|(_, v)| v.as_deref())
    }
}

/// Loads and links the project named on the command line, without the
/// units whose path ends in one of `--exclude`, cut down to the slice of
/// `--entry` when that is given.
fn load(a: &Args, path: &str) -> Result<(Program, Vec<Diagnostic>), String> {
    let mut proj = project::open(&PathBuf::from(path), &a.flags)?;
    if a.opts.iter().any(|(n, v)| n == "--exclude" && v.is_none()) {
        return Err("--exclude needs a file".into());
    }
    for ex in a.all("--exclude") {
        let before = proj.units.len();
        proj.units.retain(|u| !u.file.ends_with(ex));
        if proj.units.len() == before {
            return Err(format!("--exclude {ex}: no translation unit has that path"));
        }
    }
    let (program, mut diags) = charybdis_frontend::load(&proj)?;
    for d in &mut diags {
        if d.rule == "R-DUPDEF" && d.message.starts_with("`main`") {
            d.message.push_str(
                "; the build makes several programs: keep one with `--exclude <file>` for each other",
            );
        }
    }
    let program = match a.opt("--entry") {
        Some(entry) => {
            let mut slice = charybdis_passes::slice::slice(&program, entry).ok_or(format!(
                "--entry {entry}: the project does not define that function"
            ))?;
            // A slice is written out under the name of its function.
            slice.name = entry.to_string();
            slice
        }
        None if a.has("--entry") => return Err("--entry needs a function".into()),
        None => program,
    };
    Ok((program, diags))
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
            let (program, mut diags) = load(a, path)?;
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
        (Some("report"), Some(path)) => {
            let (program, diags) = load(a, path)?;
            if !diags.is_empty() {
                let mut e = String::new();
                report(&diags, &mut e);
                return Err(e);
            }
            out.push_str(&report::render(&program.name, &report::analyse(&program)));
            Ok(0)
        }
        (Some("emit"), Some(path)) => {
            let (program, diags) = load(a, path)?;
            if !diags.is_empty() {
                let mut e = String::new();
                report(&diags, &mut e);
                return Err(e);
            }
            out.push_str(&print::program(&program));
            Ok(0)
        }
        (Some("regularize"), Some(path)) => {
            let dir = a
                .opt("-o")
                .ok_or("regularize needs `-o <output directory>`")?;
            let (mut program, diags) = load(a, path)?;
            if !diags.is_empty() {
                report(&diags, out);
                return Ok(1);
            }
            let rep = charybdis_passes::pipeline::regularize(&mut program);
            report(&rep.remaining, out);
            if !rep.remaining.is_empty() && !a.has("--partial") {
                writeln!(
                    out,
                    "not regular: {} finding(s) left; nothing written (use --partial to write the C anyway)",
                    rep.remaining.len()
                )
                .unwrap();
                return Ok(1);
            }
            let module = out::write_project(&program, rep.uses_runtime, &PathBuf::from(dir))?;
            writeln!(out, "wrote {dir}/{module}.c").unwrap();
            if !rep.state_globals.is_empty() {
                writeln!(
                    out,
                    "globals moved into cb_state: {}",
                    rep.state_globals.join(", ")
                )
                .unwrap();
            }
            if !rep.removed.is_empty() {
                writeln!(
                    out,
                    "unreachable symbols removed: {}",
                    rep.removed.join(", ")
                )
                .unwrap();
            }
            Ok(u8::from(!rep.remaining.is_empty()))
        }
        (Some("ledger"), Some(corpus)) => {
            let file = a.opt("--ledger").ok_or("ledger needs `--ledger <file>`")?;
            let work =
                std::env::temp_dir().join(format!("charybdis-ledger-{}", std::process::id()));
            let res = ledger::check(
                &PathBuf::from(corpus),
                &PathBuf::from(file),
                &work,
                a.has("--scylla"),
                a.has("--update"),
            );
            let _ = std::fs::remove_dir_all(&work);
            let (text, ok) = res?;
            out.push_str(&text);
            Ok(u8::from(!ok))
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
    // The C++ track has its own command line (crates/charybdis-cxx).
    if args.first().map(String::as_str) == Some("cxx") {
        return charybdis_cxx::cli::run(&args[1..]);
    }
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
    fn cxx_commands_go_to_the_cxx_track() {
        let (code, _, err) = run(&s(&["cxx", "help"]));
        assert_eq!(code, 2);
        assert!(err.contains("charybdis cxx"));
        let dir = std::env::temp_dir().join(format!("charybdis-cxx-cli-{}", std::process::id()));
        let (code, out, _) = run(&s(&["cxx", "runtime", "-o", dir.to_str().unwrap()]));
        assert_eq!(code, 0, "{out}");
        assert!(dir.join("charybdis.hpp").is_file() && dir.join("cb.rs").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_project_is_a_front_end_error() {
        let (code, _, err) = run(&s(&["check-regular", "/nonexistent/charybdis/x.c"]));
        assert_eq!(code, 2);
        assert!(!err.is_empty());
    }
}
