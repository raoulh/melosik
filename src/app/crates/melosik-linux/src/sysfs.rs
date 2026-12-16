use std::fs;
use std::io;
use std::path::Path;
use std::str::FromStr;

/// Reads a sysfs attribute as a number; a bad value names the file, as sysfs reports nothing else.
pub(crate) fn read_number<T: FromStr>(path: &Path) -> io::Result<T> {
    let text = fs::read_to_string(path)?;
    text.trim().parse().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: not a number: {:?}", path.display(), text.trim()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_trimmed_and_bad_values_named() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("value");
        fs::write(&file, " 42\n").unwrap();
        assert_eq!(read_number::<u32>(&file).unwrap(), 42);
        fs::write(&file, "x\n").unwrap();
        let e = read_number::<u32>(&file).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        assert_eq!(
            e.to_string(),
            format!("{}: not a number: \"x\"", file.display())
        );
        let missing = read_number::<u32>(&dir.path().join("none")).unwrap_err();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
    }
}
