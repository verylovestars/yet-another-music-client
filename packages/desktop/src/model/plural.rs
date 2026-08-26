/// The Russian noun form that agrees with `count`.
///
/// Russian inflects by the last one or two digits, so a bare `format!` with one
/// spelling reads wrong at reachable values: a 21-second preview is
/// `21 секунда`, a 22-second one `22 секунды`, and a 30-second one `30 секунд`.
///
/// `one` is the nominative singular (1, 21, 31…), `few` the form for 2–4 (2, 22,
/// 23…), and `many` the form for everything else, which includes the whole
/// 11–14 band.
#[must_use]
pub(crate) fn plural<'a>(count: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let last_two = count % 100;
    if (11..=14).contains(&last_two) {
        return many;
    }

    match count % 10 {
        1 => one,
        2..=4 => few,
        _ => many,
    }
}

/// `секунда` / `секунды` / `секунд`, agreeing with `count`.
#[must_use]
pub fn seconds(count: u64) -> &'static str {
    plural(count, "секунда", "секунды", "секунд")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases the design's own copy reaches: a 30-second preview reads
    /// `30 секунд`, and 21 and 22 are reachable preview lengths that a single
    /// spelling would get wrong.
    #[test]
    fn seconds_agrees_with_the_number() {
        assert_eq!(seconds(30), "секунд");
        assert_eq!(seconds(21), "секунда");
        assert_eq!(seconds(22), "секунды");
        assert_eq!(seconds(11), "секунд");
    }

    /// The 11–14 band takes the `many` form even though its last digit says
    /// otherwise — the usual place a naive rule breaks.
    #[test]
    fn the_teens_take_the_many_form() {
        for count in 11..=14 {
            assert_eq!(seconds(count), "секунд", "{count}");
        }
        for count in [111, 112, 113, 114] {
            assert_eq!(seconds(count), "секунд", "{count}");
        }
    }

    #[test]
    fn the_singular_and_the_few_forms_repeat_by_decade() {
        for count in [1, 31, 41, 101] {
            assert_eq!(seconds(count), "секунда", "{count}");
        }
        for count in [2, 3, 4, 22, 33, 44, 102] {
            assert_eq!(seconds(count), "секунды", "{count}");
        }
    }

    #[test]
    fn zero_and_the_rest_take_the_many_form() {
        for count in [0, 5, 9, 10, 20, 100] {
            assert_eq!(seconds(count), "секунд", "{count}");
        }
    }
}
