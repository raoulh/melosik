use std::time::Duration;

use melosik_core::{Durations, OpenedKind};
use serde_json::Value;

use crate::ModelError;
use crate::json::{as_f64, as_text, field_str, field_u32};

/// The same rows, in the same number, as the list on screen.
pub fn durations_args(
    kind: OpenedKind,
    of: &[(String, String)],
    start: u32,
    count: u32,
) -> Vec<String> {
    let query: &[&str] = match kind {
        OpenedKind::Album => &["titles"],
        OpenedKind::Playlist => &["playlists", "tracks"],
        OpenedKind::Folder => &["mediafolder"],
    };
    let mut args: Vec<String> = query.iter().map(|&word| word.to_owned()).collect();
    args.extend([start.to_string(), count.to_string()]);
    args.extend(of.iter().map(|(key, value)| format!("{key}:{value}")));
    args.push("tags:d".to_owned());
    args
}

/// `titles` and `playlists tracks` answer seconds, `mediafolder` minutes and seconds.
fn duration(value: &Value) -> Option<Duration> {
    let seconds = as_f64(value).or_else(|| {
        let text = as_text(value)?;
        text.split(':').try_fold(0.0, |total, part| {
            let part: u32 = part.trim().parse().ok()?;
            Some(total * 60.0 + f64::from(part))
        })
    })?;
    // LMS says 0 of a stream it does not know the length of.
    Duration::try_from_secs_f64(seconds)
        .ok()
        .filter(|d| !d.is_zero())
}

pub fn durations_from_result(kind: OpenedKind, result: &Value) -> Result<Durations, ModelError> {
    if !result.is_object() {
        return Err(ModelError::NotAnObject);
    }
    let field = match kind {
        OpenedKind::Album => "titles_loop",
        OpenedKind::Playlist => "playlisttracks_loop",
        OpenedKind::Folder => "folder_loop",
    };
    let rows = match result.get(field) {
        None => &[][..],
        Some(rows) => rows.as_array().ok_or(ModelError::BadField("loop"))?,
    };
    let sum = rows.iter().try_fold(Duration::ZERO, |sum, row| {
        // Only `mediafolder` gives a type, and lists the subfolders with the tracks.
        if field_str(row, "type").is_some_and(|kind| kind != "track") {
            return None;
        }
        sum.checked_add(duration(row.get("duration")?)?)
    });
    Ok(Durations {
        total: field_u32(result, "count").ok_or(ModelError::Malformed("count"))?,
        read: u32::try_from(rows.len()).unwrap_or(u32::MAX),
        sum,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ALBUM: &str = include_str!("../fixtures/durations_album.json");
    const PLAYLIST: &str = include_str!("../fixtures/durations_playlist.json");
    const FOLDER: &str = include_str!("../fixtures/durations_folder.json");
    const MIXED: &str = include_str!("../fixtures/durations_folder_mixed.json");

    fn read(kind: OpenedKind, result: &Value) -> Durations {
        durations_from_result(kind, result).unwrap()
    }

    #[test]
    fn every_kind_of_list_is_asked_and_read_as_recorded() {
        let two_minutes = Some(Duration::from_secs(120));
        for (kind, recorded, of, total, sum) in [
            (OpenedKind::Album, ALBUM, ("album_id", "1"), 4, two_minutes),
            (
                OpenedKind::Playlist,
                PLAYLIST,
                ("playlist_id", "256"),
                4,
                two_minutes,
            ),
            (
                OpenedKind::Folder,
                FOLDER,
                ("folder_id", "258"),
                4,
                two_minutes,
            ),
            (OpenedKind::Folder, MIXED, ("folder_id", "263"), 2, None),
        ] {
            let recorded: Value = serde_json::from_str(recorded).unwrap();
            let of = [(of.0.to_owned(), of.1.to_owned())];
            assert_eq!(
                json!(durations_args(kind, &of, 0, 100)),
                recorded["params"][1]
            );
            assert_eq!(
                read(kind, &recorded["result"]),
                Durations {
                    total,
                    read: total,
                    sum
                },
                "{of:?}"
            );
        }
    }

    #[test]
    fn a_track_of_no_known_length_leaves_the_page_without_a_sum() {
        for row in [
            json!({}),
            json!({"duration": null}),
            json!({"duration": ""}),
            json!({"duration": 0}),
            json!({"duration": -4}),
            json!({"duration": "1e400"}),
            json!({"duration": "3:x"}),
        ] {
            let page = json!({"count": 9, "titles_loop": [{"duration": 60}, row]});
            let read = read(OpenedKind::Album, &page);
            assert_eq!(read.sum, None, "{page}");
            assert_eq!((read.total, read.read), (9, 2));
        }
    }

    #[test]
    fn seconds_come_as_numbers_or_text_and_a_folder_counts_in_minutes() {
        let page = json!({"count": "3", "titles_loop": [{"duration": "61.5"}, {"duration": 0.5}]});
        let sum = read(OpenedKind::Album, &page).sum;
        assert_eq!(sum, Some(Duration::from_secs(62)));
        let long = json!({"count": 2, "folder_loop": [
            {"type": "track", "duration": "75:10"},
            {"type": "track", "duration": "1:00:05"},
        ]});
        let sum = read(OpenedKind::Folder, &long).sum;
        assert_eq!(sum, Some(Duration::from_secs(75 * 60 + 10 + 3605)));
    }

    #[test]
    fn an_empty_answer_has_no_row_and_a_broken_one_is_refused() {
        let nothing = read(OpenedKind::Playlist, &json!({"count": 0}));
        assert_eq!((nothing.total, nothing.read), (0, 0));
        for broken in [
            json!([]),
            json!({}),
            json!({"count": 1, "titles_loop": {}}),
            json!({"titles_loop": []}),
        ] {
            assert!(
                durations_from_result(OpenedKind::Album, &broken).is_err(),
                "{broken}"
            );
        }
    }
}
