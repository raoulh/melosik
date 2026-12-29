use std::time::Duration;

use melosik_core::{NowPlaying, PlayMode, Track};

use super::Model;
use crate::TrackErrorData;
use crate::text::Label;

/// The banner of a track LMS cannot play, while the music goes on.
pub const TRACK_ERROR_HIDE_AFTER: Duration = Duration::from_secs(5);

/// Without the title: a stream changes its own while it plays.
#[derive(Clone, Debug, PartialEq)]
struct Playing {
    id: Option<i64>,
    url: Option<String>,
}

impl From<&Track> for Playing {
    fn from(track: &Track) -> Self {
        Self {
            id: track.id,
            url: track.url.clone(),
        }
    }
}

/// LMS opens the next track while the current one still plays, and tells of the failure then: the
/// music stops at the end of the current track, minutes later. The failure is kept until then.
#[derive(Clone, Debug)]
pub(super) struct Failed {
    title: Option<String>,
    at: Duration,
    /// Nothing plays because of it.
    stuck: bool,
    /// What played when it came, unless somebody has stopped it since.
    during: Option<Playing>,
    /// Another track has played since. LMS goes back to the first track of a queue that ends: a
    /// stop there says nothing of the failure, even on its own track.
    over: bool,
}

impl Failed {
    fn hide_at(&self) -> Duration {
        self.at + TRACK_ERROR_HIDE_AFTER
    }

    /// LMS names the track in its own title format, which may hold more than the title.
    fn names(&self, track: &Track) -> bool {
        self.title
            .as_ref()
            .is_none_or(|title| title.contains(&track.title))
    }
}

impl Model {
    pub(super) fn track_failed(&mut self, title: Option<&str>, at: Duration) {
        let playing = self
            .now
            .as_ref()
            .filter(|now| now.mode != PlayMode::Stop)
            .and_then(|now| now.track.as_ref());
        self.failed = Some(Failed {
            title: title.map(Into::into),
            at,
            stuck: playing.is_none(),
            during: playing.map(Into::into),
            over: false,
        });
    }

    /// Tells a stop caused by the failure from a stop asked by somebody: only the first leaves
    /// the player on another track than the one that played.
    pub(super) fn track_failure_follows(&mut self, now: &NowPlaying, at: Duration) {
        let Some(failed) = self.failed.as_mut() else {
            return;
        };
        let Some(track) = now.track.as_ref() else {
            self.failed = None;
            return;
        };
        let same = failed.title.as_ref() == Some(&track.title);
        let other = failed
            .during
            .as_ref()
            .is_some_and(|playing| *playing != track.into());
        match now.mode {
            PlayMode::Stop if failed.over => {}
            PlayMode::Stop if same || (other && failed.names(track)) => failed.stuck = true,
            PlayMode::Stop => failed.during = None,
            PlayMode::Play if same && at >= failed.hide_at() => self.failed = None,
            PlayMode::Play => {
                failed.stuck = false;
                if !same && (other || failed.during.is_none()) {
                    failed.over = true;
                }
            }
            PlayMode::Pause => {}
        }
    }

    pub(crate) fn track_error_view(&self, at: Duration) -> TrackErrorData {
        // No track is heard at all: this says more than what one of them became.
        if self.output_missing {
            return TrackErrorData {
                open: true,
                title: self.lang.label(Label::OutputNotFound).into(),
                ..TrackErrorData::default()
            };
        }
        match &self.failed {
            Some(failed) if failed.stuck || at < failed.hide_at() => TrackErrorData {
                open: true,
                title: self.lang.label(Label::CannotPlayTrack).into(),
                sub: failed.title.as_deref().unwrap_or_default().into(),
            },
            _ => TrackErrorData::default(),
        }
    }

    pub(crate) fn track_error_hide_at(&self, at: Duration) -> Option<Duration> {
        self.failed
            .as_ref()
            .filter(|failed| !failed.stuck)
            .map(Failed::hide_at)
            .filter(|end| *end > at)
    }

    pub(crate) fn track_error_close(&mut self) {
        self.failed = None;
        self.output_missing = false;
    }

