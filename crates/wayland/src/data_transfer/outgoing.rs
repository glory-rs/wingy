use std::cell::Cell;

pub(super) fn take_press<'a, W: Copy + Eq + 'a, S, D>(
    source: W,
    event: Option<(S, u32)>,
    lookup: impl FnOnce(&S) -> Option<(D, &'a Cell<Option<(W, u32)>>)>,
) -> Option<(D, u32)> {
    let (seat, serial) = event?;
    let (device, press) = lookup(&seat)?;
    if press.get() != Some((source, serial)) {
        return None;
    }
    press.set(None);
    Some((device, serial))
}

pub(super) fn active<T: PartialEq>(current: &T, event: &T, notified: bool) -> bool {
    !notified && current == event
}

#[test]
fn event_identifies_the_press_even_when_two_seats_share_a_window() {
    let presses = [Cell::new(Some((5, 90))), Cell::new(Some((5, 90)))];
    let take = |window, event| {
        take_press(window, event, |&seat: &usize| {
            Some((seat, presses.get(seat)?))
        })
    };
    assert_eq!(take(5, None), None);
    assert_eq!(take(5, Some((2, 90))), None);
    assert_eq!(take(4, Some((1, 90))), None);
    assert_eq!(take(5, Some((1, 90))), Some((1, 90)));
    assert_eq!(take(5, Some((1, 90))), None);
    assert_eq!(take(5, Some((0, 90))), Some((0, 90)));
}

#[test]
fn queued_events_cannot_borrow_a_later_press() {
    let press = Cell::new(None);
    let take = |serial| take_press(5, Some((1, serial)), |_| Some((1, &press)));
    assert_eq!(take(20), None);
    press.set(Some((5, 21)));
    assert_eq!(take(20), None);
    assert_eq!(take(21), Some((1, 21)));
}

#[test]
fn late_actions_and_duplicate_drops_are_ignored() {
    assert!(!active(&2, &1, false));
    assert!(active(&2, &2, false));
    assert!(!active(&2, &2, true));
}
