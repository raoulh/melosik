//! Cargo only warns when a `[patch]` no longer matches the version asked for, and builds the
//! published crate instead. The other tests do not go through the backend, so they stay green.

const BACKEND: &str = "i-slint-backend-linuxkms";

fn check(lock: &str) -> Result<(), &'static str> {
    if lock.contains("[[patch.unused]]") {
        return Err("a patch is not used");
    }
    let name = format!("name = \"{BACKEND}\"");
    let mut packages = lock
        .split("[[package]]")
        .filter(|package| package.lines().any(|line| line == name))
        .peekable();
    if packages.peek().is_none() {
        return Err("the backend is not in the lock file");
    }
    if packages.any(|package| package.lines().any(|line| line.starts_with("source ="))) {
        return Err("the backend comes from a registry");
    }
    Ok(())
}

#[test]
fn the_backend_is_the_vendored_copy() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock");
    let lock = std::fs::read_to_string(path).unwrap();
    assert_eq!(check(&lock), Ok(()), "see src/app/vendor/README.md");
}

#[test]
fn a_lock_file_that_lost_the_copy_is_refused() {
    let copy = format!("[[package]]\nname = \"{BACKEND}\"\nversion = \"1.0.0\"\n");
    let registry = "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
    assert_eq!(check(&copy), Ok(()));

    let unused = format!("{copy}\n[[patch.unused]]\nname = \"{BACKEND}\"\n");
    assert_eq!(check(&unused), Err("a patch is not used"));
    let dependency_only =
        format!("[[package]]\nname = \"other\"\ndependencies = [\n \"{BACKEND}\",\n]\n");
    assert_eq!(
        check(&dependency_only),
        Err("the backend is not in the lock file")
    );
    let both = format!("{copy}\n{copy}{registry}");
    assert_eq!(check(&both), Err("the backend comes from a registry"));
}
