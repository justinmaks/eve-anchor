//! Cycle group stepping (F6, F15).

/// Which way to step through a cycle group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Back,
}

/// Pick the next member of `order` after `current`, skipping members for
/// which `available` is false (not running, or logged out when F15 is on).
///
/// - If `current` is not in the group (or `None`), start from the first
///   available member going forward, or the last going back.
/// - Wraps around. Returns `None` if no member is available.
/// - If `current` is the only available member, returns it again.
pub fn next_in_cycle<T: PartialEq + Clone>(
    order: &[T],
    current: Option<&T>,
    direction: Direction,
    available: impl Fn(&T) -> bool,
) -> Option<T> {
    let n = order.len();
    if n == 0 {
        return None;
    }
    let start = current.and_then(|c| order.iter().position(|x| x == c));
    for step in 1..=n {
        let idx = match (start, direction) {
            (Some(s), Direction::Forward) => (s + step) % n,
            (Some(s), Direction::Back) => (s + n - (step % n)) % n,
            (None, Direction::Forward) => step - 1,
            (None, Direction::Back) => n - step,
        };
        if available(&order[idx]) {
            return Some(order[idx].clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    const G: [&str; 3] = ["main", "tackle", "scout"];
    fn all(_: &&str) -> bool {
        true
    }

    #[test]
    fn forward_and_back_wrap() {
        assert_eq!(
            next_in_cycle(&G, Some(&"main"), Forward, all),
            Some("tackle")
        );
        assert_eq!(
            next_in_cycle(&G, Some(&"scout"), Forward, all),
            Some("main")
        );
        assert_eq!(next_in_cycle(&G, Some(&"main"), Back, all), Some("scout"));
        assert_eq!(next_in_cycle(&G, Some(&"tackle"), Back, all), Some("main"));
    }

    #[test]
    fn current_outside_group_starts_at_ends() {
        assert_eq!(
            next_in_cycle(&G, Some(&"other"), Forward, all),
            Some("main")
        );
        assert_eq!(next_in_cycle(&G, None, Back, all), Some("scout"));
    }

    #[test]
    fn skips_unavailable() {
        let avail = |x: &&str| *x != "tackle";
        assert_eq!(
            next_in_cycle(&G, Some(&"main"), Forward, avail),
            Some("scout")
        );
        assert_eq!(next_in_cycle(&G, Some(&"scout"), Back, avail), Some("main"));
        let none_first = |x: &&str| *x != "main";
        assert_eq!(next_in_cycle(&G, None, Forward, none_first), Some("tackle"));
    }

    #[test]
    fn single_available_returns_itself_and_empty_is_none() {
        let only = |x: &&str| *x == "main";
        assert_eq!(
            next_in_cycle(&G, Some(&"main"), Forward, only),
            Some("main")
        );
        assert_eq!(next_in_cycle(&G, Some(&"main"), Forward, |_| false), None);
        let empty: [&str; 0] = [];
        assert_eq!(next_in_cycle(&empty, None, Forward, all), None);
    }
}
