//! Project discovery: which translation units to parse, with which flags.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One compiler invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// Absolute path of the source file.
    pub file: PathBuf,
    /// Working directory of the compilation.
    pub dir: PathBuf,
    /// Flags that affect parsing (`-I`, `-D`, `-std=`, ...).
    pub flags: Vec<String>,
}

/// A project: a root directory and its translation units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// Name used for the emitted files.
    pub name: String,
    /// Files under this directory belong to the project; everything else
    /// (libc, third-party headers) is external.
    pub root: PathBuf,
    /// Units, sorted by path.
    pub units: Vec<Unit>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    directory: String,
    file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    arguments: Option<Vec<String>>,
}

/// Splits a shell command line into words (quotes and backslashes only).
pub fn split_command(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') | (None, '\\') => {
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

fn is_source(f: &str) -> bool {
    f.ends_with(".c")
}

/// Keeps the flags that matter for parsing; drops the compiler name,
/// outputs, dependency-file options and the source file itself.
pub fn parse_flags(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" | "-MF" | "-MT" | "-MQ" => {
                it.next();
            }
            "-c" | "-MD" | "-MMD" | "-MP" | "-M" | "-MM" | "-pipe" => {}
            "-I" | "-D" | "-U" | "-include" | "-isystem" | "-iquote" | "-x" => {
                out.push(a.clone());
                if let Some(v) = it.next() {
                    out.push(v.clone());
                }
            }
            s if is_source(s) && !s.starts_with('-') => {}
            s if s.starts_with("-I")
                || s.starts_with("-D")
                || s.starts_with("-U")
                || s.starts_with("-std=")
                || s.starts_with("-f")
                || s.starts_with("-m") =>
            {
                out.push(a.clone())
            }
            _ => {}
        }
    }
    out
}

fn absolute(dir: &Path, f: &str) -> PathBuf {
    let p = Path::new(f);
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        dir.join(p)
    };
    joined.canonicalize().unwrap_or(joined)
}

fn finish(name: &str, root: PathBuf, mut units: Vec<Unit>) -> Project {
    units.sort_by(|a, b| a.file.cmp(&b.file));
    units.dedup_by(|a, b| a.file == b.file);
    Project {
        name: name.to_string(),
        root,
        units,
    }
}

fn dir_name(p: &Path) -> String {
    let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("project");
    n.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// The directory that holds `file`. The parent of a bare file name is the
/// empty path, which is a prefix of every path: returning it as a project
/// root would make every system header count as project code.
fn holding_dir(file: &Path) -> &Path {
    file.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// Reads a `compile_commands.json`. The project root is `root` or, when
/// absent, the directory that holds the file.
pub fn from_compile_commands(path: &Path, root: Option<&Path>) -> Result<Project, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_compile_commands(&text, path, root)
}

/// The project described by the text of the compilation database at `path`.
fn parse_compile_commands(text: &str, path: &Path, root: Option<&Path>) -> Result<Project, String> {
    let entries: Vec<Entry> =
        serde_json::from_str(text).map_err(|e| format!("{}: {e}", path.display()))?;
    let root = root.unwrap_or(holding_dir(path));
    let root = root.canonicalize().unwrap_or(root.to_path_buf());
    let mut units = Vec::new();
    for e in entries {
        if !is_source(&e.file) {
            continue;
        }
        let dir = PathBuf::from(&e.directory);
        let args = match (e.arguments, e.command) {
            (Some(a), _) => a,
            (None, Some(c)) => split_command(&c),
            (None, None) => return Err(format!("{}: entry without command", path.display())),
        };
        units.push(Unit {
            file: absolute(&dir, &e.file),
            flags: parse_flags(&args),
            dir,
        });
    }
    Ok(finish(&dir_name(&root), root, units))
}

/// Every `.c` file under `dir` (recursively), compiled with `flags` plus
/// `-I dir`.
pub fn from_dir(dir: &Path, flags: &[String]) -> Result<Project, String> {
    let root = dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        let rd = std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        for ent in rd.flatten() {
            let p = ent.path();
            let name = ent.file_name();
            let name = name.to_string_lossy();
            if p.is_dir() {
                if !name.starts_with('.') && name != "target" && name != "build" {
                    stack.push(p);
                }
            } else if is_source(&name) {
                files.push(p);
            }
        }
    }
    let mut all = vec![format!("-I{}", root.display())];
    all.extend_from_slice(flags);
    let units = files
        .into_iter()
        .map(|file| Unit {
            file,
            dir: root.clone(),
            flags: all.clone(),
        })
        .collect();
    Ok(finish(&dir_name(&root), root, units))
}

