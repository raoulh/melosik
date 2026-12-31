//! Cargo only warns when a `[patch]` no longer matches the version asked for, and builds the
//! published crate instead, with its unsafe code: the sound is the same, so the other tests stay green.

const CRATE: &str = "ruaac";

fn check(lock: &str) -> Result<(), &'static str> {
    if lock.contains("[[patch.unused]]") {
        return Err("a patch is not used");
    }
    let name = format!("name = \"{CRATE}\"");
    let mut packages = lock
        .split("[[package]]")
        .filter(|package| package.lines().any(|line| line == name))
        .peekable();
    if packages.peek().is_none() {
        return Err("ruaac is not in the lock file");
    }
    if packages.any(|package| package.lines().any(|line| line.starts_with("source ="))) {
        return Err("ruaac comes from a registry");
    }
    Ok(())
}

#[test]
fn ruaac_is_the_vendored_copy() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock");
    let lock = std::fs::read_to_string(path).unwrap();
    assert_eq!(check(&lock), Ok(()), "see src/app/vendor/README.md");
}

#[test]
fn a_lock_file_that_lost_the_copy_is_refused() {
    let copy = format!("[[package]]\nname = \"{CRATE}\"\nversion = \"1.0.0\"\n");
    let registry = "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
    assert_eq!(check(&copy), Ok(()));

    let unused = format!("{copy}\n[[patch.unused]]\nname = \"{CRATE}\"\n");
    assert_eq!(check(&unused), Err("a patch is not used"));
    let dependency_only =
        format!("[[package]]\nname = \"other\"\ndependencies = [\n \"{CRATE}\",\n]\n");
    assert_eq!(
        check(&dependency_only),
        Err("ruaac is not in the lock file")
    );
    let both = format!("{copy}\n{copy}{registry}");
    assert_eq!(check(&both), Err("ruaac comes from a registry"));
}
