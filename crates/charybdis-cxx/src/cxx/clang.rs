//! Runs clang++ on one file of the subset and returns its JSON AST.
//!
//! The runtime header pulls in a dozen standard headers, whose AST dump is
//! hundreds of megabytes. It is precompiled once (a PCH) into a cache
//! directory keyed by a hash of the header text, the clang version and the
//! flags; with `-include-pch` the dump holds only the program's own
//! declarations. The header is copied into that directory and the program
//! is parsed from a scratch directory with `-I` pointing there, so its
//! `#include "charybdis.hpp"` names the very file the PCH was built from
//! and `#pragma once` skips it.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// The language flags every parse and the PCH share.
const FLAGS: &[&str] = &["-std=c++23", "-w"];

/// Name of the clang++ executable: `$CHARYBDIS_CLANGXX` or `clang++`.
pub fn clangxx() -> String {
    std::env::var("CHARYBDIS_CLANGXX").unwrap_or_else(|_| "clang++".into())
}

/// Where precompiled runtimes are kept: `$CHARYBDIS_CXX_CACHE`, else
/// `charybdis-cxx-cache` in the system temporary directory.
fn cache_root() -> PathBuf {
    match std::env::var_os("CHARYBDIS_CXX_CACHE") {
        Some(d) => PathBuf::from(d),
        None => std::env::temp_dir().join("charybdis-cxx-cache"),
    }
}

/// FNV-1a, 64 bits: a stable hash for cache keys (std's hasher is not
/// guaranteed stable across releases).
fn fnv(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in p.iter().chain(std::iter::once(&0xffu8)) {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A fresh name for a temporary file next to `dir`'s contents.
fn unique(dir: &Path, stem: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".{stem}.{}.{n}.tmp", std::process::id()))
}

/// Creates `dst` with `bytes` unless it exists, atomically: written to a
/// temporary file and hard-linked into place, which fails rather than
/// replaces when another process got there first. The header must never
/// be replaced once a PCH was built from it (clang checks its timestamp).
fn create_once(dst: &Path, bytes: &[u8]) -> Result<(), String> {
    if dst.exists() {
        return Ok(());
    }
    let dir = dst.parent().unwrap_or(Path::new("."));
    let tmp = unique(dir, "new");
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let r = std::fs::hard_link(&tmp, dst);
    let _ = std::fs::remove_file(&tmp);
    match r {
        Ok(()) => Ok(()),
        Err(_) if dst.exists() => Ok(()),
        Err(e) => Err(format!("{}: {e}", dst.display())),
    }
}

/// The precompiled runtime: the directory holding the header copy and the
/// PCH path.
#[derive(Clone, Debug)]
pub struct Pch {
    /// The directory to pass with `-I`.
    pub include_dir: PathBuf,
    /// The PCH to pass with `-include-pch`.
    pub pch: PathBuf,
}

fn clang_version(clang: &str) -> Result<String, String> {
    static VERSIONS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let map = VERSIONS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = map.lock().map_err(|e| e.to_string())?.get(clang) {
        return Ok(v.clone());
    }
    let out = Command::new(clang)
        .arg("--version")
        .output()
        .map_err(|e| format!("cannot run {clang}: {e}"))?;
    let v = String::from_utf8_lossy(&out.stdout).into_owned();
    map.lock()
        .map_err(|e| e.to_string())?
        .insert(clang.to_string(), v.clone());
    Ok(v)
}