/// A single C file compiled with `flags`; the root is its directory.
pub fn from_file(file: &Path, flags: &[String]) -> Result<Project, String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let file = absolute(&cwd, &file.to_string_lossy());
    let root = file.parent().unwrap_or(Path::new("/")).to_path_buf();
    let name = file
        .file_stem()
        .map(|s| dir_name(Path::new(s)))
        .unwrap_or_else(|| "project".into());
    let unit = Unit {
        file,
        dir: cwd,
        flags: flags.to_vec(),
    };
    Ok(finish(&name, root, vec![unit]))
}

/// Opens whatever `path` is: a `compile_commands.json`, a directory that
/// contains one (directly or under `build/`), a plain directory, or a
/// single C file.
pub fn open(path: &Path, flags: &[String]) -> Result<Project, String> {
    if path.is_dir() {
        for cand in ["compile_commands.json", "build/compile_commands.json"] {
            let cc = path.join(cand);
            if cc.is_file() {
                return from_compile_commands(&cc, Some(path));
            }
        }
        from_dir(path, flags)
    } else if path.extension().is_some_and(|e| e == "json") {
        from_compile_commands(path, None)
    } else {
        from_file(path, flags)
    }
}

/// Builds compilation units from the output of `make -n` (a dry run): the
/// way to get a compilation database out of a plain Makefile project.
/// Recognizes compiler lines containing `-c file.c` and make's
/// `Entering directory` lines.
pub fn from_make_dry_run(text: &str, cwd: &Path) -> Vec<Unit> {
    let mut dirs = vec![cwd.to_path_buf()];
    let mut units = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.split("Entering directory ").nth(1) {
            dirs.push(PathBuf::from(rest.trim().trim_matches(['\'', '`', '"'])));
            continue;
        }
        if line.contains("Leaving directory ") {
            if dirs.len() > 1 {
                dirs.pop();
            }
            continue;
        }
        for cmd in line.split("&&").flat_map(|c| c.split(';')) {
            let words = split_command(cmd);
            let Some(cc) = words.first() else { continue };
            let base = cc.rsplit('/').next().unwrap_or(cc);
            let is_cc = ["cc", "gcc", "clang"].iter().any(|c| {
                base == *c || base.ends_with(&format!("-{c}")) || base.starts_with(&format!("{c}-"))
            });
            if !is_cc || !words.iter().any(|w| w == "-c") {
                continue;
            }
            let dir = dirs.last().unwrap().clone();
            for w in words
                .iter()
                .skip(1)
                .filter(|w| is_source(w) && !w.starts_with('-'))
            {
                units.push(Unit {
                    file: absolute(&dir, w),
                    dir: dir.clone(),
                    flags: parse_flags(&words),
                });
            }
        }
    }
    units
}

