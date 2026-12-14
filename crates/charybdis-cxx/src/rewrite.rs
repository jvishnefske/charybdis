//! Drives the clang LibTooling rewriter (`tools/cxx-regularize`) over a
//! project and reports what it could not rewrite.
//!
//! The tool runs one pass per invocation over one translation unit and
//! edits the file in place; [`regularize`] copies the input into an output
//! directory and runs the passes of [`PASSES`] in that fixed order, round
//! after round, until a whole round changes nothing (or [`Options::max_rounds`]
//! is reached). The findings of the last round are what is left. Each pass,
//! the law it keeps and what it refuses are in docs/cxx-passes.md.

use crate::Finding;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The passes, in the order one round runs them.
pub const PASSES: &[&str] = &[
    "include",
    "comma",
    "for",
    "incdec",
    "default-args",
    "overloads",
    "auto",
    "aliases",
    "uninit",
    "heap",
    "span",
    "arrays",
    "outptr",
    "null",
    "casts",
    "arith",
    "int-types",
    "const",
    "templates",
];

/// The environment variable naming the tool's executable.
pub const TOOL_ENV: &str = "CHARYBDIS_CXX_REGULARIZE";

/// Where the tool is: `$CHARYBDIS_CXX_REGULARIZE`, else `cxx-regularize`
/// on the `PATH`. The nix dev shell and the flake's checks set the variable.
pub fn tool_path() -> PathBuf {
    match std::env::var_os(TOOL_ENV) {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from("cxx-regularize"),
    }
}

/// How [`regularize`] runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The passes to run, in order. Defaults to [`PASSES`].
    pub passes: Vec<String>,
    /// The most rounds before giving up on a fixpoint.
    pub max_rounds: usize,
    /// Compiler flags for a single input file (a project's come from its
    /// `compile_commands.json`).
    pub flags: Vec<String>,
    /// Whether every call of every function is in the input, which the
    /// passes that change signatures need. `None`: true for a single file,
    /// false for a project.
    pub whole_program: Option<bool>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            passes: PASSES.iter().map(|p| p.to_string()).collect(),
            max_rounds: 8,
            flags: vec!["-std=c++23".to_string()],
            whole_program: None,
        }
    }
}

/// What a run of [`regularize`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The rewritten files, under the output directory.
    pub files: Vec<PathBuf>,
    /// Rounds run, the last one included.
    pub rounds: usize,
    /// Whether the last round changed nothing.
    pub converged: bool,
    /// Edits per pass, over all rounds.
    pub changes: BTreeMap<String, usize>,
    /// What the passes could not rewrite, from the last round; file names
    /// are relative to the output directory.
    pub findings: Vec<Finding>,
}

/// The result of one pass over one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PassRun {
    /// Edits made.
    pub changes: usize,
    /// Constructs of the pass's concern left as they were.
    pub findings: Vec<Finding>,
}

/// Parses one finding line, `file:line:col: [RULE] message`.
pub fn parse_finding(line: &str) -> Option<Finding> {
    let (head, rest) = line.split_once(": [")?;
    let (rule, message) = rest.split_once("] ")?;
    let mut parts = head.rsplitn(3, ':');
    let col = parts.next()?.parse().ok()?;
    let row = parts.next()?.parse().ok()?;
    let file = parts.next()?;
    Some(Finding {
        loc: (file.to_string(), row, col),
        rule: rule.to_string(),
        message: message.to_string(),
    })
}

/// Parses the tool's stdout: findings and the `# changes <n> <file>` line.
pub fn parse_output(stdout: &str) -> Result<PassRun, String> {
    let mut run = PassRun::default();
    let mut seen = false;
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("# changes ") {
            let n = rest.split_whitespace().next().unwrap_or("");
            run.changes += n
                .parse::<usize>()
                .map_err(|_| format!("bad changes line: {line}"))?;
            seen = true;
        } else if let Some(f) = parse_finding(line) {
            run.findings.push(f);
        } else if !line.trim().is_empty() {
            return Err(format!("unexpected output line: {line}"));
        }
    }
    if !seen {
        return Err("the tool reported no change count".to_string());
    }
    Ok(run)
}

/// Runs one pass over one file, in place. `dir` is the working directory
/// (a compilation's `directory`), `flags` the compiler flags.
pub fn run_pass(
    pass: &str,
    file: &Path,
    dir: &Path,
    flags: &[String],
    whole_program: bool,
) -> Result<PassRun, String> {
    let tool = tool_path();
    let mut cmd = Command::new(&tool);
    cmd.current_dir(dir).arg(format!("--pass={pass}"));
    if whole_program {
        cmd.arg("--whole-program");
    }
    cmd.arg(file).arg("--").args(flags);
    let out = cmd
        .output()
        .map_err(|e| format!("cannot run {} (set {TOOL_ENV}): {e}", tool.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() {
        return Err(format!(
            "{} --pass={pass} {} failed ({}):\n{}{}",
            tool.display(),
            file.display(),
            out.status,
            stdout,
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    parse_output(&stdout)
}

/// Splits a shell command line into words (quotes and backslashes only),
/// as `compile_commands.json` writes them.
fn split_command(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"') | None, '\\') => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                    in_word = true;
                }
            }
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            (None, c) => {
                cur.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        out.push(cur);
    }
    out
}

/// One translation unit to rewrite: its copy under the output directory.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Unit {
    file: PathBuf,
    dir: PathBuf,
    flags: Vec<String>,
}

fn is_cxx_source(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()),
        Some("cpp" | "cc" | "cxx" | "C" | "c++")
    )
}

