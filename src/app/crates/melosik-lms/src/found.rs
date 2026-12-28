//! How many entries of the library match a search: docs/software/lms.md, "Search".

use melosik_core::{Found, SearchCategory};
use serde_json::Value;

use crate::json::{field_str, field_u32};
use crate::slimbrowse::ModelError;

pub(crate) fn found_args(category: SearchCategory, words: &str) -> Vec<String> {
    vec![
        query(category).into(),
        "0".into(),
        "1".into(),
        format!("search:{words}"),
    ]
}

fn query(category: SearchCategory) -> &'static str {
    match category {
        SearchCategory::Artists => "artists",
        SearchCategory::Albums => "albums",
        SearchCategory::Tracks => "titles",
        SearchCategory::Playlists => "playlists",
    }
}

/// The `count` of `browselibrary items` is not used: it also counts the row "All Songs".
pub(crate) fn found_from_result(
    category: SearchCategory,
    result: &Value,
) -> Result<Found, ModelError> {
    if !result.is_object() {
        return Err(ModelError::NotAnObject);
    }
    let name = match category {
        SearchCategory::Artists => "artist",
        SearchCategory::Albums => "album",
        SearchCategory::Tracks => "title",
        SearchCategory::Playlists => "playlist",
    };
    let first = result
        .get(format!("{}_loop", query(category)))
        .and_then(|rows| rows.get(0))
        .and_then(|row| field_str(row, name));
    let count = match field_u32(result, "count") {
        Some(count) => count,
        // LMS leaves the count out when no playlist matches; the other queries always give it.
        None if category == SearchCategory::Playlists && result.get("count").is_none() => 0,
        None => return Err(ModelError::Malformed("count")),
    };
    Ok(Found { count, first })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_category_is_counted_by_its_own_query() {
        let asked = |category| found_args(category, "l'été \"x\"")[0].clone();
        assert_eq!(asked(SearchCategory::Artists), "artists");
        assert_eq!(asked(SearchCategory::Albums), "albums");
        assert_eq!(asked(SearchCategory::Tracks), "titles");
        assert_eq!(asked(SearchCategory::Playlists), "playlists");
        assert_eq!(
            found_args(SearchCategory::Albums, "l'été \"x\""),
            ["albums", "0", "1", "search:l'été \"x\""]
        );
    }

    #[test]
    fn the_count_and_the_first_name_are_read() {
        let of = |category, result: Value| found_from_result(category, &result);
        let one = |count, first: &str| {
            Ok(Found {
                count,
                first: Some(first.into()),
            })
        };
        assert_eq!(
            of(
                SearchCategory::Artists,
                json!({"count": 1, "artists_loop": [{"id": 3, "artist": "Daft Punk"}]})
            ),
            one(1, "Daft Punk")
        );
        assert_eq!(
            of(
                SearchCategory::Albums,
                json!({"count": "4", "albums_loop": [{"album": "Alive"}]})
            ),
            one(4, "Alive")
        );
        assert_eq!(
            of(
                SearchCategory::Tracks,
                json!({"count": 31, "titles_loop": [{"title": "Aerodynamic"}]})
            ),
            one(31, "Aerodynamic")
        );
        assert_eq!(
            of(
                SearchCategory::Playlists,
                json!({"count": 1, "playlists_loop": [{"playlist": "Dafties"}]})
            ),
            one(1, "Dafties")
        );
    }

    #[test]
    fn nothing_found_has_no_loop_and_a_reply_without_a_count_is_refused() {
        let of = |result: Value| found_from_result(SearchCategory::Artists, &result);
        assert_eq!(of(json!({"count": 0})), Ok(Found::default()));
        assert_eq!(of(json!({})), Err(ModelError::Malformed("count")));
        assert_eq!(of(json!([])), Err(ModelError::NotAnObject));
    }

    #[test]
    fn no_playlist_found_comes_without_a_count() {
        let of = |result: Value| found_from_result(SearchCategory::Playlists, &result);
        assert_eq!(of(json!({})), Ok(Found::default()));
        assert_eq!(of(json!({"rescan": 1})), Ok(Found::default()));
        assert_eq!(
            of(json!({"count": "many"})),
            Err(ModelError::Malformed("count"))
        );
        assert_eq!(of(json!([])), Err(ModelError::NotAnObject));
    }
}
