//! The least volume the keys of "Alarm volume" give.

use melosik_core::LmsAction;

use super::*;

#[test]
fn a_key_held_down_stops_at_the_minimum_volume() {
    let (ui, _model, sink) = alarms_with_sink("alarm-volume-own");
    press(&ui, LESS);
    held_for(10_000);
    release(&ui, LESS);
    assert_eq!(ui.get_alarm_volume().value, "10%");
    tap(&ui, BACK.0, BACK.1);
    render_capture(&ui, 720, 720).unwrap();
    tap(&ui, OK.0, OK.1);
    let sent = asked(&sink);
    let [LmsAction::AlarmUpdate { spec, .. }] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(spec.volume, Some(10));
}
