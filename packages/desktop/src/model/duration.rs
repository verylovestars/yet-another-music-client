//! How a screen states a total playing time, and when it may state one at all.
//!
//! Two heroes draw the same `5 ч 32 мин` — a playlist's, from the total the
//! service sent, and the liked library's, summed from rows the app hydrated
//! itself. The formatting lived in `views/playlist.rs`; a second view spelling
//! it out again is two places for one convention to drift.

use std::time::Duration;

use ya_music::Track;

/// `5 ч 32 мин`, or `32 мин` under an hour.
///
/// Not `m:ss`: a library's total is hours long, and `332:14` is not a number
/// anybody reads.
#[must_use]
pub fn duration_line(total: Duration) -> String {
    let minutes = total.as_secs() / 60;

    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} мин"),
        (hours, 0) => format!("{hours} ч"),
        (hours, minutes) => format!("{hours} ч {minutes} мин"),
    }
}

/// The total playing time of a liked library, or `None` while any of it is
/// unknown.
///
/// **All or nothing, deliberately.** The liked list is `ids` long from the frame
/// the ids land, and `rows` fills in over as many batches as it takes. Summing
/// what has arrived would show `1 ч 12 мин` on the first frame and climb for the
/// next twelve — a number that is wrong every time it is read except the last.
/// So a total is stated only when every id has a hydrated row and every one of
/// those rows carries a duration; otherwise the part is dropped from the
/// metadata line and nothing stands in its place.
///
/// An empty library has no total either: `0 мин` beside `0 треков` states a
/// duration for a library that has none.
#[must_use]
pub fn liked_total(ids: &[String], rows: &[Track]) -> Option<Duration> {
    if ids.is_empty() || rows.len() != ids.len() {
        return None;
    }

    rows.iter()
        .map(|row| row.duration)
        .try_fold(Duration::ZERO, |total, duration| Some(total + duration?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Constructed with no `App`, `Window` or `Context` — the point of the layer.
    fn row(id: &str, duration: Option<Duration>) -> Track {
        Track {
            id: id.to_string(),
            title: format!("Track {id}"),
            artists: "Artist".to_string(),
            cover_uri: None,
            duration,
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        }
    }

    fn ids(count: usize) -> Vec<String> {
        (0..count).map(|index| index.to_string()).collect()
    }

    #[test]
    fn a_total_reads_in_hours_and_minutes() {
        assert_eq!(duration_line(Duration::from_secs(31_244)), "8 ч 40 мин");
        assert_eq!(duration_line(Duration::from_secs(1_920)), "32 мин");
        assert_eq!(duration_line(Duration::from_secs(7_200)), "2 ч");
        assert_eq!(duration_line(Duration::ZERO), "0 мин");
    }

    #[test]
    fn a_fully_hydrated_library_totals_its_rows() {
        let rows = vec![
            row("0", Some(Duration::from_secs(200))),
            row("1", Some(Duration::from_secs(100))),
        ];

        assert_eq!(
            liked_total(&ids(2), &rows),
            Some(Duration::from_secs(300)),
            "every id had a row with a duration"
        );
    }

    /// The load-bearing case: twelve batches still to come must not produce a
    /// total that climbs.
    #[test]
    fn an_unhydrated_id_has_no_total() {
        let rows = vec![row("0", Some(Duration::from_secs(200)))];

        assert_eq!(liked_total(&ids(2), &rows), None);
    }

    #[test]
    fn a_row_without_a_duration_has_no_total() {
        let rows = vec![row("0", Some(Duration::from_secs(200))), row("1", None)];

        assert_eq!(liked_total(&ids(2), &rows), None);
    }

    #[test]
    fn an_empty_library_has_no_total() {
        assert_eq!(liked_total(&[], &[]), None);
    }
}
