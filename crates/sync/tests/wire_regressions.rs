//! Regressions found by the property tests.

use habits_sync::{API_VERSION, Change, HabitField, Hlc, SyncRequest, SyncResponse};

fn target(v: f64) -> Change {
    Change::Habit {
        habit: "h0".into(),
        field: HabitField::TargetValue(v),
        hlc: Hlc {
            wall_ms: 0,
            counter: 0,
            node: 1,
        },
    }
}

fn target_bits(changes: &[Change]) -> Vec<u64> {
    changes
        .iter()
        .map(|c| match c {
            Change::Habit {
                field: HabitField::TargetValue(v),
                ..
            } => v.to_bits(),
            other => panic!("decoded {other:?}"),
        })
        .collect()
}

/// serde_json's default float parser is not correctly rounded: this value
/// came back one ULP off (…6445 → …6444) inside a `SyncRequest`, so a habit's
/// target value differed between the device that wrote it and every replica
/// that received it. Fixed by enabling serde_json's `float_roundtrip` from
/// `habits-sync`.
#[test]
fn target_value_survives_the_wire_bit_for_bit() {
    let values = [
        -978_496.524_614_644_5_f64,
        0.1 + 0.2,
        1.0e-300,
        f64::MAX,
        f64::MIN_POSITIVE,
        123_456.789_012_345_67,
    ];
    let changes: Vec<Change> = values.iter().copied().map(target).collect();
    let want: Vec<u64> = values.iter().map(|v| v.to_bits()).collect();

    let req = SyncRequest {
        api_version: API_VERSION,
        node: 0,
        cursor: 0,
        changes: changes.clone(),
        server_id: String::new(),
    };
    let back: SyncRequest = serde_json::from_str(&serde_json::to_string(&req).unwrap()).unwrap();
    assert_eq!(target_bits(&back.changes), want, "SyncRequest");

    let resp = SyncResponse {
        cursor: 0,
        changes: changes.clone(),
        server_id: "0123abcd".into(),
    };
    let back: SyncResponse = serde_json::from_slice(&serde_json::to_vec(&resp).unwrap()).unwrap();
    assert_eq!(target_bits(&back.changes), want, "SyncResponse");

    for c in &changes {
        let back: Change = serde_json::from_str(&serde_json::to_string(c).unwrap()).unwrap();
        assert_eq!(
            target_bits(&[back]),
            target_bits(std::slice::from_ref(c)),
            "Change"
        );
    }
}
