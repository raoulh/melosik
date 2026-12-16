use std::fmt;
use std::path::PathBuf;

/// A config or command-line error, printed as one line on stderr before exiting with code 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    /// `None` for a command-line option.
    pub file: Option<PathBuf>,
    /// 1-based line and column, when the parser knows them.
    pub position: Option<(usize, usize)>,
    /// Full dotted key, or the option name; empty when the whole file is at fault.
    pub key: String,
    pub problem: String,
}

impl ConfigError {
    pub(crate) fn option(option: &str, problem: impl Into<String>) -> Self {
        Self {
            file: None,
            position: None,
            key: option.to_owned(),
            problem: problem.into(),
        }
    }

    pub(crate) fn key(file: Option<PathBuf>, key: &str, problem: impl Into<String>) -> Self {
        Self {
            file,
            position: None,
            key: key.to_owned(),
            problem: problem.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("melosik: config error: ")?;
        if let Some(file) = &self.file {
            write!(f, "{}", file.display())?;
            if let Some((line, col)) = self.position {
                write!(f, ":{line}:{col}")?;
            }
            f.write_str(": ")?;
        }
        if !self.key.is_empty() {
            write!(f, "{}: ", self.key)?;
        }
        f.write_str(&self.problem)
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_follow_the_contract() {
        let mut e = ConfigError::key(Some("/etc/m.toml".into()), "inputs.knob.source", "bad");
        e.position = Some((14, 9));
        assert_eq!(
            e.to_string(),
            "melosik: config error: /etc/m.toml:14:9: inputs.knob.source: bad"
        );
        e.position = None;
        assert_eq!(
            e.to_string(),
            "melosik: config error: /etc/m.toml: inputs.knob.source: bad"
        );
        let e = ConfigError::option("--scale", "7.0 is outside [0.5, 3]");
        assert_eq!(
            e.to_string(),
            "melosik: config error: --scale: 7.0 is outside [0.5, 3]"
        );
        let e = ConfigError::key(Some("/tmp/x.toml".into()), "", "cannot read: gone");
        assert_eq!(
            e.to_string(),
            "melosik: config error: /tmp/x.toml: cannot read: gone"
        );
    }
}