    pub(super) fn track_error_forget(&mut self) {
        self.failed = None;
    }
}

#[cfg(test)]
mod tests {
    use melosik_core::UiUpdate;

    use super::*;
    use crate::text::Lang;

    const S: fn(u64) -> Duration = Duration::from_secs;

    fn told(mode: PlayMode, index: u32, title: &str) -> UiUpdate {
        UiUpdate::NowPlaying(NowPlaying {
            mode,
            index: Some(index),
            track: Some(Track {
                id: Some(i64::from(index)),
                title: title.into(),
                url: Some(format!("file:///music/{index}.flac")),
                ..Track::default()
            }),
            ..NowPlaying::default()
        })
    }

    fn error(title: &str) -> UiUpdate {
        let title = Some(title.into());
        UiUpdate::TrackError { title }
    }

    fn model(lang: Lang, updates: &[(u64, UiUpdate)]) -> Model {
        let mut model = Model::new(lang, "lms");
        for (at, update) in updates {
            model.apply(update, S(*at));
        }
        model
    }

    /// The title under the words, or nothing when the banner is not shown.
    fn shown(model: &Model, at: Duration) -> Option<String> {
        let view = model.track_error_view(at);
        view.open.then(|| view.sub.to_string())
    }

    fn angel() -> Option<String> {
        Some("Angel".into())
    }

    use PlayMode::{Pause, Play, Stop};

    #[test]
    fn the_words_are_those_of_the_app_and_the_title_that_of_the_track() {
        for (lang, words) in [
            (Lang::En, "Can’t play this track"),
            (Lang::Fr, "Impossible de lire ce morceau"),
        ] {
            let view = model(lang, &[(0, error("Angel"))]).track_error_view(S(0));
            assert_eq!((view.title.as_str(), view.sub.as_str()), (words, "Angel"));
        }
        let untitled = [(0, UiUpdate::TrackError { title: None })];
        assert_eq!(shown(&model(Lang::En, &untitled), S(0)), Some("".into()));
        assert_eq!(shown(&model(Lang::En, &[]), S(0)), None);
    }

    #[test]
    fn it_leaves_by_itself_when_the_music_goes_on() {
        let skipped = model(
            Lang::En,
            &[
                (0, told(Stop, 0, "Teardrop")),
                (10, error("Angel")),
                (11, told(Play, 2, "Risingson")),
            ],
        );
        assert_eq!(shown(&skipped, S(14)), angel());
        assert_eq!(skipped.track_error_hide_at(S(11)), Some(S(15)));
        assert_eq!(shown(&skipped, S(15)), None);
        assert_eq!(skipped.track_error_hide_at(S(15)), None);

        let during = model(
            Lang::En,
            &[(0, told(Play, 0, "Teardrop")), (10, error("Angel"))],
        );
        assert_eq!(shown(&during, S(14)), angel());
        assert_eq!(shown(&during, S(15)), None);
    }

    #[test]
    fn it_stays_when_nothing_plays_and_leaves_once_music_does() {
        let mut model = model(
            Lang::En,
            &[(0, told(Stop, 0, "Teardrop")), (10, error("Angel"))],
        );
        assert_eq!(model.track_error_hide_at(S(10)), None);
        model.apply(&told(Stop, 1, "Angel"), S(11));
        assert_eq!(shown(&model, S(7200)), angel());
        model.apply(&told(Play, 2, "Risingson"), S(7200));
        assert_eq!(shown(&model, S(7200)), None);
    }

    #[test]
    fn it_comes_back_when_the_queue_stops_on_the_track_minutes_later() {
        // LMS names the track in its own title format.
        for title in ["Angel", "02. Angel (Mezzanine)"] {
            let mut model = model(
                Lang::En,
                &[(0, told(Play, 0, "Teardrop")), (10, error(title))],
            );
            model.apply(&told(Pause, 0, "Teardrop"), S(60));
            model.apply(&told(Play, 0, "Teardrop"), S(90));
            assert_eq!(shown(&model, S(299)), None);
            model.apply(&told(Stop, 1, "Angel"), S(300));
            assert_eq!(shown(&model, S(300)), Some(title.into()));
            assert_eq!(shown(&model, S(7200)), Some(title.into()));
            assert_eq!(model.track_error_hide_at(S(300)), None);
        }
        let mut untitled = model(
            Lang::En,
            &[
                (0, told(Play, 0, "Teardrop")),
                (10, UiUpdate::TrackError { title: None }),
            ],
        );
        untitled.apply(&told(Stop, 1, "Angel"), S(300));
        assert_eq!(shown(&untitled, S(300)), Some("".into()));
    }

