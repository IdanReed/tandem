//! Upstream `HintList` and `HintPresenter`: one "Did you know?" hint per
//! day, after the first run, until the list runs out.

use habits_domain::LocalDate;

use crate::prefs::Prefs;
use crate::strings;

/// Upstream `HintList` over `prefs` and `hints`, with "today" passed in.
pub struct HintList<'a> {
    prefs: &'a mut Prefs,
    hints: &'a [&'a str],
}

impl<'a> HintList<'a> {
    pub fn new(prefs: &'a mut Prefs, hints: &'a [&'a str]) -> Self {
        HintList { prefs, hints }
    }

    /// Upstream `pop()`: the next hint, marked as read; `None` when all were
    /// shown.
    pub fn pop(&mut self, today: LocalDate) -> Option<String> {
        let next = self.prefs.last_hint_number() + 1;
        let hint = self.hints.get(usize::try_from(next).ok()?)?;
        self.prefs.update_last_hint(next, today);
        Some((*hint).to_owned())
    }

    /// Upstream `shouldShow()`: a hint was last shown before today.
    pub fn should_show(&self, today: LocalDate) -> bool {
        self.prefs
            .last_hint_date()
            .is_some_and(|last| last.is_older_than(today))
    }
}

/// Upstream `HintViewState`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HintViewState {
    pub visible: bool,
    pub text: Option<String>,
}

const HIDDEN: HintViewState = HintViewState {
    visible: false,
    text: None,
};

/// Upstream `HintPresenter`.
pub struct HintPresenter<'a> {
    list: HintList<'a>,
}

impl<'a> HintPresenter<'a> {
    pub fn new(list: HintList<'a>) -> Self {
        HintPresenter { list }
    }

    pub fn initial(&mut self, today: LocalDate) -> HintViewState {
        if !self.list.should_show(today) {
            return HIDDEN;
        }
        match self.list.pop(today) {
            Some(text) => HintViewState {
                visible: true,
                text: Some(text),
            },
            None => HIDDEN,
        }
    }

    /// Upstream `dismissed()`: hidden, nothing marked read.
    pub fn dismissed() -> HintViewState {
        HIDDEN
    }
}

/// The hint shown when the list screen appears, with upstream's hints.
pub fn initial(prefs: &mut Prefs, today: LocalDate) -> Option<String> {
    let hints = strings::HINTS;
    HintPresenter::new(HintList::new(prefs, &hints))
        .initial(today)
        .text
}
