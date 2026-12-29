//! Decoding of `status`, `alarms` and `serverstatus` results.

use std::time::Duration;

use melosik_core::{
    AlarmSpec, CoverRef, LmsAlarm, NowPlaying, PlayMode, QueuePage, Repeat, SNOOZE_RANGE,
    ServerAlarm, ServerAlarmState, Shuffle, Track,
};
use serde_json::Value;

use crate::json::{as_bool, as_f64, field_str, field_u32};
use crate::slimbrowse::{ModelError, cover_ref};

/// Tags asked with every `status`: artist, album, duration, coverid, artwork flag and URL, and
/// the URL of the track.
pub const STATUS_TAGS: &str = "tags:aAlKcdju";

pub(crate) const SNOOZE_FIELD: &str = "alarm_snooze_seconds";
/// The `alarm_state` of an alarm that rings, told only with `alarmData:1`.
const RINGING: &str = "active";

fn seconds(v: Option<&Value>) -> Option<Duration> {
    v.and_then(as_f64)
        .and_then(|f| Duration::try_from_secs_f64(f).ok())
}

fn track_from(item: &Value) -> Track {
    let has_art = item.get("coverart").and_then(as_bool).unwrap_or(false);
    let cover = match (field_str(item, "artwork_url"), field_str(item, "coverid")) {
        (_, Some(id)) if has_art => Some(CoverRef::Artwork(id)),
        (Some(url), _) => Some(cover_ref(&url)),
        (None, _) if has_art => field_str(item, "id").map(CoverRef::Artwork),
        _ => None,
    };
    Track {
        id: field_str(item, "id").and_then(|id| id.parse().ok()),
        title: field_str(item, "title").unwrap_or_default(),
        artist: field_str(item, "artist").unwrap_or_default(),
        album: field_str(item, "album").unwrap_or_default(),
        duration: seconds(item.get("duration")),
        url: field_str(item, "url"),
        cover,
    }
}