/// The parsing flags of a compile command: everything but the compiler,
/// the source, the output and dependency-file options.
fn parsing_flags(args: &[String], file: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = args.iter().skip(1);
    let name = file.file_name();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-c" | "-MD" | "-MMD" => {}
            "-o" | "-MF" | "-MT" | "-MQ" => {
                it.next();
            }
            _ if !a.starts_with('-') && Path::new(a).file_name() == name => {}
            _ => out.push(a.clone()),
        }
    }
    out
}

fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::copy(from, to)
        .map_err(|e| format!("copy {} -> {}: {e}", from.display(), to.display()))?;
    Ok(())
}

fn write_runtime(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let p = dir.join("charybdis.hpp");
    std::fs::write(&p, crate::CXX_RUNTIME).map_err(|e| format!("{}: {e}", p.display()))
}

/// The units of a `compile_commands.json`, copied under `out_dir` at their
/// path relative to the database's directory.
fn units_from_compdb(path: &Path, out_dir: &Path) -> Result<Vec<Unit>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let entries = json
        .as_array()
        .ok_or_else(|| format!("{}: not a JSON array", path.display()))?;
    let root = path.parent().unwrap_or(Path::new("."));
    let mut units = Vec::new();
    for e in entries {
        let field = |k: &str| e.get(k).and_then(|v| v.as_str());
        let dir = PathBuf::from(field("directory").ok_or("entry without directory")?);
        let file = dir.join(field("file").ok_or("entry without file")?);
        if !is_cxx_source(&file) {
            continue;
        }
        let args: Vec<String> = match (e.get("arguments"), field("command")) {
            (Some(serde_json::Value::Array(a)), _) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            (_, Some(c)) => split_command(c),
            _ => return Err(format!("{}: entry without a command", file.display())),
        };
        let rel = file
            .strip_prefix(root)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| PathBuf::from(file.file_name().unwrap_or_default()));
        let out = out_dir.join(rel);
        copy_file(&file, &out)?;
        let mut flags = parsing_flags(&args, &file);
        // Quoted includes still resolve against the original directory.
        if let Some(orig) = file.parent() {
            flags.push("-iquote".to_string());
            flags.push(orig.display().to_string());
        }
        units.push(Unit {
            file: out,
            dir,
            flags,
        });
    }
    units.sort_by(|a, b| a.file.cmp(&b.file));
    units.dedup_by(|a, b| a.file == b.file);
    if units.is_empty() {
        return Err(format!("{}: no C++ translation units", path.display()));
    }
    Ok(units)
}

