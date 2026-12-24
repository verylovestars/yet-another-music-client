use std::collections::HashMap;

use ya_music::Track;

/// One genre chip: the id the filter compares against, the title it draws, and
/// how many hydrated rows carry it.
///
/// The count is not drawn. It is what the order is decided by, and it is carried
/// on the chip rather than recomputed by the sorter so a test can state the
/// whole answer rather than only its order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenreChip {
    pub id: String,
    pub title: String,
    pub count: usize,
}

/// How many genre chips are drawn beside `"Всё"`.
///
/// **A count, not a measurement.** GPUI lays out after `render` returns, so a
/// chip's width is not knowable while the row is being built; "what fits" would
/// need a second frame and a stateful measurement round-trip for a difference of
/// one chip. The design draws four, so four it is.
pub const GENRE_CHIP_CAP: usize = 4;

/// The chips for a set of hydrated rows, most numerous genre first.
///
/// Derived from **all** hydrated rows rather than from the rows a text filter
/// currently leaves visible: the chips are a stable index of the library, and a
/// row that reorders itself under the pointer as the user types is the row
/// nobody can aim at.
///
/// * A genre id `titles` does not name is skipped entirely — neither as the raw
///   id nor as placeholder text — and the next titled genre takes its place under
///   the cap.
/// * Ties are broken by first appearance among `rows`, which is liked order, so
///   the row is stable between two libraries that differ only by a later track.
/// * `selected`, when it has rows but fell outside the cap, replaces the last
///   entry. An active filter that is not on screen is a filter that cannot be
///   cleared.
///
/// `"Всё"` is **not** here. It is the view's label for `None`, not a genre, and
/// putting it in the model would make every caller strip it back out to ask
/// whether there is anything to filter by.
#[must_use]
pub fn genre_chips(
    rows: &[Track],
    titles: &HashMap<String, String>,
    selected: Option<&str>,
    cap: usize,
) -> Vec<GenreChip> {
    // `first_seen` is the tiebreak, so it is recorded in the same pass as the
    // count rather than recovered afterwards by searching the rows again.
    let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();

    for (index, row) in rows.iter().enumerate() {
        let Some(genre) = row.genre_id.as_deref() else {
            continue;
        };

        if !titles.contains_key(genre) {
            continue;
        }

        let entry = counts.entry(genre).or_insert((0, index));
        entry.0 += 1;
    }

    let mut chips: Vec<GenreChip> = counts
        .iter()
        .map(|(id, (count, _))| GenreChip {
            id: (*id).to_string(),
            title: titles[*id].clone(),
            count: *count,
        })
        .collect();

    chips.sort_by_key(|chip| {
        let (_, first_seen) = counts[chip.id.as_str()];
        (std::cmp::Reverse(chip.count), first_seen)
    });

    // Pinned before the truncation rather than after, so the chip it displaces
    // is the one that would otherwise have been last — not one beyond the cap
    // that was never going to be drawn.
    if let Some(selected) = selected
        && let Some(position) = chips.iter().position(|chip| chip.id == selected)
        && position >= cap
        && cap > 0
    {
        let pinned = chips.remove(position);
        chips.truncate(cap - 1);
        chips.push(pinned);
    }

    chips.truncate(cap);
    chips
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(id, title)| ((*id).to_string(), (*title).to_string()))
            .collect()
    }

    /// `n` rows carrying `genre`, in the order the arguments name them.
    fn rows(counts: &[(&str, usize)]) -> Vec<Track> {
        let mut rows = Vec::new();

        for (genre, count) in counts {
            for index in 0..*count {
                rows.push(Track {
                    id: format!("{genre}-{index}"),
                    title: format!("{genre} {index}"),
                    artists: String::new(),
                    cover_uri: None,
                    duration: None,
                    album_id: None,
                    genre_id: (!genre.is_empty()).then(|| (*genre).to_string()),
                    artist_refs: Vec::new(),
                    album_title: None,
                });
            }
        }

        rows
    }

    fn catalogue() -> HashMap<String, String> {
        titles(&[
            ("electronics", "Электроника"),
            ("rusrap", "Русский рэп"),
            ("pop", "Поп"),
            ("rock", "Рок"),
            ("jazz", "Джаз"),
        ])
    }

    /// The design's row, from the design's numbers: four genres by count, and
    /// the fifth is not drawn.
    #[test]
    fn the_designed_row_is_the_four_most_numerous_genres() {
        let rows = rows(&[
            ("electronics", 41),
            ("rusrap", 37),
            ("pop", 12),
            ("rock", 9),
            ("jazz", 2),
        ]);

        let chips = genre_chips(&rows, &catalogue(), None, GENRE_CHIP_CAP);

        assert_eq!(
            chips
                .iter()
                .map(|chip| chip.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Электроника", "Русский рэп", "Поп", "Рок"]
        );
        assert_eq!(chips[0].count, 41);
        assert!(
            chips.iter().all(|chip| chip.id != "jazz"),
            "the cap did not hold"
        );
    }

    /// Two genres with the same number of rows have to come out in a stable
    /// order, or the row reshuffles itself every time the map is rebuilt.
    #[test]
    fn a_tie_keeps_the_order_the_rows_are_in() {
        let rows = rows(&[("pop", 3), ("rock", 3), ("jazz", 3)]);
        let chips = genre_chips(&rows, &catalogue(), None, GENRE_CHIP_CAP);

        assert_eq!(
            chips
                .iter()
                .map(|chip| chip.id.as_str())
                .collect::<Vec<_>>(),
            vec!["pop", "rock", "jazz"]
        );

        // Reversed rows, reversed chips: the order is the rows', not the map's.
        let reversed = rows_reversed(&["jazz", "rock", "pop"]);
        let chips = genre_chips(&reversed, &catalogue(), None, GENRE_CHIP_CAP);

        assert_eq!(
            chips
                .iter()
                .map(|chip| chip.id.as_str())
                .collect::<Vec<_>>(),
            vec!["jazz", "rock", "pop"]
        );
    }

    fn rows_reversed(order: &[&str]) -> Vec<Track> {
        rows(&order.iter().map(|genre| (*genre, 3)).collect::<Vec<_>>())
    }

    /// An id the catalogue cannot name must be skipped rather than drawn raw:
    /// a chip reading `rusrap` has leaked an implementation detail, and the
    /// next titled genre is a better chip than a blank one.
    #[test]
    fn an_untitled_id_is_skipped_and_the_next_titled_one_fills_the_cap() {
        let rows = rows(&[
            ("electronics", 40),
            ("unknown", 30),
            ("rusrap", 20),
            ("pop", 10),
            ("rock", 5),
        ]);

        let chips = genre_chips(&rows, &catalogue(), None, GENRE_CHIP_CAP);

        assert_eq!(
            chips
                .iter()
                .map(|chip| chip.id.as_str())
                .collect::<Vec<_>>(),
            vec!["electronics", "rusrap", "pop", "rock"]
        );
    }

    /// The active filter must always be on screen, or it cannot be cleared.
    #[test]
    fn a_selected_genre_below_the_cap_is_pinned_into_the_last_slot() {
        let rows = rows(&[
            ("electronics", 40),
            ("rusrap", 30),
            ("pop", 20),
            ("rock", 10),
            ("jazz", 1),
        ]);

        let chips = genre_chips(&rows, &catalogue(), Some("jazz"), GENRE_CHIP_CAP);

        assert_eq!(
            chips
                .iter()
                .map(|chip| chip.id.as_str())
                .collect::<Vec<_>>(),
            vec!["electronics", "rusrap", "pop", "jazz"],
            "the pinned chip displaced something other than the fourth"
        );
        assert_eq!(chips.len(), GENRE_CHIP_CAP);
    }

    /// A genre already inside the cap needs no pinning, and pinning it anyway
    /// would move it to the end and reorder the row on a click.
    #[test]
    fn a_selected_genre_inside_the_cap_does_not_move() {
        let rows = rows(&[("electronics", 40), ("rusrap", 30), ("pop", 20)]);

        let chips = genre_chips(&rows, &catalogue(), Some("rusrap"), GENRE_CHIP_CAP);

        assert_eq!(
            chips
                .iter()
                .map(|chip| chip.id.as_str())
                .collect::<Vec<_>>(),
            vec!["electronics", "rusrap", "pop"]
        );
    }

    /// A selection with no rows left is not pinned. It is about to be reset by
    /// the ViewModel, and drawing it in the meantime would be a chip for a genre
    /// the library does not have.
    #[test]
    fn a_selected_genre_with_no_rows_is_not_pinned() {
        let rows = rows(&[("electronics", 4), ("rusrap", 3)]);

        let chips = genre_chips(&rows, &catalogue(), Some("jazz"), GENRE_CHIP_CAP);

        assert_eq!(
            chips
                .iter()
                .map(|chip| chip.id.as_str())
                .collect::<Vec<_>>(),
            vec!["electronics", "rusrap"]
        );
    }

    /// No rows, or rows with nothing the catalogue names, is an empty set — and
    /// an empty set is what makes the view draw no row at all rather than a
    /// `"Всё"` that filters nothing.
    #[test]
    fn nothing_to_filter_by_yields_no_chips() {
        assert!(genre_chips(&[], &catalogue(), None, GENRE_CHIP_CAP).is_empty());
        assert!(genre_chips(&rows(&[("", 5)]), &catalogue(), None, GENRE_CHIP_CAP).is_empty());
        assert!(
            genre_chips(&rows(&[("pop", 5)]), &HashMap::new(), None, GENRE_CHIP_CAP).is_empty(),
            "an empty catalogue titled a chip anyway"
        );
    }
}
