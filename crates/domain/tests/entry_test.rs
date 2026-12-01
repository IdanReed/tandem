//! Port of `uhabits-core/src/commonTest/.../core/models/EntryTest.kt`.

use habits_domain::Entry;

const NO: i32 = Entry::NO;
const SKIP: i32 = Entry::SKIP;
const UNKNOWN: i32 = Entry::UNKNOWN;
const YES_AUTO: i32 = Entry::YES_AUTO;
const YES_MANUAL: i32 = Entry::YES_MANUAL;

#[test]
fn test_next_value() {
    check(
        &[
            (YES_AUTO, YES_MANUAL),
            (YES_MANUAL, SKIP),
            (SKIP, NO),
            (NO, UNKNOWN),
            (UNKNOWN, YES_MANUAL),
        ],
        true,
        true,
    );
    check(
        &[
            (YES_AUTO, YES_MANUAL),
            (YES_MANUAL, NO),
            (SKIP, NO),
            (NO, UNKNOWN),
            (UNKNOWN, YES_MANUAL),
        ],
        false,
        true,
    );
    check(
        &[
            (YES_AUTO, YES_MANUAL),
            (YES_MANUAL, SKIP),
            (SKIP, NO),
            (NO, YES_MANUAL),
            (UNKNOWN, YES_MANUAL),
        ],
        true,
        false,
    );
    check(
        &[
            (YES_AUTO, YES_MANUAL),
            (YES_MANUAL, NO),
            (SKIP, NO),
            (NO, YES_MANUAL),
            (UNKNOWN, YES_MANUAL),
        ],
        false,
        false,
    );
}

fn check(map: &[(i32, i32)], is_skip_enabled: bool, are_question_marks_enabled: bool) {
    for &(value, expected) in map {
        assert_eq!(
            Entry::next_toggle_value(value, is_skip_enabled, are_question_marks_enabled),
            expected
        );
    }
}