/// Copies `input` (a C++ source file, a `compile_commands.json`, or a
/// directory holding one) into `out_dir`, puts `charybdis.hpp` next to every
/// rewritten file, and runs the passes to a fixpoint.
pub fn regularize(input: &Path, out_dir: &Path, opts: &Options) -> Result<Report, String> {
    let compdb = if input.is_dir() {
        Some(input.join("compile_commands.json"))
    } else if input.file_name().and_then(|n| n.to_str()) == Some("compile_commands.json") {
        Some(input.to_path_buf())
    } else {
        None
    };
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let out_dir = out_dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let (units, whole) = match compdb {
        Some(db) => (
            units_from_compdb(&db, &out_dir)?,
            opts.whole_program.unwrap_or(false),
        ),
        None => {
            let name = input
                .file_name()
                .ok_or_else(|| format!("{}: not a file", input.display()))?;
            let out = out_dir.join(name);
            copy_file(input, &out)?;
            let mut flags = opts.flags.clone();
            if let Some(orig) = input.parent().filter(|p| !p.as_os_str().is_empty()) {
                flags.push("-iquote".to_string());
                flags.push(orig.display().to_string());
            }
            let unit = Unit {
                file: out,
                dir: out_dir.clone(),
                flags,
            };
            (vec![unit], opts.whole_program.unwrap_or(true))
        }
    };
    for u in &units {
        write_runtime(u.file.parent().unwrap_or(&out_dir))?;
    }
    let mut report = Report {
        files: units.iter().map(|u| u.file.clone()).collect(),
        ..Report::default()
    };
    for pass in &opts.passes {
        report.changes.insert(pass.clone(), 0);
    }
    while report.rounds < opts.max_rounds {
        report.rounds += 1;
        let mut changed = false;
        let mut findings = Vec::new();
        for pass in &opts.passes {
            for u in &units {
                let run = run_pass(pass, &u.file, &u.dir, &u.flags, whole)?;
                if run.changes > 0 {
                    changed = true;
                    *report.changes.entry(pass.clone()).or_default() += run.changes;
                }
                findings.extend(run.findings);
            }
        }
        for f in &mut findings {
            if let Ok(rel) = Path::new(&f.loc.0).strip_prefix(&out_dir) {
                f.loc.0 = rel.display().to_string();
            }
        }
        report.findings = findings;
        if !changed {
            report.converged = true;
            break;
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_and_change_counts_parse() {
        let run =
            parse_output("a/b.cpp:3:7: [RW-CXX-ARITH] not rewritten: x\n\n# changes 4 /t/b.cpp\n")
                .unwrap();
        assert_eq!(run.changes, 4);
        assert_eq!(run.findings.len(), 1);
        assert_eq!(run.findings[0].loc, ("a/b.cpp".to_string(), 3, 7));
        assert_eq!(run.findings[0].rule, "RW-CXX-ARITH");
        assert_eq!(run.findings[0].message, "not rewritten: x");
        assert!(parse_output("").is_err());
        assert!(parse_output("garbage\n# changes 1 x\n").is_err());
        assert!(parse_output("# changes many x\n").is_err());
        assert!(parse_finding("x.cpp:1: [R] m").is_none());
        assert!(parse_finding("no rule here").is_none());
    }

    #[test]
    fn commands_split_and_flags_keep_only_what_parses() {
        assert_eq!(
            split_command(r#"c++ -DA="x y" 'q r' a\ b -c f.cpp"#),
            vec!["c++", "-DA=x y", "q r", "a b", "-c", "f.cpp"]
        );
        let args: Vec<String> =
            split_command("c++ -std=c++20 -Iinc -c src/f.cpp -o f.o -MD -MF f.d");
        assert_eq!(
            parsing_flags(&args, Path::new("/p/src/f.cpp")),
            vec!["-std=c++20", "-Iinc"]
        );
        assert!(is_cxx_source(Path::new("a.cc")));
        assert!(!is_cxx_source(Path::new("a.c")));
    }

    #[test]
    fn tool_path_honours_the_environment_variable_name() {
        // Only the default is checked: the variable is set by the dev shell
        // and changing it here would race with the tests that run the tool.
        if std::env::var_os(TOOL_ENV).is_none() {
            assert_eq!(tool_path(), PathBuf::from("cxx-regularize"));
        } else {
            assert_eq!(
                tool_path(),
                PathBuf::from(std::env::var_os(TOOL_ENV).unwrap())
            );
        }
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cxxr-unit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn compilation_databases_are_read_and_bad_ones_refused() {
        let d = scratch("compdb");
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/a.cpp"), "int main() { return 0; }\n").unwrap();
        std::fs::write(d.join("src/b.c"), "int x;\n").unwrap();
        let dir = d.display();
        std::fs::write(
            d.join("compile_commands.json"),
            format!(
                r#"[{{"directory": "{dir}", "file": "src/a.cpp", "arguments": ["c++", "-std=c++23", "-c", "src/a.cpp"]}},
                   {{"directory": "{dir}", "file": "src/b.c", "command": "cc -c src/b.c"}},
                   {{"directory": "{dir}", "file": "src/a.cpp", "command": "c++ -std=c++23 -c src/a.cpp"}}]"#
            ),
        )
        .unwrap();
        let out = d.join("out");
        let units = units_from_compdb(&d.join("compile_commands.json"), &out).unwrap();
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].file, out.join("src/a.cpp"));
        assert_eq!(units[0].flags[0], "-std=c++23");
        assert_eq!(units[0].flags[1], "-iquote");
        assert!(out.join("src/a.cpp").exists());

        std::fs::write(d.join("bad.json"), "{}").unwrap();
        assert!(units_from_compdb(&d.join("bad.json"), &out).is_err());
        std::fs::write(d.join("bad.json"), "not json").unwrap();
        assert!(units_from_compdb(&d.join("bad.json"), &out).is_err());
        std::fs::write(d.join("bad.json"), "[]").unwrap();
        assert!(units_from_compdb(&d.join("bad.json"), &out).is_err());
        std::fs::write(
            d.join("bad.json"),
            format!(r#"[{{"directory": "{dir}", "file": "src/a.cpp"}}]"#),
        )
        .unwrap();
        assert!(units_from_compdb(&d.join("bad.json"), &out).is_err());
        assert!(units_from_compdb(&d.join("missing.json"), &out).is_err());
    }

    #[test]
    fn a_missing_tool_or_input_is_an_error_not_a_panic() {
        let d = scratch("missing");
        std::fs::write(d.join("a.cpp"), "int main() { return 0; }\n").unwrap();
        let r = run_pass(
            "no-such-pass",
            &d.join("a.cpp"),
            &d,
            &["-std=c++23".to_string()],
            true,
        );
        assert!(r.is_err());
        let opts = Options::default();
        assert!(regularize(&d.join("nope.cpp"), &d.join("out"), &opts).is_err());
    }
}
