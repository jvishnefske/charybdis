//! L1c on the C++ side: for every hand-built S0 fixture, importing what
//! the printer wrote gives back the same core tree, and printing the
//! imported tree gives back the same text.

mod cxx_programs;

use charybdis_cxx::core::Program;
use charybdis_cxx::cxx_import::import_source;
use charybdis_cxx::cxx_print::print;
use cxx_programs::s0_programs;

/// The first top-level item where two programs differ, for a readable
/// failure.
fn first_difference(a: &Program, b: &Program) -> String {
    for (x, y) in a.consts.iter().zip(&b.consts) {
        if x != y {
            return format!("const:\n{x:#?}\n---\n{y:#?}");
        }
    }
    for (x, y) in a.types.iter().zip(&b.types) {
        if x != y {
            return format!("type:\n{x:#?}\n---\n{y:#?}");
        }
    }
    for (x, y) in a.fns.iter().zip(&b.fns) {
        if x != y {
            for (s, t) in x.body.stmts.iter().zip(&y.body.stmts) {
                if s != t {
                    return format!("in fn {}:\n{s:#?}\n---\n{t:#?}", x.name);
                }
            }
            return format!("fn:\n{x:#?}\n---\n{y:#?}");
        }
    }
    format!(
        "item counts: {} {} {} vs {} {} {}",
        a.consts.len(),
        a.types.len(),
        a.fns.len(),
        b.consts.len(),
        b.types.len(),
        b.fns.len()
    )
}

#[test]
fn every_s0_fixture_round_trips_through_cxx() {
    let fixtures = s0_programs();
    let failures: Vec<String> = std::thread::scope(|sc| {
        let handles: Vec<_> = fixtures
            .iter()
            .map(|f| {
                sc.spawn(move || {
                    let src = print(&f.program);
                    match import_source(&src, &format!("{}.cpp", f.name)) {
                        Err(fs) => Some(format!(
                            "{}: rejected:\n{}\n{src}",
                            f.name,
                            fs.iter()
                                .map(|d| format!("  {d}"))
                                .collect::<Vec<_>>()
                                .join("\n")
                        )),
                        Ok(p) if p != f.program => Some(format!(
                            "{} (prints {:?}, ends {}): a different tree:\n{}",
                            f.name,
                            f.stdout,
                            f.exit,
                            first_difference(&f.program, &p)
                        )),
                        Ok(p) if print(&p) != src => {
                            Some(format!("{}: printing the import differs", f.name))
                        }
                        Ok(_) => None,
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().expect("fixture thread"))
            .collect()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
