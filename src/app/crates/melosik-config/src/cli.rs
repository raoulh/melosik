//! Command line. Hand-written rather than clap: the errors must follow the config error format
//! and squeezelite's glued short options (`-nName`) must keep working.

use std::path::PathBuf;

use crate::error::ConfigError;
use crate::schema::{Backend, Level, LogFormat, Resample};

pub const USAGE: &str = "\
usage: melosik [options]

  -n <name>             player name                 -m <mac>     player MAC
  -s <host>[:<port>]    LMS server                  -o <output>  ALSA output, file:<path>, null
  -a <ms>:<periods>     ALSA buffer                 -b <kb>:<kb> stream and output buffers
  -r <rates>            sample rates                -p <prio>    realtime priority, 1-99
  -V <control>          mixer control               -C <s>       close the output when idle
  -l                    list the ALSA outputs
  -u, -R                convert a rate missing from -r; no squeezelite recipe
  --config <file>       config file                 --data-dir, --cache-dir <dir>
  --headless            no UI                       --backend auto|linuxkms|winit
  --size <WxH>          window size                 --scale <f>  UI scale, 0.5-3
  --log-level <level>   error|warn|info|debug|trace --log-format text|json
  --metrics             periodic measurements       --ready-file <file>  there while it runs
  --check-config        print the loaded config     --print-default-config
  --version             --help";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    Run,
    Help,
    Version,
    CheckConfig,
    PrintDefaultConfig,
    ListOutputs,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cli {
    pub action: Action,
    pub config: Option<PathBuf>,
    /// Only on the command line: it is agreed with whoever launches the process.
    pub ready_file: Option<PathBuf>,
    pub set: Overrides,
}

/// Values given on the command line; each one wins over the file and the environment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overrides {
    pub name: Option<String>,
    pub mac: Option<String>,
    pub host: Option<String>,
    pub slimproto_port: Option<u16>,
    pub output: Option<String>,
    pub alsa_buffer_ms: Option<u32>,
    pub alsa_periods: Option<u32>,
    pub stream_buffer_kb: Option<u32>,
    pub output_buffer_kb: Option<u32>,
    pub rates: Option<Vec<u32>>,
    pub realtime_priority: Option<u8>,
    pub mixer: Option<String>,
    pub close_idle_s: Option<u32>,
    pub resample: Option<Resample>,
    pub data_dir: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub headless: bool,
    pub backend: Option<Backend>,
    pub size: Option<(u32, u32)>,
    pub scale: Option<f64>,
    pub log_level: Option<Level>,
    pub log_format: Option<LogFormat>,
    pub metrics: bool,
}

const VALUE_SHORT: &[&str] = &["-n", "-m", "-s", "-o", "-a", "-b", "-r", "-p", "-V", "-C"];
const VALUE_LONG: &[&str] = &[
    "--config",
    "--ready-file",
    "--data-dir",
    "--cache-dir",
    "--backend",
    "--size",
    "--scale",
    "--log-level",
    "--log-format",
];

/// Parses the arguments after the program name. `--help` and `--version` win over anything,
/// even a bad option, so that they always answer.
pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Cli, ConfigError> {
    let args: Vec<String> = args.into_iter().collect();
    for a in &args {
        match a.as_str() {
            "--help" | "-h" => {
                return Ok(Cli {
                    action: Action::Help,
                    ..Cli::default()
                });
            }
            "--version" => {
                return Ok(Cli {
                    action: Action::Version,
                    ..Cli::default()
                });
            }
            _ => {}
        }
    }
    let mut cli = Cli::default();
    let mut it = args.into_iter().peekable();
    while let Some(arg) = it.next() {
        let (opt, inline) = split_option(&arg);
        // squeezelite takes an optional recipe after -u and -R, glued or as the next word.
        if (opt == "-u" || opt == "-R")
            && (inline.is_some() || it.peek().is_some_and(|a| !a.starts_with('-')))
        {
            return Err(ConfigError::option(
                &opt,
                "resampler parameters are not supported: only a rate missing from audio.rates is converted",
            ));
        }
        let takes_value = VALUE_SHORT.contains(&opt.as_str()) || VALUE_LONG.contains(&opt.as_str());
        let value = match (takes_value, inline) {
            (true, Some(v)) => v,
            (true, None) => it
                .next()
                .ok_or_else(|| ConfigError::option(&opt, "needs a value"))?,
            (false, Some(_)) => return Err(ConfigError::option(&opt, "takes no value")),
            (false, None) => String::new(),
        };
        apply(&mut cli, &opt, value)?;
    }
    Ok(cli)
}

