//! Port of `uhabits-core/src/commonTest/.../core/models/WeekdayListTest.kt`.

use habits_domain::WeekdayList;

#[test]
fn test() {
    let days_int = 124;
    let days_array = [false, false, true, true, true, true, true];
    let mut list = WeekdayList(days_array);
    assert_eq!(days_array, list.to_array());
    assert_eq!(days_int, list.to_packed());
    list = WeekdayList::from_packed(days_int);
    assert_eq!(days_array, list.to_array());
    assert_eq!(days_int, list.to_packed());
}

#[test]
fn test_empty() {
    let list = WeekdayList::from_packed(0);
    assert!(list.is_empty());
    assert!(!WeekdayList::EVERY_DAY.is_empty());
}

#[test]
fn test_weekday_list_int_constructor_to_string() {
    let string = WeekdayList::from_packed(0).to_string();
    assert_eq!(
        "{weekdays: [false,false,false,false,false,false,false]}",
        string
    );
}

#[test]
fn test_weekday_list_boolean_array_constructor_to_string() {
    let string = WeekdayList([false, false, true, true, true, true, true]).to_string();
    assert_eq!("{weekdays: [false,false,true,true,true,true,true]}", string);
}
