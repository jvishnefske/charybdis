//! Helpers shared by the integration tests.
#![allow(dead_code)] // Each test binary uses a different subset.

use std::path::{Path, PathBuf};

/// One entry of corpus/subset/samples.txt.
pub struct Sample {
    /// `None` for accept samples, the expected rule for reject samples.
    pub rule: Option<String>,
    /// Sample name (file stem).
    pub name: String,
    /// C source.
    pub source: String,
}

/// Repository root.
pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// Parses corpus/subset/samples.txt.
pub fn samples() -> Vec<Sample> {
    let text = std::fs::read_to_string(repo().join("corpus/subset/samples.txt")).unwrap();
    let mut out: Vec<Sample> = Vec::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("=== ") {
            let w: Vec<&str> = h.split_whitespace().collect();
            let (rule, name) = match w.as_slice() {
                ["accept", n] => (None, n),
                ["reject", r, n] => (Some(r.to_string()), n),
                _ => panic!("bad sample header: {line}"),
            };
            out.push(Sample {
                rule,
                name: name.to_string(),
                source: String::new(),
            });
        } else if let Some(s) = out.last_mut() {
            s.source.push_str(line);
            s.source.push('\n');
        }
    }
    out
}

/// A fresh, empty directory under the system temp dir.
pub fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("charybdis-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Runs the CLI in-process.
pub fn run(args: &[&str]) -> (u8, String, String) {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    charybdis::run(&a)
}
