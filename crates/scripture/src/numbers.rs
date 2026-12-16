//! Spoken English numbers up to 999, parsed greedily from a token slice.

fn unit(w: &str) -> Option<u16> {
    Some(match w {
        "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        _ => return None,
    })
}

fn teen(w: &str) -> Option<u16> {
    Some(match w {
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "thirteen" => 13,
        "fourteen" => 14,
        "fifteen" => 15,
        "sixteen" => 16,
        "seventeen" => 17,
        "eighteen" => 18,
        "nineteen" => 19,
        _ => return None,
    })
}

fn tens(w: &str) -> Option<u16> {
    Some(match w {
        "twenty" => 20,
        "thirty" => 30,
        "forty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    })
}

fn is_zero(w: &str) -> bool {
    matches!(w, "oh" | "zero")
}

/// 1..=99 -> (value, tokens used).
fn below_100(t: &[&str]) -> Option<(u16, usize)> {
    let w = *t.first()?;
    if let Some(v) = teen(w) {
        return Some((v, 1));
    }
    if let Some(v) = tens(w) {
        return Some(match t.get(1).and_then(|w| unit(w)) {
            Some(u) => (v + u, 2),
            None => (v, 1),
        });
    }
    unit(w).map(|v| (v, 1))
}

/// Parses one number at the start of `t`: "sixteen", "twenty three", "one hundred nineteen",
/// "one hundred and five", "one oh five" (= 105, as spoken for Psalm 119:105), "oh five" (= 5).
// shortcut: no "one nineteen" = 119 reading; it parses as 1 then 19. Psalm 119 needs the full "one hundred nineteen".
pub(crate) fn parse_number(t: &[&str]) -> Option<(u16, usize)> {
    let first = *t.first()?;
    if is_zero(first) {
        return unit(t.get(1)?).map(|v| (v, 2));
    }
    let Some(u) = unit(first) else {
        return below_100(t);
    };
    if t.get(1) == Some(&"hundred") {
        let after = &t[2..];
        let skip_and = usize::from(after.first() == Some(&"and"));
        return Some(match below_100(&after[skip_and..]) {
            Some((n, used)) => (u * 100 + n, 2 + skip_and + used),
            None => (u * 100, 2),
        });
    }
    if t.get(1).is_some_and(|w| is_zero(w))
        && let Some(u2) = t.get(2).and_then(|w| unit(w))
    {
        return Some((u * 100 + u2, 3));
    }
    Some((u, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Option<(u16, usize)> {
        parse_number(&s.split(' ').collect::<Vec<_>>())
    }

    #[test]
    fn forms() {
        assert_eq!(p("three"), Some((3, 1)));
        assert_eq!(p("sixteen"), Some((16, 1)));
        assert_eq!(p("twenty three"), Some((23, 2)));
        assert_eq!(p("twenty"), Some((20, 1)));
        assert_eq!(p("one hundred nineteen"), Some((119, 3)));
        assert_eq!(p("one hundred and five"), Some((105, 4)));
        assert_eq!(p("one hundred"), Some((100, 2)));
        assert_eq!(p("one hundred and"), Some((100, 2)));
        assert_eq!(p("one oh five"), Some((105, 3)));
        assert_eq!(p("oh five"), Some((5, 2)));
        assert_eq!(p("hello"), None);
        assert_eq!(p("oh"), None);
    }

    #[test]
    fn adjacent_numbers_are_not_merged() {
        assert_eq!(p("three sixteen"), Some((3, 1)));
        assert_eq!(p("eight twenty eight"), Some((8, 1)));
        assert_eq!(p("thirteen four"), Some((13, 1)));
    }
}
