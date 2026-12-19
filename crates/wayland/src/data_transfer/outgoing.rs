use std::cell::Cell;

pub(super) fn take_press<'a, W: Copy + Eq + 'a, D>(
    source: W,
    seats: impl Iterator<Item = (D, &'a Cell<Option<(W, u32)>>)>,
) -> Option<(D, u32)> {
    let mut candidates =
        seats.filter(|(_, press)| press.get().is_some_and(|(window, _)| window == source));
    let (device, press) = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    Some((device, press.take()?.1))
}

pub(super) fn active<T: PartialEq>(current: &T, event: &T, notified: bool) -> bool {
    !notified && current == event
}

#[test]
fn drag_press_is_unique_window_scoped_and_consumed_once() {
    let a = Cell::new(None);
    let b = Cell::new(Some((5, 90)));
    let take = |window| take_press(window, [(1, &a), (2, &b)].into_iter());
    assert_eq!(take(4), None);
    assert_eq!(take(5), Some((2, 90)));
    assert_eq!(take(5), None);
    a.set(Some((5, 21)));
    b.set(Some((5, 93)));
    assert_eq!(take(5), None);
    a.set(None);
    assert_eq!(take(5), Some((2, 93)));
}

#[test]
fn late_actions_and_duplicate_drops_are_ignored() {
    assert!(!active(&2, &1, false));
    assert!(active(&2, &2, false));
    assert!(!active(&2, &2, true));
}