fn playlist(result: &Value) -> &[Value] {
    result
        .get("playlist_loop")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// Player state from `status - 2`, the current track and the one after it, or from a `status`
/// subscription event.
pub fn now_playing_from_status(result: &Value) -> Result<NowPlaying, ModelError> {
    if !result.is_object() {
        return Err(ModelError::NotAnObject);
    }
    let mode = match result.get("mode").and_then(Value::as_str) {
        Some("play") => PlayMode::Play,
        Some("pause") => PlayMode::Pause,
        _ => PlayMode::Stop,
    };
    let index = field_u32(result, "playlist_cur_index");
    let volume = volume(result);
    let at = |index: Option<u32>| {
        playlist(result)
            .iter()
            .find(|t| index.is_some() && field_u32(t, "playlist index") == index)
    };
    let track = at(index)
        .or_else(|| playlist(result).first())
        .map(track_from);
    let next_cover = at(index.and_then(|i| i.checked_add(1))).and_then(|t| track_from(t).cover);
    Ok(NowPlaying {
        player_name: field_str(result, "player_name").unwrap_or_default(),
        player_connected: result
            .get("player_connected")
            .and_then(as_bool)
            .unwrap_or(false),
        power: result.get("power").and_then(as_bool),
        mode,
        waiting: result
            .get("waitingToPlay")
            .and_then(as_bool)
            .unwrap_or(false),
        rings: result.get("alarm_state").and_then(Value::as_str) == Some(RINGING),
        volume,
        muted: result
            .get("mixer volume")
            .and_then(as_f64)
            .is_some_and(|v| v < 0.0),
        elapsed: seconds(result.get("time")).unwrap_or_default(),
        index,
        tracks: field_u32(result, "playlist_tracks").unwrap_or(0),
        playlist_timestamp: playlist_timestamp(result),
        track,
        next_cover,
        repeat: match field_u32(result, "playlist repeat") {
            Some(0) => Some(Repeat::Off),
            Some(1) => Some(Repeat::One),
            Some(2) => Some(Repeat::All),
            _ => None,
        },
        shuffle: match field_u32(result, "playlist shuffle") {
            Some(0) => Some(Shuffle::Off),
            Some(1) => Some(Shuffle::Tracks),
            Some(2) => Some(Shuffle::Albums),
            _ => None,
        },
    })
}

/// A muted player reports its volume as a negative number: what plays is silence, and a volume
/// counted from the number would end it at once.
/// A player without volume control has no field at all, which is not a volume of 0.
fn volume(result: &Value) -> Option<u8> {
    let volume = result.get("mixer volume").and_then(as_f64)?;
    Some(volume.clamp(0.0, 100.0) as u8)
}

/// The server's alarm for this player, from a `status` asked with `alarmData:1`. A snooze
/// duration out of [`SNOOZE_RANGE`] is left out.
pub fn server_alarm_from_status(result: &Value) -> ServerAlarm {
    let state = match result.get("alarm_state").and_then(Value::as_str) {
        Some(RINGING) => Some(ServerAlarmState::Ringing),
        Some("snooze") => Some(ServerAlarmState::Snoozed),
        // `none` only means nothing within 24 hours.
        Some("set" | "none") => Some(ServerAlarmState::Idle),
        _ => None,
    };
    ServerAlarm {
        state,
        next: field_u32(result, "alarm_next2")
            .filter(|t| *t > 0)
            .map(u64::from),
        snooze: seconds(result.get(SNOOZE_FIELD)).filter(|d| SNOOZE_RANGE.contains(d)),
        playing: result.get("mode").and_then(Value::as_str) == Some("play"),
        volume: volume(result),
    }
}

fn playlist_timestamp(result: &Value) -> Option<f64> {
    result
        .get("playlist_timestamp")
        .and_then(as_f64)
        .filter(|t| t.is_finite())
}

/// One queue page from `status <start> <count>`.
pub fn queue_from_status(result: &Value) -> Result<QueuePage, ModelError> {
    if !result.is_object() {
        return Err(ModelError::NotAnObject);
    }
    let items = playlist(result);
    Ok(QueuePage {
        offset: items
            .first()
            .and_then(|t| field_u32(t, "playlist index"))
            .unwrap_or(0),
        total: field_u32(result, "playlist_tracks").unwrap_or(0),
        current: field_u32(result, "playlist_cur_index"),
        timestamp: playlist_timestamp(result),
        items: items.iter().map(track_from).collect(),
    })
}

/// Entries asked for in the one page of `alarms`.
pub(crate) const ALARM_PAGE: usize = 100;

/// Alarms from `alarms 0 <ALARM_PAGE> filter:all`, then the ids of the entries that could not
/// be read. A list that may lack an alarm is an error: the alarm would be taken as deleted.
/// Beyond the page, alarms are not seen.
pub fn alarms_from_result(result: &Value) -> Result<(Vec<LmsAlarm>, Vec<String>), ModelError> {
    if !result.is_object() {
        return Err(ModelError::NotAnObject);
    }
    let items = result
        .get("alarms_loop")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let count = field_u32(result, "count").ok_or(ModelError::Malformed("count"))?;
    if items.len() < ALARM_PAGE.min(count as usize) {
        return Err(ModelError::Malformed("alarms_loop"));
    }
    let (mut alarms, mut unread) = (Vec::new(), Vec::new());
    for item in items {
        let id = field_str(item, "id").ok_or(ModelError::Malformed("id"))?;
        match alarm_from(item) {
            Some(alarm) => alarms.push(alarm),
            None => {
                tracing::warn!("LMS alarm entry ignored");
                unread.push(id);
            }
        }
    }
    Ok((alarms, unread))
}

/// A page of `alarm playlists <start> <count>`: the URL and name of each sound that has a URL,
/// the number of entries read and the total.
pub fn alarm_sounds_from_result(result: &Value) -> Result<AlarmSounds, ModelError> {
    if !result.is_object() {
        return Err(ModelError::NotAnObject);
    }
    let items = result
        .get("item_loop")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    Ok(AlarmSounds {
        sounds: items
            .iter()
            .filter_map(|i| Some((field_str(i, "url")?, field_str(i, "title")?)))
            .collect(),
        read: items.len(),
        total: field_u32(result, "count").unwrap_or(0),
    })
}

#[derive(Debug, PartialEq, Eq)]
pub struct AlarmSounds {
    pub sounds: Vec<(String, String)>,
    pub read: usize,
    pub total: u32,
}

fn alarm_from(a: &Value) -> Option<LmsAlarm> {
    let id = field_str(a, "id")?;
    let time = Duration::from_secs(u64::from(field_u32(a, "time")?));
    let days = field_str(a, "dow")
        .unwrap_or_default()
        .split(',')
        .filter(|d| !d.is_empty())
        .map(|d| d.trim().parse::<u8>().ok().filter(|d| *d <= 6))
        .collect::<Option<Vec<_>>>()?;
    let url = field_str(a, "url").filter(|u| u != "CURRENT_PLAYLIST");
    Some(LmsAlarm {
        id,
        station: None,
        spec: AlarmSpec {
            time,
            days,
            enabled: a.get("enabled").and_then(as_bool).unwrap_or(false),
            repeat: a.get("repeat").and_then(as_bool).unwrap_or(true),
            volume: field_u32(a, "volume").map(|v| v.min(100) as u8),
            url,
            picked: None,
            shuffle: field_u32(a, "shufflemode").and_then(|m| u8::try_from(m).ok()),
        },
    })
}

/// Server version from `serverstatus` or `version ?`.
pub fn server_version(result: &Value) -> Option<String> {
    field_str(result, "version").or_else(|| field_str(result, "_version"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture(text: &str) -> Value {
        serde_json::from_str::<Value>(text).unwrap()["result"].clone()
    }

    #[test]
    fn decodes_a_status_response() {
        let r = fixture(include_str!("../fixtures/status_queue.json"));
        let np = now_playing_from_status(&r).unwrap();
        assert_eq!(np.player_name, "bench-player");
        assert!(np.player_connected);
        assert_eq!(np.tracks, 3);
        assert_eq!(np.index, Some(0));
        assert_eq!(np.playlist_timestamp, Some(1797405554.3024));
        let t = np.track.unwrap();
        assert_eq!(t.id, Some(1));
        assert_eq!(t.album, "Bench Album");
        assert_eq!(t.duration, Some(Duration::from_secs(20)));
        assert_eq!(t.url.as_deref(), Some("file:///music/track1.flac"));
        assert_eq!(t.cover, None);
        let q = queue_from_status(&r).unwrap();
        assert_eq!(
            (q.offset, q.total, q.current, q.items.len()),
            (0, 3, Some(0), 3)
        );
        assert_eq!(q.timestamp, Some(1797405554.3024));
    }

    #[test]
    fn the_power_is_unknown_until_the_status_tells_it() {
        let power = |status: Value| now_playing_from_status(&status).unwrap().power;
        assert_eq!(power(json!({ "mode": "stop", "power": 0 })), Some(false));
        assert_eq!(power(json!({ "mode": "stop", "power": "1" })), Some(true));
        assert_eq!(power(json!({ "mode": "stop" })), None);
    }

    #[test]
    fn a_track_that_loads_and_an_alarm_that_rings_are_told() {
        let told = |status: Value| {
            let np = now_playing_from_status(&status).unwrap();
            (np.waiting, np.rings)
        };
        assert_eq!(told(json!({ "mode": "play" })), (false, false));
        let loads = json!({ "mode": "play", "waitingToPlay": 1, "alarm_state": "none" });
        assert_eq!(told(loads), (true, false));
        let rings = json!({ "mode": "play", "waitingToPlay": 0, "alarm_state": "active" });
        assert_eq!(told(rings), (false, true));
        for quiet in ["none", "set", "snooze"] {
            let status = json!({ "mode": "stop", "alarm_state": quiet });
            assert_eq!(told(status), (false, false), "{quiet}");
        }
    }

    #[test]
    fn a_playback_mode_the_status_does_not_tell_is_unknown() {
        let modes = |repeat: Value, shuffle: Value| {
            let np = now_playing_from_status(&json!({
                "mode": "stop", "playlist repeat": repeat, "playlist shuffle": shuffle,
            }))
            .unwrap();
            (np.repeat, np.shuffle)
        };
        assert_eq!(
            modes(json!(1), json!("2")),
            (Some(Repeat::One), Some(Shuffle::Albums))
        );
        for unknown in [json!(3), json!(-1), json!("x"), Value::Null] {
            assert_eq!(modes(unknown.clone(), unknown), (None, None));
        }
        let np = now_playing_from_status(&json!({ "mode": "stop" })).unwrap();
        assert_eq!((np.repeat, np.shuffle), (None, None));
    }

    #[test]
    fn each_playback_mode_is_read_from_the_status_lms_gives_for_it() {
        let modes = |text: &str| {
            let np = now_playing_from_status(&fixture(text)).unwrap();
            (np.repeat, np.shuffle)
        };
        let repeats = [
            (
                Repeat::Off,
                include_str!("../fixtures/status_repeat_off.json"),
            ),
            (
                Repeat::One,
                include_str!("../fixtures/status_repeat_one.json"),
            ),
            (
                Repeat::All,
                include_str!("../fixtures/status_repeat_all.json"),
            ),
        ];
        for (repeat, text) in repeats {
            assert_eq!(modes(text), (Some(repeat), Some(Shuffle::Off)));
        }
        let shuffles = [
            (
                Shuffle::Off,
                include_str!("../fixtures/status_shuffle_off.json"),
            ),
            (
                Shuffle::Tracks,
                include_str!("../fixtures/status_shuffle_tracks.json"),
            ),
            (
                Shuffle::Albums,
                include_str!("../fixtures/status_shuffle_albums.json"),
            ),
        ];
        for (shuffle, text) in shuffles {
            assert_eq!(modes(text), (Some(Repeat::Off), Some(shuffle)));
        }
    }

    #[test]
    fn a_radio_is_live_a_remote_track_and_a_file_are_not() {
        let live = |text: &str| {
            let np = now_playing_from_status(&fixture(text)).unwrap();
            np.track.unwrap().is_live()
        };
        assert!(live(include_str!("../fixtures/status_radio.json")));
        assert!(!live(include_str!("../fixtures/status_remote_track.json")));
        assert!(!live(include_str!("../fixtures/status_file.json")));
    }

    #[test]
    fn the_next_cover_is_the_one_of_the_index_after_the_current_track() {
        let track = |index: u32, id: &str| json!({"playlist index": index, "title": id, "coverart": "1", "coverid": id});
        let next = |index: Value, tracks: &[Value]| {
            now_playing_from_status(&json!({
                "mode": "play",
                "playlist_cur_index": index,
                "playlist_loop": tracks,
            }))
            .unwrap()
            .next_cover
        };
        let c5 = Some(CoverRef::Artwork("c5".into()));
        let both = [track(4, "c4"), track(5, "c5")];
        assert_eq!(next(json!("4"), &both), c5);
        assert_eq!(next(json!(4), &[track(5, "c5"), track(4, "c4")]), c5);
        // The last track, and a list that does not follow the current one.
        assert_eq!(next(json!(5), &both), None);
        assert_eq!(next(json!(4), &both[..1]), None);
        assert_eq!(next(json!(4), &[track(4, "c4"), track(6, "c6")]), None);
        // A radio alone, no index known, the highest index.
        assert_eq!(next(json!(0), &[track(0, "c0")]), None);
        assert_eq!(next(json!(null), &both), None);
        assert_eq!(next(json!(u32::MAX), &both), None);
        let bare = json!({"playlist index": 5, "title": "Bare"});
        assert_eq!(next(json!(4), &[track(4, "c4"), bare]), None);
    }

    #[test]
    fn decodes_a_status_subscription_event() {
        let events: Value =
            serde_json::from_str(include_str!("../fixtures/cometd_longpoll_volume.json")).unwrap();
        let np = now_playing_from_status(&events[1]["data"]).unwrap();
        assert_eq!(np.volume, Some(37));
        assert_eq!(np.mode, PlayMode::Stop);
        assert_eq!(np.playlist_timestamp, Some(1797405554.3024));
    }

    #[test]
    fn an_alarm_state_not_known_is_no_state() {
        assert_eq!(
            server_alarm_from_status(&json!({"mode": "play"})),
            ServerAlarm {
                playing: true,
                ..ServerAlarm::default()
            }
        );
        assert_eq!(
            server_alarm_from_status(&json!({"mode": "pause"})),
            ServerAlarm::default()
        );
        for state in [
            json!("ringing"),
            json!(""),
            json!("Active"),
            json!(1),
            json!(null),
        ] {
            let alarm = server_alarm_from_status(&json!({"alarm_state": state}));
            assert_eq!(alarm.state, None, "{state}");
        }
        for (state, want) in [
            ("active", ServerAlarmState::Ringing),
            ("snooze", ServerAlarmState::Snoozed),
            ("set", ServerAlarmState::Idle),
            ("none", ServerAlarmState::Idle),
        ] {
            let alarm = server_alarm_from_status(&json!({"alarm_state": state}));
            assert_eq!(alarm.state, Some(want), "{state}");
        }
    }

    #[test]
    fn the_next_alarm_and_the_snooze_are_bounded() {
        let next = |v: Value| server_alarm_from_status(&json!({"alarm_next2": v})).next;
        assert_eq!(next(json!(0)), None);
        assert_eq!(next(json!("1797965280")), Some(1_797_965_280));
        assert_eq!(next(json!(-1)), None);
        assert_eq!(next(json!("soon")), None);
        let snooze = |v: Value| {
            let alarm = server_alarm_from_status(&json!({"alarm_snooze_seconds": v}));
            alarm.snooze.map(|d| d.as_secs())
        };
        for (value, want) in [
            (json!(9), None),
            (json!(10), Some(10)),
            (json!("540"), Some(540)),
            (json!(86_400), Some(86_400)),
            (json!(86_401), None),
            (json!(0), None),
            (json!(-540), None),
            (json!("NaN"), None),
            (json!("inf"), None),
            (json!(1e300), None),
            (json!("nine"), None),
            (json!(null), None),
        ] {
            assert_eq!(snooze(value.clone()), want, "{value}");
        }
    }

    #[test]
    fn a_status_without_a_volume_field_has_no_volume() {
        let np = now_playing_from_status(&json!({"mode": "play"}));
        assert_eq!(np.unwrap().volume, None);
    }

    #[test]
    fn status_fields_accept_strings_numbers_and_absence() {
        let np = now_playing_from_status(&json!({
            "mode": "pause", "mixer volume": "-30", "time": "12.5", "playlist_cur_index": "1",
            "playlist_loop": [
                {"playlist index": 1, "title": "Café", "coverart": "1", "coverid": "ab12cd34"},
            ]
        }))
        .unwrap();
        assert_eq!(np.mode, PlayMode::Pause);
        assert_eq!(np.volume, Some(0), "muted");
        assert!(np.muted);
        assert_eq!(np.playlist_timestamp, None);
        assert_eq!(np.elapsed, Duration::from_millis(12500));
        let t = np.track.unwrap();
        assert_eq!(t.title, "Café");
        assert_eq!(t.cover, Some(CoverRef::Artwork("ab12cd34".into())));
        let play = now_playing_from_status(&json!({
            "mode": "play", "time": -1, "playlist_timestamp": "1797405560.5"
        }))
        .unwrap();
        assert_eq!(play.playlist_timestamp, Some(1797405560.5));
        assert_eq!(
            (play.mode, play.elapsed, play.track),
            (PlayMode::Play, Duration::ZERO, None)
        );
        assert_eq!(
            now_playing_from_status(&json!("x")),
            Err(ModelError::NotAnObject)
        );
        assert_eq!(queue_from_status(&json!(1)), Err(ModelError::NotAnObject));
    }

    #[test]
    fn track_cover_comes_from_artwork_url_or_track_id() {
        let remote = track_from(&json!({"artwork_url": "http://radio.example/logo.png"}));
        assert_eq!(
            remote.cover,
            Some(CoverRef::Remote("http://radio.example/logo.png".into()))
        );
        let by_id = track_from(&json!({"coverart": 1, "id": 7}));
        assert_eq!(by_id.cover, Some(CoverRef::Artwork("7".into())));
    }

    #[test]
    fn track_id_is_kept_when_it_is_a_number() {
        assert_eq!(track_from(&json!({"id": "7"})).id, Some(7));
        assert_eq!(track_from(&json!({"id": -94737234})).id, Some(-94737234));
        for other in [json!({}), json!({"id": null}), json!({"id": "x7"})] {
            assert_eq!(track_from(&other).id, None, "{other}");
        }
    }

    #[test]
    fn decodes_the_alarm_sounds_with_a_url() {
        let r = fixture(include_str!("../fixtures/alarm_playlists.json"));
        let page = alarm_sounds_from_result(&r).unwrap();
        assert_eq!((page.read, page.total), (94, 94));
        assert_eq!(page.sounds.len(), 93, "the current playlist has no URL");
        assert_eq!(
            page.sounds[0],
            (
                "loop://alarm/alarm-accelerating.mp3".into(),
                "Accelerating beep".into()
            )
        );
        assert!(
            page.sounds
                .contains(&("randomplay://album".into(), "Album Mix".into()))
        );
        let odd = alarm_sounds_from_result(&json!({"item_loop": [{"url": "a"}, {"title": "b"}]}));
        assert_eq!(
            odd.unwrap(),
            AlarmSounds {
                sounds: Vec::new(),
                read: 2,
                total: 0
            }
        );
        assert_eq!(
            alarm_sounds_from_result(&json!([])),
            Err(ModelError::NotAnObject)
        );
    }

    #[test]
    fn decodes_alarms() {
        let r = fixture(include_str!("../fixtures/alarms_one.json"));
        let (alarms, unread) = alarms_from_result(&r).unwrap();
        assert_eq!((alarms.len(), unread.len()), (1, 0));
        let a = &alarms[0];
        assert_eq!(a.id, "e1f43ade");
        assert_eq!(a.spec.time, Duration::from_secs(7 * 3600));
        assert_eq!(a.spec.days, [1, 2, 3, 4, 5]);
        assert!(a.spec.enabled && a.spec.repeat);
        assert_eq!((a.spec.volume, a.spec.url.as_deref()), (Some(50), None));
        assert_eq!(a.spec.shuffle, Some(0));
        let (mixed, unread) = alarms_from_result(&json!({"count": 3, "alarms_loop": [
            {"id": "a", "time": 60, "dow": "0,9"},
            {"id": "b"},
            {"id": "c", "time": "60", "dow": "", "volume": "80", "shufflemode": 1, "url": "file:///x.m3u"},
        ]}))
        .unwrap();
        assert_eq!(mixed.len(), 1);
        assert_eq!(unread, ["a", "b"]);
        assert_eq!(mixed[0].spec.volume, Some(80));
        assert_eq!(mixed[0].spec.shuffle, Some(1));
        assert_eq!(mixed[0].spec.url.as_deref(), Some("file:///x.m3u"));
        assert!(mixed[0].spec.days.is_empty());
        assert_eq!(
            alarms_from_result(&json!(null)),
            Err(ModelError::NotAnObject)
        );
    }

    #[test]
    fn an_alarm_list_that_may_lack_an_alarm_is_refused() {
        let alarm = json!({"id": "a", "time": 60, "dow": "0"});
        for (result, field) in [
            (json!({"count": 1}), "alarms_loop"),
            (json!({"alarms_loop": [alarm]}), "count"),
            (json!({"count": 2, "alarms_loop": [alarm]}), "alarms_loop"),
            (json!({"count": 1, "alarms_loop": [{"time": 60}]}), "id"),
        ] {
            assert_eq!(
                alarms_from_result(&result),
                Err(ModelError::Malformed(field)),
                "{result}"
            );
        }
        assert_eq!(
            alarms_from_result(&json!({"count": 0})),
            Ok((Vec::new(), Vec::new()))
        );
        // Only the page asked for is expected.
        let page = json!({"count": ALARM_PAGE + 1, "alarms_loop": vec![alarm; ALARM_PAGE]});
        assert_eq!(alarms_from_result(&page).unwrap().0.len(), ALARM_PAGE);
    }

    #[test]
    fn reads_the_server_version() {
        assert_eq!(
            server_version(&json!({"version": "9.1.2"})).as_deref(),
            Some("9.1.2")
        );
        assert_eq!(
            server_version(&json!({"_version": "9.1.2"})).as_deref(),
            Some("9.1.2")
        );
        assert_eq!(server_version(&json!({})), None);
    }
}