/// `--opt=value` and squeezelite's `-nvalue`.
fn split_option(arg: &str) -> (String, Option<String>) {
    if let Some(long) = arg.strip_prefix("--") {
        return match long.split_once('=') {
            Some((k, v)) => (format!("--{k}"), Some(v.to_owned())),
            None => (arg.to_owned(), None),
        };
    }
    match arg.char_indices().nth(2) {
        Some((i, _)) if arg.starts_with('-') => (arg[..i].to_owned(), Some(arg[i..].to_owned())),
        _ => (arg.to_owned(), None),
    }
}

fn apply(cli: &mut Cli, opt: &str, v: String) -> Result<(), ConfigError> {
    let s = &mut cli.set;
    match opt {
        "-n" => s.name = Some(v),
        "-m" => s.mac = Some(crate::check_mac(&v).map_err(|p| ConfigError::option(opt, p))?),
        "-s" => {
            let (host, port) = match v.rsplit_once(':') {
                Some((h, p)) => (h.to_owned(), Some(number(opt, p)?)),
                None => (v, None),
            };
            if host.is_empty() {
                return Err(ConfigError::option(opt, "empty host"));
            }
            s.host = Some(host);
            s.slimproto_port = port;
        }
        "-o" => s.output = Some(v),
        "-a" => {
            let parts: Vec<&str> = v.split(':').collect();
            if parts.len() > 2 {
                return Err(ConfigError::option(
                    opt,
                    "only <ms>:<periods> is supported (no format or mmap fields)",
                ));
            }
            if let Some(ms) = optional(opt, parts[0])? {
                if ms > 500 {
                    return Err(ConfigError::option(
                        opt,
                        format!("{ms} looks like a size in bytes; give the buffer time in ms"),
                    ));
                }
                s.alsa_buffer_ms = Some(ms);
            }
            s.alsa_periods = parts
                .get(1)
                .map(|p| optional(opt, p))
                .transpose()?
                .flatten();
        }
        "-b" => {
            let (stream, output) = v.split_once(':').unwrap_or((&v, ""));
            s.stream_buffer_kb = optional(opt, stream)?;
            if let Some(kb) = s.stream_buffer_kb {
                crate::at_least(kb, crate::MIN_STREAM_BUFFER_KB)
                    .map_err(|e| ConfigError::option(opt, e))?;
            }
            s.output_buffer_kb = optional(opt, output)?;
        }
        "-r" => s.rates = Some(rates(opt, &v)?),
        "-p" => {
            let p: u8 = number(opt, &v)?;
            if !(1..=99).contains(&p) {
                return Err(ConfigError::option(opt, format!("{p} is outside [1, 99]")));
            }
            s.realtime_priority = Some(p);
        }
        "-V" => s.mixer = Some(v),
        "-C" => s.close_idle_s = Some(number(opt, &v)?),
        "-u" | "-R" => s.resample = Some(Resample::Auto),
        "-l" => cli.action = Action::ListOutputs,
        "--config" => cli.config = Some(v.into()),
        "--ready-file" => cli.ready_file = Some(absolute(opt, v)?),
        "--data-dir" => s.data_dir = Some(absolute(opt, v)?),
        "--cache-dir" => s.cache_dir = Some(absolute(opt, v)?),
        "--headless" => s.headless = true,
        "--backend" => {
            s.backend = Some(match v.as_str() {
                "auto" => Backend::Auto,
                "linuxkms" => Backend::Linuxkms,
                "winit" => Backend::Winit,
                _ => {
                    return Err(ConfigError::option(
                        opt,
                        format!(
                            "unknown value \"{v}\", expected one of \"auto\", \"linuxkms\", \"winit\""
                        ),
                    ));
                }
            })
        }
        "--size" => s.size = Some(crate::parse_size(&v).map_err(|p| ConfigError::option(opt, p))?),
        "--scale" => {
            let f: f64 = number(opt, &v)?;
            s.scale = Some(crate::check_scale(f).map_err(|p| ConfigError::option(opt, p))?);
        }
        "--log-level" => {
            s.log_level = Some(match v.as_str() {
                "error" => Level::Error,
                "warn" => Level::Warn,
                "info" => Level::Info,
                "debug" => Level::Debug,
                "trace" => Level::Trace,
                _ => {
                    return Err(ConfigError::option(
                        opt,
                        format!(
                            "unknown value \"{v}\", expected one of \"error\", \"warn\", \"info\", \"debug\", \"trace\""
                        ),
                    ));
                }
            })
        }
        "--log-format" => {
            s.log_format = Some(match v.as_str() {
                "text" => LogFormat::Text,
                "json" => LogFormat::Json,
                _ => {
                    return Err(ConfigError::option(
                        opt,
                        format!("unknown value \"{v}\", expected one of \"text\", \"json\""),
                    ));
                }
            })
        }
        "--metrics" => s.metrics = true,
        "--check-config" => cli.action = Action::CheckConfig,
        "--print-default-config" => cli.action = Action::PrintDefaultConfig,
        _ => return Err(ConfigError::option(opt, "unknown option")),
    }
    Ok(())
}

