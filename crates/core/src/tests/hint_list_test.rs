//! Ports of `HintListTest` and `HintPresenterTest` (the mocked preferences
//! are a real `Prefs`), plus the hint on the list screen.

use habits_domain::LocalDate;

use super::harness::{Shell, upstream_today};
use crate::event::{Event, ListEvent};
use crate::hints::{HintList, HintPresenter, HintViewState};
use crate::prefs::{Prefs, keys};

const HINTS: [&str; 3] = ["hint1", "hint2", "hint3"];

fn today() -> LocalDate {
    upstream_today()
}

fn with_last_hint(number: i32, date: Option<LocalDate>) -> Prefs {
    let mut prefs = Prefs::new();
    prefs.put_int(keys::LAST_HINT_NUMBER, number);
    if let Some(date) = date {
        prefs.put_long(keys::LAST_HINT_TIMESTAMP, date.unix_time_ms());
    }
    prefs.take_writes();
    prefs
}

#[test]
fn hint_list_pop() {
    let mut prefs = with_last_hint(-1, None);
    assert_eq!(
        HintList::new(&mut prefs, &HINTS).pop(today()).as_deref(),
        Some("hint1")
    );
    // verify { prefs.updateLastHint(0, today) }
    assert_eq!(prefs.last_hint_number(), 0);
    assert_eq!(prefs.last_hint_date(), Some(today()));
    let mut prefs = with_last_hint(2, None);
    assert_eq!(HintList::new(&mut prefs, &HINTS).pop(today()), None);
}

#[test]
fn hint_list_should_show() {
    let mut prefs = with_last_hint(-1, Some(today()));
    assert!(!HintList::new(&mut prefs, &HINTS).should_show(today()));
    let mut prefs = with_last_hint(-1, Some(today().minus(1)));
    assert!(HintList::new(&mut prefs, &HINTS).should_show(today()));
}

const HIDDEN: HintViewState = HintViewState {
    visible: false,
    text: None,
};

#[test]
fn hint_presenter_initial_when_hint_should_not_show() {
    let mut prefs = with_last_hint(-1, Some(today()));
    let state = HintPresenter::new(HintList::new(&mut prefs, &HINTS[..2])).initial(today());
    assert_eq!(state, HIDDEN);
    // verify(notCalled) { prefs.updateLastHint(any(), any()) }
    assert!(prefs.take_writes().is_empty());
}

#[test]
fn hint_presenter_initial_pops_next_hint() {
    let mut prefs = with_last_hint(-1, Some(today().minus(1)));
    let state = HintPresenter::new(HintList::new(&mut prefs, &HINTS[..2])).initial(today());
    assert_eq!(
        state,
        HintViewState {
            visible: true,
            text: Some("hint1".to_owned())
        }
    );
    // verify(exactly(1)) { prefs.updateLastHint(0, today) }
    assert_eq!(
        prefs.take_writes(),
        vec![
            (keys::LAST_HINT_NUMBER.to_owned(), "0".to_owned()),
            (
                keys::LAST_HINT_TIMESTAMP.to_owned(),
                today().unix_time_ms().to_string()
            ),
        ]
    );
}

#[test]
fn hint_presenter_initial_when_no_hint_left() {
    let mut prefs = with_last_hint(2, Some(today().minus(1)));
    let state = HintPresenter::new(HintList::new(&mut prefs, &HINTS[..2])).initial(today());
    assert_eq!(state, HIDDEN);
    assert!(prefs.take_writes().is_empty());
}

#[test]
fn hint_presenter_dismissed() {
    let mut prefs = with_last_hint(-1, Some(today().minus(1)));
    assert_eq!(HintPresenter::dismissed(), HIDDEN);
    assert!(prefs.take_writes().is_empty());
}

#[test]
fn list_screen_shows_one_hint_a_day_until_dismissed() {
    // First run: no hint (the last hint date is set to today).
    let shell = Shell::new().start();
    assert!(shell.view().list.hint.is_none());

    // The next day, the first hint; dismissing hides it.
    let yesterday = (today().minus(1).unix_time_ms()).to_string();
    let mut shell = Shell::new()
        .not_first_run()
        .with_pref(keys::LAST_HINT_NUMBER, "-1")
        .with_pref(keys::LAST_HINT_TIMESTAMP, &yesterday)
        .start();
    let hint = shell.view().list.hint.expect("a hint");
    assert_eq!(hint.title, "Did you know?");
    assert!(hint.text.starts_with("To rearrange the entries"));
    shell.send(Event::List(ListEvent::HintDismissed));
    assert!(shell.view().list.hint.is_none());
    assert_eq!(shell.store.prefs.get(keys::LAST_HINT_NUMBER).unwrap(), "0");
}