/// Builds (or finds) the precompiled runtime for the current clang++.
pub fn pch() -> Result<Pch, String> {
    static DONE: OnceLock<Mutex<HashMap<String, Pch>>> = OnceLock::new();
    let clang = clangxx();
    let done = DONE.get_or_init(|| Mutex::new(HashMap::new()));
    // Held while building, so the threads of one process build it once.
    let mut map = done.lock().map_err(|e| e.to_string())?;
    if let Some(p) = map.get(&clang) {
        return Ok(p.clone());
    }
    let version = clang_version(&clang)?;
    let header = crate::CXX_RUNTIME.as_bytes();
    let key = fnv(&[header, version.as_bytes(), FLAGS.join(" ").as_bytes()]);
    let dir = cache_root().join(format!("{key:016x}"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let hpp = dir.join("charybdis.hpp");
    create_once(&hpp, header)?;
    let pch = dir.join("charybdis.pch");
    if !pch.exists() {
        let tmp = unique(&dir, "pch");
        let out = Command::new(&clang)
            .args(FLAGS)
            .args(["-x", "c++-header"])
            .arg(&hpp)
            .arg("-o")
            .arg(&tmp)
            .output()
            .map_err(|e| format!("cannot run {clang}: {e}"))?;
        if !out.status.success() {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!(
                "{clang}: building the runtime PCH failed:\n{}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        let r = std::fs::hard_link(&tmp, &pch);
        let _ = std::fs::remove_file(&tmp);
        if let Err(e) = r {
            if !pch.exists() {
                return Err(format!("{}: {e}", pch.display()));
            }
        }
    }
    let p = Pch {
        include_dir: dir,
        pch,
    };
    map.insert(clang, p.clone());
    Ok(p)
}

/// The flags that compile a program of the subset against the precompiled
/// runtime (for `-fsyntax-only` or for building a binary).
pub fn compile_flags(p: &Pch) -> Vec<String> {
    let mut v: Vec<String> = FLAGS.iter().map(|s| s.to_string()).collect();
    v.push("-include-pch".into());
    v.push(p.pch.display().to_string());
    v.push("-I".into());
    v.push(p.include_dir.display().to_string());
    v
}

/// A scratch directory, removed when dropped.
pub struct Scratch {
    /// Its path.
    pub dir: PathBuf,
}

impl Scratch {
    /// A new empty directory under the system temporary directory.
    pub fn new() -> Result<Scratch, String> {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("charybdis-cxx-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Scratch { dir })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// What clang said about one file.
pub struct Dump {
    /// The JSON AST, locations resolved (see [`annotate`]); `None` when
    /// clang reported errors.
    pub ast: Option<Value>,
    /// The path clang knew the main file by.
    pub main_file: String,
    /// Errors: line, column, message (positions in the main file; 0 when
    /// the error is elsewhere).
    pub errors: Vec<(u32, u32, String)>,
}

/// Parses `src` (written to a scratch directory as `base`, the program's
/// own file name) and returns the AST of its declarations.
pub fn dump(src: &str, base: &str) -> Result<Dump, String> {
    let p = pch()?;
    let scratch = Scratch::new()?;
    let file = scratch.dir.join(base);
    std::fs::write(&file, src).map_err(|e| format!("{}: {e}", file.display()))?;
    let clang = clangxx();
    let out = Command::new(&clang)
        .args(compile_flags(&p))
        .args(["-fsyntax-only", "-fno-color-diagnostics", "-Xclang"])
        .arg("-ast-dump=json")
        .arg(&file)
        .output()
        .map_err(|e| format!("cannot run {clang}: {e}"))?;
    let main_file = file.display().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut errors = Vec::new();
    for line in stderr.lines() {
        if let Some(e) = parse_error(line, &main_file) {
            errors.push(e);
        }
    }
    if !out.status.success() {
        if errors.is_empty() {
            errors.push((0, 0, format!("clang++ failed: {}", stderr.trim())));
        }
        return Ok(Dump {
            ast: None,
            main_file,
            errors,
        });
    }
    let mut ast: Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("clang JSON: {e}"))?;
    annotate(&mut ast, &mut LocState::default());
    Ok(Dump {
        ast: Some(ast),
        main_file,
        errors,
    })
}

/// `file:line:col: error: message` for the main file, or any `error:` line
/// elsewhere (position 0:0).
fn parse_error(line: &str, main_file: &str) -> Option<(u32, u32, String)> {
    let (head, msg) = line
        .split_once(": error: ")
        .or_else(|| line.split_once(": fatal error: "))?;
    if let Some(rest) = head.strip_prefix(main_file) {
        let mut it = rest.trim_start_matches(':').split(':');
        let l = it.next()?.parse().ok()?;
        let c = it.next()?.parse().ok()?;
        return Some((l, c, msg.to_string()));
    }
    Some((0, 0, format!("{head}: {msg}")))
}

#[derive(Default)]
struct LocState {
    file: String,
    line: u64,
}

fn bare_loc(v: &mut Value, st: &mut LocState) -> Option<(String, u64, u64)> {
    let o = v.as_object()?;
    if o.contains_key("spellingLoc") || o.contains_key("expansionLoc") {
        if let Some(s) = v.get_mut("spellingLoc") {
            bare_loc(s, st);
        }
        return v.get_mut("expansionLoc").and_then(|e| bare_loc(e, st));
    }
    if let Some(f) = o.get("file").and_then(Value::as_str) {
        st.file = f.to_string();
    }
    if let Some(l) = o.get("line").and_then(Value::as_u64) {
        st.line = l;
    }
    let col = o.get("col").and_then(Value::as_u64)?;
    Some((st.file.clone(), st.line, col))
}

/// clang omits a location's `file` and `line` when they equal the ones
/// printed before, so positions only make sense in document order. This
/// resolves them once and stores, on every node, `_file`, `_line`, `_col`
/// (the start of its range, else its `loc`) and `_lfile`, `_lline`, `_lcol`
/// (its `loc`, the name of a declaration).
fn annotate(v: &mut Value, st: &mut LocState) {
    let Some(o) = v.as_object_mut() else { return };
    let loc = o.get_mut("loc").and_then(|l| bare_loc(l, st));
    let mut begin = None;
    if let Some(r) = o.get_mut("range") {
        begin = r.get_mut("begin").and_then(|b| bare_loc(b, st));
        if let Some(e) = r.get_mut("end") {
            bare_loc(e, st);
        }
    }
    if let Some((f, l, c)) = begin.clone().or_else(|| loc.clone()) {
        o.insert("_file".into(), Value::from(f));
        o.insert("_line".into(), Value::from(l));
        o.insert("_col".into(), Value::from(c));
    }
    if let Some((f, l, c)) = loc.or(begin) {
        o.insert("_lfile".into(), Value::from(f));
        o.insert("_lline".into(), Value::from(l));
        o.insert("_lcol".into(), Value::from(c));
    }
    for key in ["inner", "array_filler"] {
        if let Some(Value::Array(inner)) = o.get_mut(key) {
            for c in inner {
                annotate(c, st);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_carry_over_omitted_file_and_line() {
        let mut v: Value = serde_json::from_str(
            r#"{"kind":"TranslationUnitDecl","inner":[
              {"kind":"VarDecl","loc":{"file":"a.cpp","line":3,"col":5},
               "range":{"begin":{"col":1},"end":{"col":9}}},
              {"kind":"VarDecl","loc":{"col":9},"range":{"begin":{"line":4,"col":2},"end":{"col":3}}}]}"#,
        )
        .unwrap();
        annotate(&mut v, &mut LocState::default());
        let a = &v["inner"][0];
        assert_eq!(
            (a["_line"].as_u64(), a["_col"].as_u64()),
            (Some(3), Some(1))
        );
        assert_eq!(a["_lcol"].as_u64(), Some(5));
        let b = &v["inner"][1];
        assert_eq!(b["_file"].as_str(), Some("a.cpp"));
        assert_eq!(
            (b["_lline"].as_u64(), b["_lcol"].as_u64()),
            (Some(3), Some(9))
        );
        assert_eq!(
            (b["_line"].as_u64(), b["_col"].as_u64()),
            (Some(4), Some(2))
        );
    }

    #[test]
    fn errors_in_the_main_file_keep_their_position() {
        assert_eq!(
            parse_error("/t/a.cpp:3:7: error: unknown type name 'x'", "/t/a.cpp"),
            Some((3, 7, "unknown type name 'x'".into()))
        );
        assert_eq!(
            parse_error("/h/b.hpp:1:2: error: boom", "/t/a.cpp"),
            Some((0, 0, "/h/b.hpp:1:2: boom".into()))
        );
        assert_eq!(parse_error("a.cpp:1:2: warning: w", "a.cpp"), None);
    }

    #[test]
    fn hashes_are_stable() {
        assert_eq!(fnv(&[b"a"]), fnv(&[b"a"]));
        assert_ne!(fnv(&[b"a", b"b"]), fnv(&[b"ab"]));
    }
}
