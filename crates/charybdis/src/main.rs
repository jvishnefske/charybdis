//! Command line entry point for charybdis.

/// The banner printed until the first subcommands land.
fn banner() -> String {
    format!("charybdis {}", env!("CARGO_PKG_VERSION"))
}

fn main() {
    println!("{}", banner());
}

#[cfg(test)]
mod tests {
    use super::banner;

    #[test]
    fn banner_names_the_tool_and_version() {
        assert_eq!(banner(), format!("charybdis {}", env!("CARGO_PKG_VERSION")));
    }
}