    #[test]
    fn a_stop_that_is_not_its_doing_shows_nothing() {
        let start = [(0, told(Play, 0, "Teardrop")), (10, error("Angel"))];
        // Somebody stops the current track.
        let mut stopped = model(Lang::En, &start);
        stopped.apply(&told(Stop, 0, "Teardrop"), S(60));
        assert_eq!(shown(&stopped, S(60)), None);
        // Another album is chosen, then stopped.
        let mut elsewhere = model(Lang::En, &start);
        elsewhere.apply(&told(Play, 5, "Risingson"), S(60));
        elsewhere.apply(&told(Stop, 6, "Exchange"), S(90));
        assert_eq!(shown(&elsewhere, S(90)), None);
        // The queue ends elsewhere.
        let mut ended = model(Lang::En, &start);
        ended.apply(&told(Stop, 5, "Risingson"), S(60));
        assert_eq!(shown(&ended, S(60)), None);
    }

    #[test]
    fn a_stop_that_is_not_its_doing_shows_nothing_without_a_title_either() {
        let start = [
            (0, told(Play, 0, "Teardrop")),
            (10, UiUpdate::TrackError { title: None }),
        ];
        let mut stopped = model(Lang::En, &start);
        stopped.apply(&told(Stop, 0, "Teardrop"), S(60));
        stopped.apply(&told(Stop, 5, "Risingson"), S(90));
        assert_eq!(shown(&stopped, S(90)), None);
        let mut elsewhere = model(Lang::En, &start);
        elsewhere.apply(&told(Play, 5, "Risingson"), S(60));
        elsewhere.apply(&told(Stop, 6, "Exchange"), S(90));
        assert_eq!(shown(&elsewhere, S(90)), None);
    }

    #[test]
    fn a_queue_that_ends_back_on_the_track_shows_nothing() {
        // The track is the first of the queue, or is opened while an earlier one plays.
        for before in [told(Stop, 0, "Angel"), told(Play, 7, "Teardrop")] {
            let mut model = model(Lang::En, &[(0, before), (10, error("Angel"))]);
            model.apply(&told(Play, 1, "Risingson"), S(11));
            assert_eq!(shown(&model, S(14)), angel());
            assert_eq!(shown(&model, S(15)), None);
            model.apply(&told(Play, 2, "Exchange"), S(300));
            model.apply(&told(Stop, 0, "Angel"), S(600));
            assert_eq!(shown(&model, S(600)), None);
            assert_eq!(model.track_error_hide_at(S(600)), None);
        }
    }

    #[test]
    fn it_ends_its_time_when_the_music_stops_after_another_track() {
        let mut model = model(
            Lang::En,
            &[(0, told(Stop, 0, "Angel")), (10, error("Angel"))],
        );
        model.apply(&told(Play, 1, "Risingson"), S(11));
        model.apply(&told(Stop, 0, "Angel"), S(12));
        assert_eq!(shown(&model, S(14)), angel());
        assert_eq!(shown(&model, S(15)), None);
    }

    #[test]
    fn it_stays_when_the_track_starts_then_stops_within_its_time() {
        let model = model(
            Lang::En,
            &[
                (0, told(Stop, 0, "Teardrop")),
                (10, error("Angel")),
                (11, told(Play, 1, "Angel")),
                (12, told(Stop, 1, "Angel")),
            ],
        );
        assert_eq!(shown(&model, S(7200)), angel());
    }

    #[test]
    fn a_stream_that_changes_its_title_is_still_the_same_track() {
        let mut model = model(
            Lang::En,
            &[(0, told(Play, 0, "Teardrop")), (10, error("Angel"))],
        );
        model.apply(&told(Play, 0, "Teardrop (live)"), S(60));
        model.apply(&told(Stop, 1, "Angel"), S(300));
        assert_eq!(shown(&model, S(7200)), angel());
    }

