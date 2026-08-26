use crate::model::plural::plural;

/// The design's count line, e.g. `"128 треков"` (§5).
///
/// The noun agrees with the number, because Russian inflects by the last one or
/// two digits: `1 трек`, `2 трека`, `11 треков`, `21 трек`. A single spelling
/// would be wrong for most real library sizes.
#[must_use]
pub fn track_count(count: usize) -> String {
    let count = count as u64;

    format!("{count} {}", plural(count, "трек", "трека", "треков"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The design's own example, plus every form's boundary.
    #[test]
    fn the_count_agrees_with_the_number() {
        let cases = [
            (0, "0 треков"),
            (1, "1 трек"),
            (2, "2 трека"),
            (4, "4 трека"),
            (5, "5 треков"),
            (11, "11 треков"),
            (14, "14 треков"),
            (21, "21 трек"),
            (22, "22 трека"),
            (100, "100 треков"),
            (111, "111 треков"),
            (128, "128 треков"),
            (1001, "1001 трек"),
            (1012, "1012 треков"),
        ];

        for (count, expected) in cases {
            assert_eq!(track_count(count), expected, "{count}");
        }
    }

    /// Table-driven over the ranges the task names, checking the noun rather
    /// than each string: the rule is what matters, and it has to hold for a
    /// library of any size.
    #[test]
    fn the_noun_follows_the_rule_across_the_ranges() {
        for count in (0..=200).chain(1000..=1015) {
            let rendered = track_count(count);
            let last_two = count % 100;
            let last = count % 10;

            let expected = if (11..=14).contains(&last_two) {
                "треков"
            } else if last == 1 {
                "трек"
            } else if (2..=4).contains(&last) {
                "трека"
            } else {
                "треков"
            };

            assert_eq!(rendered, format!("{count} {expected}"), "{count}");
        }
    }
}
