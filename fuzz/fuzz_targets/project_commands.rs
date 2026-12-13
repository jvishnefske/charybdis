//! Fuzz how charybdis reads a project's build: `project::split_command`
//! (compile_commands.json `command` strings), `project::from_make_dry_run`
//! (`make -n` output) and `feature_macros` (`clang -E -dD` output).
//!
//! Oracles: no panic; words joined back with shell single-quoting split
//! into the same words; every unit found in a dry run is a `.c` file.
#![no_main]
#![forbid(unsafe_code)]

use charybdis_frontend::feature_macros;
use charybdis_frontend::project::{from_make_dry_run, split_command};
use libfuzzer_sys::fuzz_target;
use std::path::Path;

fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

fuzz_target!(|data: &[u8]| {
    let Ok(text) = core::str::from_utf8(data) else {
        return;
    };
    let words = split_command(text);
    let joined: Vec<String> = words.iter().map(|w| quote(w)).collect();
    let joined = joined.join(" ");
    assert_eq!(split_command(&joined), words, "rejoined as {joined:?}");

    for unit in from_make_dry_run(text, Path::new("/project")) {
        assert!(
            unit.file.to_string_lossy().ends_with(".c"),
            "{:?}",
            unit.file
        );
    }

    let macros = feature_macros(text, &|f: &str| f.ends_with(".c") || f.ends_with(".h"));
    for (name, _) in &macros.at_first_include {
        assert_eq!(
            macros
                .at_first_include
                .iter()
                .filter(|(n, _)| n == name)
                .count(),
            1,
            "{name} defined twice"
        );
    }
});