    #[test]
    fn it_stays_when_every_track_fails() {
        let mut model = model(Lang::En, &[(0, told(Play, 9, "Teardrop"))]);
        for (index, title) in [(0, "Risingson"), (1, "Exchange"), (2, "Angel")] {
            model.apply(&error(title), S(10));
            model.apply(&told(Stop, index, title), S(10));
        }
        assert_eq!(shown(&model, S(7200)), angel());
    }

    #[test]
    fn the_track_that_plays_after_all_is_forgotten() {
        let mut model = model(
            Lang::En,
            &[(0, told(Play, 0, "Teardrop")), (10, error("Angel"))],
        );
        model.apply(&told(Play, 1, "Angel"), S(60));
        model.apply(&told(Stop, 1, "Angel"), S(90));
        assert_eq!(shown(&model, S(90)), None);
    }

    #[test]
    fn several_errors_leave_one_message_with_the_last_title() {
        let mut model = model(
            Lang::En,
            &[
                (0, told(Stop, 0, "Teardrop")),
                (10, error("Teardrop")),
                (11, error("Angel")),
            ],
        );
        assert_eq!(shown(&model, S(11)), angel());
        model.track_error_close();
        assert_eq!(shown(&model, S(11)), None);
    }

    #[test]
    fn a_missing_output_has_its_words_and_no_title() {
        for (lang, words) in [
            (Lang::En, "Sound output not found"),
            (Lang::Fr, "Sortie son introuvable"),
        ] {
            let view = model(lang, &[(0, UiUpdate::OutputMissing(true))]).track_error_view(S(0));
            assert_eq!((view.title.as_str(), view.sub.as_str()), (words, ""));
        }
    }

    #[test]
    fn a_missing_output_stays_until_it_is_back() {
        let mut model = model(
            Lang::En,
            &[
                (0, told(Play, 0, "Teardrop")),
                (10, UiUpdate::OutputMissing(true)),
            ],
        );
        model.apply(&told(Pause, 0, "Teardrop"), S(11));
        model.apply(&told(Play, 1, "Angel"), S(12));
        model.apply(&UiUpdate::NowPlaying(NowPlaying::default()), S(13));
        model.apply(&UiUpdate::ServerChanged, S(14));
        assert_eq!(shown(&model, S(7200)), Some("".into()));
        assert_eq!(model.track_error_hide_at(S(14)), None);
        model.apply(&UiUpdate::OutputMissing(false), S(7200));
        assert_eq!(shown(&model, S(7200)), None);
    }

    #[test]
    fn a_missing_output_comes_before_a_track_and_a_touch_closes_both() {
        let missing = |on| (10, UiUpdate::OutputMissing(on));
        let track = (10, error("Angel"));
        for updates in [
            [track.clone(), missing(true)],
            [missing(true), track.clone()],
        ] {
            let mut model = model(Lang::En, &updates);
            assert_eq!(shown(&model, S(11)), Some("".into()));
            model.track_error_close();
            assert_eq!(shown(&model, S(11)), None);
        }
        // The track that could not be read is told once the sound is back.
        let back = model(Lang::En, &[missing(true), track, missing(false)]);
        assert_eq!(shown(&back, S(11)), angel());
    }

    #[test]
    fn it_goes_with_the_queue_and_with_the_server() {
        let stuck = || model(Lang::En, &[(0, error("Angel"))]);
        let mut emptied = stuck();
        emptied.apply(&UiUpdate::NowPlaying(NowPlaying::default()), S(1));
        assert_eq!(shown(&emptied, S(1)), None);
        let mut moved = stuck();
        moved.apply(&UiUpdate::ServerChanged, S(1));
        assert_eq!(shown(&moved, S(1)), None);
        // A server lost for a moment changes nothing.
        let mut lost = stuck();
        lost.apply(&UiUpdate::Network(false), S(1));
        assert_eq!(shown(&lost, S(1)), angel());
    }
}
