//! Command line of the melosik binary, kept free of I/O so that it is tested on the host.

use std::fmt;

pub const USAGE: &str = "\
usage: melosik [--backend winit|linuxkms]
       melosik --version | --help

  --backend NAME  display backend; default: SLINT_BACKEND, then Slint's own choice";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Winit,
    LinuxKms,
}

impl Backend {
    pub fn slint_name(self) -> &'static str {
        match self {
            Backend::Winit => "winit",
            Backend::LinuxKms => "linuxkms",
        }
    }

    fn parse(name: &str) -> Result<Self, ArgError> {
        match name {
            "winit" => Ok(Backend::Winit),
            "linuxkms" => Ok(Backend::LinuxKms),
            other => Err(ArgError::UnknownBackend(other.to_owned())),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// `None` leaves the choice to Slint, which honours `SLINT_BACKEND`.
    Run(Option<Backend>),
    Version,
    Help,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ArgError {
    MissingValue(&'static str),
    UnknownBackend(String),
    UnknownOption(String),
}

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgError::MissingValue(opt) => write!(f, "{opt} needs a value"),
            ArgError::UnknownBackend(name) => {
                write!(f, "unknown backend '{name}' (expected winit or linuxkms)")
            }
            ArgError::UnknownOption(opt) => write!(f, "unknown option '{opt}'"),
        }
    }
}

impl std::error::Error for ArgError {}

/// Parses the arguments that follow the program name.
pub fn parse_args<I>(args: I) -> Result<Command, ArgError>
where
    I: IntoIterator<Item = String>,
{
    let mut backend = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => return Ok(Command::Version),
            "--help" | "-h" => return Ok(Command::Help),
            "--backend" => {
                let name = args.next().ok_or(ArgError::MissingValue("--backend"))?;
                backend = Some(Backend::parse(&name)?);
            }
            other => match other.strip_prefix("--backend=") {
                Some(name) => backend = Some(Backend::parse(name)?),
                None => return Err(ArgError::UnknownOption(other.to_owned())),
            },
        }
    }
    Ok(Command::Run(backend))
}

/// Version line; the commit comes from bin/build, which knows the SHA-256 object ids.
pub fn version() -> String {
    format_version(env!("CARGO_PKG_VERSION"), option_env!("MELOSIK_GIT_SHA"))
}

fn format_version(version: &str, commit: Option<&str>) -> String {
    match commit {
        Some(sha) if !sha.is_empty() => format!("melosik {version} ({sha})"),
        _ => format!("melosik {version}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, ArgError> {
        parse_args(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn no_argument_leaves_the_backend_to_slint() {
        assert_eq!(parse(&[]), Ok(Command::Run(None)));
    }

    #[test]
    fn backend_is_chosen_at_launch() {
        assert_eq!(
            parse(&["--backend", "linuxkms"]),
            Ok(Command::Run(Some(Backend::LinuxKms)))
        );
        assert_eq!(
            parse(&["--backend=winit"]),
            Ok(Command::Run(Some(Backend::Winit)))
        );
        assert_eq!(
            parse(&["--backend", "winit", "--backend", "linuxkms"]),
            Ok(Command::Run(Some(Backend::LinuxKms)))
        );
    }

    #[test]
    fn backend_names_match_slint() {
        assert_eq!(Backend::Winit.slint_name(), "winit");
        assert_eq!(Backend::LinuxKms.slint_name(), "linuxkms");
    }

    #[test]
    fn version_and_help_win_over_other_arguments() {
        assert_eq!(
            parse(&["--backend", "winit", "--version"]),
            Ok(Command::Version)
        );
        assert_eq!(parse(&["-V"]), Ok(Command::Version));
        assert_eq!(parse(&["--help", "--bogus"]), Ok(Command::Help));
        assert_eq!(parse(&["-h"]), Ok(Command::Help));
    }

    #[test]
    fn bad_arguments_are_named_in_the_error() {
        let missing = parse(&["--backend"]).unwrap_err();
        assert_eq!(missing, ArgError::MissingValue("--backend"));
        assert_eq!(missing.to_string(), "--backend needs a value");

        let backend = parse(&["--backend", "qt"]).unwrap_err();
        assert_eq!(backend, ArgError::UnknownBackend("qt".into()));
        assert!(backend.to_string().contains("'qt'"));

        let option = parse(&["--fullscreen"]).unwrap_err();
        assert_eq!(option, ArgError::UnknownOption("--fullscreen".into()));
        assert!(option.to_string().contains("'--fullscreen'"));
    }

    #[test]
    fn version_names_the_commit_when_known() {
        assert_eq!(format_version("1.2.3", Some("abc")), "melosik 1.2.3 (abc)");
        assert_eq!(format_version("1.2.3", Some("")), "melosik 1.2.3");
        assert_eq!(format_version("1.2.3", None), "melosik 1.2.3");
        assert!(version().starts_with(concat!("melosik ", env!("CARGO_PKG_VERSION"))));
    }
}
