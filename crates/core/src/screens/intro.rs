//! The first-run intro (upstream `IntroActivity`: three slides).

use crux_core::Command;

use crate::cmd::Cmd;
use crate::event::IntroEvent;
use crate::model::{Model, Route};
use crate::strings;
use crate::view_model::{IntroPageVm, IntroVm};

pub fn update(event: IntroEvent, model: &mut Model) -> Cmd {
    match event {
        IntroEvent::Done => model.nav.retain(|r| *r != Route::Intro),
    }
    Command::done()
}

pub fn view() -> IntroVm {
    let page = |title: &str, description: &str| IntroPageVm {
        title: title.to_owned(),
        description: description.to_owned(),
    };
    IntroVm {
        pages: vec![
            page(strings::INTRO_TITLE_1, strings::INTRO_DESCRIPTION_1),
            page(strings::INTRO_TITLE_2, strings::INTRO_DESCRIPTION_2),
            page(strings::INTRO_TITLE_4, strings::INTRO_DESCRIPTION_4),
        ],
        done_label: strings::DONE.to_owned(),
        next_label: strings::NEXT.to_owned(),
    }
}
