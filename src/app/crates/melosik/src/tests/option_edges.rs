use super::*;

const AUDIO_OFF: &str = "[audio]\nresample = \"off\"\nclose_idle_s = 20\n";

/// The desktop config with the audio keys the options must be able to override.
fn file(dir: &Path) -> String {
    let text = fs::read_to_string(DESKTOP).unwrap();
    assert_eq!(text.matches("[audio]\n").count(), 1);
    let path = dir.join("melosik.toml");
    fs::write(&path, text.replace("[audio]\n", AUDIO_OFF)).unwrap();
    path.display().to_string()
}

fn config_of(args: &[&str]) -> Config {
    match run(args) {
        Start::Run(launch) => launch.config,
        Start::Fail(text) => panic!("{args:?} stops: {text}"),
        _ => panic!("{args:?} does not run"),
    }
}

fn refusal(args: &[&str]) -> String {
    match run(args) {
        Start::Fail(text) => text,
        _ => panic!("{args:?} is accepted"),
    }
}

#[test]
fn the_file_settings_hold_until_an_option_overrides_them() {
    let dir = tempfile::tempdir().unwrap();
    let f = file(dir.path());
    let c = config_of(&["--config", &f]);
    assert_eq!(
        (c.audio.resample, c.audio.close_idle_s),
        (Resample::Off, Some(20))
    );
    let c = config_of(&["--config", &f, "-u"]);
    assert_eq!(
        (c.audio.resample, c.audio.close_idle_s),
        (Resample::Auto, Some(20))
    );
    let c = config_of(&["--config", &f, "-C", "5"]);
    assert_eq!(
        (c.audio.resample, c.audio.close_idle_s),
        (Resample::Off, Some(5))
    );
    let c = config_of(&["--config", &f, "-C", "0"]);
    assert_eq!(
        c.audio.close_idle_s,
        Some(0),
        "zero is kept, it means never"
    );
}

#[test]
fn both_resampling_flags_in_any_order_and_repeated_give_auto() {
    let dir = tempfile::tempdir().unwrap();
    let f = file(dir.path());
    for tail in [
        &["-R"][..],
        &["-u", "-R"],
        &["-R", "-u", "-u"],
        &["-u", "-n", "x"],
    ] {
        let mut args = vec!["--config", f.as_str()];
        args.extend_from_slice(tail);
        assert_eq!(config_of(&args).audio.resample, Resample::Auto, "{tail:?}");
    }
}

#[test]
fn a_resampler_recipe_stops_the_start_whatever_else_is_asked() {
    for tail in [
        &["-u", "hE"][..],
        &["-R", "vLX"],
        &["-uvhE"],
        &["-Rvhe"],
        &["-n", "x", "-u", "hE", "-C", "5"],
    ] {
        let mut args = vec!["--config", DESKTOP];
        args.extend_from_slice(tail);
        let text = refusal(&args);
        assert!(
            text.contains("resampler parameters are not supported"),
            "{text}"
        );
        assert!(text.contains("-u") || text.contains("-R"), "{text}");
    }
}

#[test]
fn a_bad_idle_time_stops_the_start_with_the_option_in_the_message() {
    for (tail, why) in [
        (&["-C", "soon"][..], "not a valid number"),
        (&["-C", "-1"], "not a valid number"),
        (&["-C", "1.5"], "not a valid number"),
        (&["-C", "4294967296"], "not a valid number"),
        (&["-C", ""], "not a valid number"),
        (&["-C"], "needs a value"),
    ] {
        let mut args = vec!["--config", DESKTOP];
        args.extend_from_slice(tail);
        let text = refusal(&args);
        assert!(
            text.contains("-C") && text.contains(why),
            "{tail:?}: {text}"
        );
    }
}

#[test]
fn the_largest_idle_time_a_number_holds_is_kept() {
    let c = config_of(&["--config", DESKTOP, "-C", "4294967295"]);
    assert_eq!(c.audio.close_idle_s, Some(u32::MAX));
}