fn number<T: std::str::FromStr>(opt: &str, v: &str) -> Result<T, ConfigError> {
    v.parse()
        .map_err(|_| ConfigError::option(opt, format!("\"{v}\" is not a valid number")))
}

/// squeezelite leaves a field empty to keep its default.
fn optional(opt: &str, v: &str) -> Result<Option<u32>, ConfigError> {
    if v.is_empty() {
        Ok(None)
    } else {
        number(opt, v).map(Some)
    }
}

fn absolute(opt: &str, v: String) -> Result<PathBuf, ConfigError> {
    let p = PathBuf::from(v);
    if p.is_absolute() {
        Ok(p)
    } else {
        Err(ConfigError::option(opt, "must be an absolute path"))
    }
}

/// The rates squeezelite probes, highest first; a single value or a range selects among them.
const STANDARD_RATES: &[u32] = &[
    768000, 705600, 384000, 352800, 192000, 176400, 96000, 88200, 48000, 44100, 32000, 24000,
    22050, 16000, 12000, 11025, 8000,
];

/// `<max>`, `<min>-<max>` or `<r1>,<r2>,…`, as squeezelite reads `-r`.
fn rates(opt: &str, v: &str) -> Result<Vec<u32>, ConfigError> {
    if v.contains(':') {
        return Err(ConfigError::option(
            opt,
            "the :<delay> part is not supported",
        ));
    }
    let pick = |min: u32, max: u32| -> Vec<u32> {
        STANDARD_RATES
            .iter()
            .copied()
            .filter(|r| (min..=max).contains(r))
            .collect()
    };
    let list = if let Some((min, max)) = v.split_once('-') {
        pick(number(opt, min)?, number(opt, max)?)
    } else if v.contains(',') {
        v.split(',')
            .map(|r| number(opt, r))
            .collect::<Result<_, _>>()?
    } else {
        pick(0, number(opt, v)?)
    };
    if list.is_empty() {
        return Err(ConfigError::option(
            opt,
            format!("\"{v}\" selects no sample rate"),
        ));
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, ConfigError> {
        parse_args(args.iter().map(|a| a.to_string()))
    }

    fn set(args: &[&str]) -> Overrides {
        parse(args).unwrap().set
    }

    fn err(args: &[&str]) -> String {
        parse(args).unwrap_err().to_string()
    }

    #[test]
    fn no_argument_runs_with_nothing_overridden() {
        assert_eq!(parse(&[]).unwrap(), Cli::default());
    }

    #[test]
    fn help_and_version_win_over_bad_options() {
        assert_eq!(parse(&["--bogus", "--help"]).unwrap().action, Action::Help);
        assert_eq!(parse(&["-h"]).unwrap().action, Action::Help);
        assert_eq!(
            parse(&["--scale", "9", "--version"]).unwrap().action,
            Action::Version
        );
    }

    #[test]
    fn actions() {
        assert_eq!(
            parse(&["--check-config"]).unwrap().action,
            Action::CheckConfig
        );
        assert_eq!(
            parse(&["--print-default-config"]).unwrap().action,
            Action::PrintDefaultConfig
        );
        assert_eq!(parse(&["-l"]).unwrap().action, Action::ListOutputs);
        assert_eq!(
            parse(&["--config", "/x.toml"]).unwrap().config,
            Some("/x.toml".into())
        );
        assert_eq!(
            parse(&["--config=/y.toml"]).unwrap().config,
            Some("/y.toml".into())
        );
    }

    #[test]
    fn squeezelite_short_options() {
        let s = set(&[
            "-n",
            "Kitchen",
            "-mab:cd:ef:12:34:56",
            "-s",
            "lms:3484",
            "-o",
            "hw:0",
            "-V",
            "Digital",
            "-C",
            "5",
            "-p",
            "45",
        ]);
        assert_eq!(s.name.as_deref(), Some("Kitchen"));
        assert_eq!(s.mac.as_deref(), Some("ab:cd:ef:12:34:56"));
        assert_eq!(
            (s.host.as_deref(), s.slimproto_port),
            (Some("lms"), Some(3484))
        );
        assert_eq!(s.output.as_deref(), Some("hw:0"));
        assert_eq!(s.mixer.as_deref(), Some("Digital"));
        assert_eq!(s.close_idle_s, Some(5));
        assert_eq!(s.realtime_priority, Some(45));
        let s = set(&["-s", "lms"]);
        assert_eq!((s.host.as_deref(), s.slimproto_port), (Some("lms"), None));
    }

    #[test]
    fn resampling_takes_no_squeezelite_recipe() {
        assert_eq!(set(&[]).resample, None);
        assert_eq!(set(&["-u"]).resample, Some(Resample::Auto));
        assert_eq!(set(&["-R", "-n", "x"]).resample, Some(Resample::Auto));
        for args in [&["-uvhE"][..], &["-R", "vLX"], &["-u", "hE", "-n", "x"]] {
            assert!(
                err(args).contains(": resampler parameters are not supported"),
                "{args:?}"
            );
        }
    }

    #[test]
    fn buffers_keep_empty_fields_at_their_default() {
        let s = set(&["-a", "80:2", "-b", "4096:8192"]);
        assert_eq!((s.alsa_buffer_ms, s.alsa_periods), (Some(80), Some(2)));
        assert_eq!(
            (s.stream_buffer_kb, s.output_buffer_kb),
            (Some(4096), Some(8192))
        );
        let s = set(&["-a", ":3", "-b", ":100"]);
        assert_eq!((s.alsa_buffer_ms, s.alsa_periods), (None, Some(3)));
        assert_eq!((s.stream_buffer_kb, s.output_buffer_kb), (None, Some(100)));
        let s = set(&["-a", "60", "-b", "64"]);
        assert_eq!((s.alsa_buffer_ms, s.alsa_periods), (Some(60), None));
        assert_eq!((s.stream_buffer_kb, s.output_buffer_kb), (Some(64), None));
    }

    #[test]
    fn rates_as_squeezelite_reads_them() {
        assert_eq!(set(&["-r", "48000"]).rates.unwrap()[..2], [48000, 44100]);
        assert_eq!(
            set(&["-r", "44100-96000"]).rates,
            Some(vec![96000, 88200, 48000, 44100])
        );
        assert_eq!(set(&["-r", "44100,48000"]).rates, Some(vec![44100, 48000]));
        assert!(err(&["-r", "44100:500"]).contains("-r: the :<delay> part is not supported"));
        assert!(err(&["-r", "1-2"]).contains("selects no sample rate"));
        assert!(err(&["-r", "x"]).contains("not a valid number"));
    }

    #[test]
    fn long_options() {
        let s = set(&[
            "--data-dir",
            "/d",
            "--cache-dir=/c",
            "--headless",
            "--backend",
            "winit",
            "--size",
            "800x480",
            "--scale",
            "1.5",
            "--log-level",
            "trace",
            "--log-format",
            "json",
            "--metrics",
        ]);
        assert_eq!(
            (s.data_dir, s.cache_dir),
            (Some("/d".into()), Some("/c".into()))
        );
        assert!(s.headless && s.metrics);
        assert_eq!(s.backend, Some(Backend::Winit));
        assert_eq!(s.size, Some((800, 480)));
        assert_eq!(s.scale, Some(1.5));
        assert_eq!(
            (s.log_level, s.log_format),
            (Some(Level::Trace), Some(LogFormat::Json))
        );
        assert_eq!(set(&["--backend=auto"]).backend, Some(Backend::Auto));
        assert_eq!(
            set(&["--backend=linuxkms"]).backend,
            Some(Backend::Linuxkms)
        );
        assert_eq!(
            set(&["--log-format=text"]).log_format,
            Some(LogFormat::Text)
        );
        for (name, level) in [
            ("error", Level::Error),
            ("warn", Level::Warn),
            ("info", Level::Info),
            ("debug", Level::Debug),
        ] {
            assert_eq!(set(&["--log-level", name]).log_level, Some(level));
        }
    }

    #[test]
    fn the_ready_file_is_set_only_by_its_option_and_the_last_one_wins() {
        assert_eq!(parse(&["--headless"]).unwrap().ready_file, None);
        for args in [
            &["--ready-file", "/r"][..],
            &["--ready-file=/r"],
            &["--ready-file", "/old", "--ready-file", "/r"],
        ] {
            let cli = parse(args).unwrap();
            assert_eq!(cli.ready_file, Some("/r".into()), "{args:?}");
            assert_eq!(cli.set, Overrides::default());
        }
        assert!(USAGE.contains("--ready-file"));
    }

    #[test]
    fn errors_name_the_option() {
        assert_eq!(
            err(&["--scale", "7.0"]),
            "melosik: config error: --scale: 7.0 is outside [0.5, 3]"
        );
        assert_eq!(
            err(&["--bogus"]),
            "melosik: config error: --bogus: unknown option"
        );
        assert_eq!(
            err(&["-c", "flac"]),
            "melosik: config error: -c: unknown option"
        );
        assert!(err(&["--config"]).ends_with("--config: needs a value"));
        assert!(err(&["--headless=yes"]).ends_with("--headless: takes no value"));
        assert!(err(&["-a", "80:2:16:1"]).contains("-a: only <ms>:<periods>"));
        assert!(err(&["-a", "4096:2"]).contains("size in bytes"));
        assert!(err(&["-p", "0"]).ends_with("-p: 0 is outside [1, 99]"));
        assert!(err(&["-b", "63"]).ends_with("-b: 63 must be at least 64"));
        assert!(err(&["-p", "100"]).ends_with("-p: 100 is outside [1, 99]"));
        assert!(err(&["-m", "zz"]).contains("-m: "));
        assert!(err(&["-s", ":3483"]).ends_with("-s: empty host"));
        assert!(err(&["-s", "h:port"]).contains("not a valid number"));
        assert!(err(&["--data-dir", "rel"]).ends_with("--data-dir: must be an absolute path"));
        assert!(err(&["--ready-file", "rel"]).ends_with("--ready-file: must be an absolute path"));
        assert!(err(&["--ready-file"]).ends_with("--ready-file: needs a value"));
        assert!(err(&["--cache-dir", "rel"]).ends_with("--cache-dir: must be an absolute path"));
        assert!(err(&["--backend", "qt"]).contains("unknown value \"qt\""));
        assert!(err(&["--log-level", "loud"]).contains("unknown value \"loud\""));
        assert!(err(&["--log-format", "xml"]).contains("unknown value \"xml\""));
        assert!(err(&["--size", "big"]).contains("--size: "));
        assert!(err(&["--scale", "big"]).contains("not a valid number"));
        assert!(err(&["x"]).ends_with("x: unknown option"));
    }

    #[test]
    fn a_word_without_a_dash_is_never_split_into_option_and_value() {
        assert!(err(&["flac"]).ends_with("flac: unknown option"));
        assert!(err(&["abc=1"]).ends_with("abc=1: unknown option"));
        assert_eq!(split_option("flac"), ("flac".to_owned(), None));
        assert_eq!(
            split_option("-nfoo"),
            ("-n".to_owned(), Some("foo".to_owned()))
        );
    }

    #[test]
    fn the_alsa_buffer_limit_is_500_ms_inclusive() {
        assert_eq!(set(&["-a", "500"]).alsa_buffer_ms, Some(500));
        assert!(err(&["-a", "501"]).contains("size in bytes"));
    }

    #[test]
    fn every_log_level_is_understood() {
        for name in ["error", "warn", "info", "debug", "trace"] {
            let level = set(&["--log-level", name]).log_level.unwrap();
            assert_eq!(level.as_str(), name);
        }
    }
}