/// Serializes units as a `compile_commands.json` document.
pub fn to_compile_commands(units: &[Unit]) -> String {
    let entries: Vec<Entry> = units
        .iter()
        .map(|u| {
            let mut args = vec!["cc".to_string()];
            args.extend(u.flags.iter().cloned());
            args.push("-c".into());
            args.push(u.file.to_string_lossy().into_owned());
            Entry {
                directory: u.dir.to_string_lossy().into_owned(),
                file: u.file.to_string_lossy().into_owned(),
                command: None,
                arguments: Some(args),
            }
        })
        .collect();
    serde_json::to_string_pretty(&entries).expect("serializable") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn split_command_handles_quotes_and_escapes() {
        assert_eq!(
            split_command(r#"cc -DNAME="a b" -I 'x y' a\ b.c  -c"#),
            s(&["cc", "-DNAME=a b", "-I", "x y", "a b.c", "-c"])
        );
        assert!(split_command("   ").is_empty());
    }

    #[test]
    fn parse_flags_keeps_only_what_affects_parsing() {
        let args = s(&[
            "gcc",
            "-O2",
            "-Iinc",
            "-I",
            "inc2",
            "-DX=1",
            "-std=c11",
            "-Wall",
            "-c",
            "a.c",
            "-o",
            "a.o",
            "-MD",
            "-MF",
            "a.d",
            "-fno-common",
        ]);
        assert_eq!(
            parse_flags(&args),
            s(&["-Iinc", "-I", "inc2", "-DX=1", "-std=c11", "-fno-common"])
        );
    }

    #[test]
    fn a_bare_file_name_is_held_by_the_current_directory() {
        assert_eq!(
            holding_dir(Path::new("compile_commands.json")),
            Path::new(".")
        );
        assert_eq!(holding_dir(Path::new("b/cc.json")), Path::new("b"));
    }

    #[test]
    fn a_database_named_by_a_bare_file_name_has_a_real_root() {
        // With the empty path as root every file, glibc's headers included,
        // would be "under the project".
        let p = parse_compile_commands("[]", Path::new("compile_commands.json"), None).unwrap();
        assert_eq!(
            p.root,
            std::env::current_dir().unwrap().canonicalize().unwrap()
        );
        assert!(!Path::new("/usr/include/stdio.h").starts_with(&p.root));
    }

    #[test]
    fn make_dry_run_yields_units_per_directory() {
        let log = "make: Entering directory '/p/sub'\n\
                   gcc -Iinc -c a.c -o a.o\n\
                   cd x && cc -DY -c b.c\n\
                   ar rcs lib.a a.o\n\
                   make: Leaving directory '/p/sub'\n\
                   clang -c top.c\n";
        let u = from_make_dry_run(log, Path::new("/p"));
        let files: Vec<String> = u
            .iter()
            .map(|u| u.file.to_string_lossy().into_owned())
            .collect();
        assert_eq!(files, ["/p/sub/a.c", "/p/sub/b.c", "/p/top.c"]);
        assert_eq!(u[0].flags, s(&["-Iinc"]));
        assert_eq!(u[1].flags, s(&["-DY"]));
    }

    #[test]
    fn compile_commands_round_trip_through_the_filesystem() {
        let dir = std::env::temp_dir().join(format!("charybdis-cc-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.c"), "int a;\n").unwrap();
        std::fs::write(dir.join("src/b.c"), "int b;\n").unwrap();
        std::fs::write(dir.join("src/skip.cpp"), "").unwrap();
        let by_dir = from_dir(&dir, &s(&["-DZ"])).unwrap();
        assert_eq!(by_dir.units.len(), 2);
        assert!(by_dir.units[0].flags.contains(&"-DZ".to_string()));
        let cc = dir.join("compile_commands.json");
        std::fs::write(&cc, to_compile_commands(&by_dir.units)).unwrap();
        let by_cc = open(&dir, &[]).unwrap();
        assert_eq!(by_cc.units, by_dir.units);
        assert_eq!(by_cc.root, by_dir.root);
        let single = open(&dir.join("src/a.c"), &[]).unwrap();
        assert_eq!(single.units.len(), 1);
        assert_eq!(single.name, "a");
        assert!(from_compile_commands(&dir.join("missing.json"), None).is_err());
        std::fs::write(&cc, "[{\"directory\":\"/\",\"file\":\"x.c\"}]").unwrap();
        assert!(from_compile_commands(&cc, None).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
