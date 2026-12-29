use melosik_core::{ConnectionState, LmsFailure, LmsReply, RingSound, Ringing, Ticket, UiUpdate};

use super::*;
use crate::scenes::alarm_list;
use crate::text::Lang;

const T: Duration = Duration::from_secs(5);

/// Connected, with a default of 40, a first alarm of its own volume and a second at the default.
fn model(lang: Lang) -> Model {
    let mut m = Model::new(lang, "lms");
    let mut list = alarm_list("Radio Nova", "Morning playlist");
    list[0].spec.volume = Some(55);
    list[1].spec.volume = Some(40);
    for update in [
        UiUpdate::Connection(ConnectionState::Connected {
            version: "9.1.2".into(),
        }),
        UiUpdate::AlarmDefaultVolume(Some(40)),
        UiUpdate::Alarms(list),
    ] {
        m.apply(&update, T);
    }
    m
}

fn lost(m: &mut Model) {
    let state = ConnectionState::Retrying {
        attempt: 1,
        delay: Duration::from_secs(5),
    };
    m.apply(&UiUpdate::Connection(state), T);
}

/// The default moved by `delta` and its page left: the ticket and the volume sent.
fn change_default(m: &mut Model, delta: i32) -> Option<(Ticket, u8)> {
    m.volume_open_default();
    m.volume_step(delta);
    match m.volume_leave()? {
        UiCommand::Lms(LmsRequest {
            ticket,
            action: LmsAction::AlarmDefaultVolume(volume),
        }) => Some((ticket, volume)),
        other => panic!("{other:?}"),
    }
}

fn answered(m: &mut Model, ticket: Ticket, result: Result<LmsReply, LmsFailure>) {
    m.apply(&UiUpdate::Answer(LmsAnswer { ticket, result }), T);
}

fn shown_default(m: &Model) -> String {
    m.settings_view(T).volume_sub.to_string()
}

#[test]
fn the_default_is_sent_once_when_the_page_is_left() {
    let mut m = model(Lang::En);
    m.volume_open_default();
    assert!(m.volume_step(-2));
    assert!(m.volume_step(6));
    assert_eq!(m.volume_view(T).value, "44%");
    assert_eq!(shown_default(&m), "40%", "not saved yet");
    let sent = m.volume_leave().unwrap();
    assert!(matches!(
        sent,
        UiCommand::Lms(LmsRequest {
            action: LmsAction::AlarmDefaultVolume(44),
            ..
        })
    ));
    assert_eq!(shown_default(&m), "44%");
    assert!(m.volume_leave().is_none(), "already left");
}

#[test]
fn leaving_without_a_new_value_sends_nothing() {
    let mut m = model(Lang::En);
    assert_eq!(change_default(&mut m, 0), None);
    m.volume_open_default();
    m.volume_step(4);
    m.volume_step(-4);
    assert!(m.volume_leave().is_none());
    // The server's value moves under an untouched page: leaving does not undo it.
    m.volume_open_default();
    m.apply(&UiUpdate::AlarmDefaultVolume(Some(62)), T);
    assert_eq!(m.volume_view(T).value, "62%");
    assert!(m.volume_leave().is_none());
    assert_eq!(shown_default(&m), "62%");
}

/// Kept, the value at the limit would undo a change made on the server meanwhile.
#[test]
fn a_step_past_a_limit_keeps_nothing() {
    for (limit, delta) in [(0, -2), (10, -2), (100, 2)] {
        let mut m = model(Lang::En);
        m.apply(&UiUpdate::AlarmDefaultVolume(Some(limit)), T);
        m.volume_open_default();
        assert!(!m.volume_step(delta));
        m.apply(&UiUpdate::AlarmDefaultVolume(Some(62)), T);
        assert_eq!(m.volume_view(T).value, "62%");
        assert!(m.volume_leave().is_none());
    }
}

#[test]
fn an_editor_opened_before_the_new_list_takes_its_volume() {
    let mut m = model(Lang::En);
    m.apply(&UiUpdate::AlarmDefaultVolume(Some(50)), T);
    m.editor_open(2);
    assert_eq!(m.editor_view(T).volume_sub, "40%");
    let mut list = alarm_list("Radio Nova", "Morning playlist");
    list[1].spec.volume = Some(50);
    m.apply(&UiUpdate::Alarms(list), T);
    assert_eq!(m.editor_view(T).volume_sub, "Default · 50%");
}

#[test]
fn a_default_that_moves_alone_leaves_an_open_editor_its_volume() {
    let mut m = model(Lang::En);
    m.editor_open(2);
    assert_eq!(m.editor_view(T).volume_sub, "Default · 40%");
    m.apply(&UiUpdate::AlarmDefaultVolume(Some(62)), T);
    assert_eq!(m.editor_view(T).volume_sub, "40%");
}

#[test]
fn a_refused_default_gives_an_open_editor_its_own_volume_back() {
    let mut m = model(Lang::En);
    m.apply(&UiUpdate::AlarmDefaultVolume(Some(30)), T);
    let (ticket, volume) = change_default(&mut m, 10).unwrap();
    assert_eq!(volume, 40);
    m.editor_open(2);
    assert_eq!(m.editor_view(T).volume_sub, "Default · 40%");
    answered(&mut m, ticket, Err(LmsFailure::Busy));
    assert_eq!(shown_default(&m), "30%");
    assert_eq!(m.editor_view(T).volume_sub, "40%");
}

#[test]
fn without_a_server_the_default_is_shown_but_not_changed() {
    let mut m = model(Lang::En);
    lost(&mut m);
    m.volume_open_default();
    let view = m.volume_view(T);
    assert!(view.banner && !view.editable);
    assert_eq!(view.banner_title, "Server unreachable");
    assert_eq!(view.value, "40%");
    assert!(!view.knob, "left to the player");
    assert!(!m.volume_step(2));
    assert!(m.volume_leave().is_none());

    // Lost once the value has moved.
    let mut m = model(Lang::En);
    m.volume_open_default();
    assert!(m.volume_step(2));
    m.apply(&UiUpdate::Network(false), T);
    assert_eq!(m.volume_view(T).banner_title, "No network");
    assert!(!m.volume_view(T).knob);
    m.apply(&UiUpdate::Network(true), T);
    assert!(m.volume_view(T).knob, "back with the network");
    m.apply(&UiUpdate::Network(false), T);
    assert!(m.volume_leave().is_none());
    assert_eq!(shown_default(&m), "40%");
}

#[test]
fn a_failed_default_goes_back_and_a_saved_one_stays() {
    let mut m = model(Lang::En);
    let (ticket, volume) = change_default(&mut m, 10).unwrap();
    assert_eq!(volume, 50);
    answered(&mut m, ticket, Err(LmsFailure::Failed("no".into())));
    assert_eq!(shown_default(&m), "40%");
    let (ticket, _) = change_default(&mut m, 10).unwrap();
    answered(&mut m, ticket, Ok(LmsReply::Done));
    assert_eq!(shown_default(&m), "50%");
}

#[test]
fn a_refused_default_is_told_where_its_row_is() {
    let mut m = model(Lang::En);
    let (ticket, _) = change_default(&mut m, 10).unwrap();
    assert!(!m.settings_view(T).banner);
    answered(&mut m, ticket, Err(LmsFailure::Failed("no".into())));
    let view = m.settings_view(T);
    assert!(view.banner);
    assert_eq!(view.banner_title, "Couldn't save the alarm");
    m.volume_open_default();
    assert_eq!(m.volume_view(T).banner_title, "Couldn't save the alarm");
    m.volume_failure_dismissed();
    assert!(!m.volume_view(T).banner);
    assert!(!m.settings_view(T).banner);
}

#[test]
fn an_older_answer_does_not_touch_a_newer_default() {
    let mut m = model(Lang::En);
    let (first, _) = change_default(&mut m, 10).unwrap();
    let (second, volume) = change_default(&mut m, 10).unwrap();
    assert_eq!(volume, 60, "from the value sent, not the server's");
    answered(&mut m, first, Err(LmsFailure::Expired));
    assert_eq!(shown_default(&m), "60%");
    answered(&mut m, second, Ok(LmsReply::Done));
    assert_eq!(shown_default(&m), "60%");
}

#[test]
fn a_default_never_read_cannot_be_moved() {
    let mut m = model(Lang::En);
    m.apply(&UiUpdate::AlarmDefaultVolume(None), T);
    assert_eq!(shown_default(&m), "");
    m.volume_open_default();
    let view = m.volume_view(T);
    assert!(!view.editable && !view.knob);
    assert_eq!(view.value, "");
    assert!(!m.volume_step(2));
    assert!(m.volume_leave().is_none());
}

#[test]
fn the_page_of_an_alarm_moves_the_editor_and_not_the_default() {
    let mut m = model(Lang::Fr);
    assert!(!m.volume_open_alarm(), "no editor");
    m.editor_open(0);
    assert!(m.volume_open_alarm());
    let view = m.volume_view(T);
    assert!(view.for_alarm && view.editable && view.knob);
    assert!(!view.default_on);
    assert_eq!(view.title, "Volume du réveil");
    assert_eq!(view.value, "55\u{a0}%");
    assert_eq!(view.default_sub, "Comme dans Réglages\u{a0}: 40\u{a0}%");
    assert!(m.volume_step(-15));
    assert!(m.volume_view(T).default_on, "at the default's value");
    assert!(m.volume_step(-100));
    assert_eq!(m.volume_view(T).percent, 10.0);
    assert!(!m.volume_step(-2), "already at the bottom");
    assert!(m.volume_use_default());
    assert!(!m.volume_use_default(), "already on");
    assert_eq!(m.volume_view(T).value, "40\u{a0}%");
    assert!(
        m.volume_leave().is_none(),
        "the value of one alarm leaves with OK"
    );
    m.volume_close();
    assert_eq!(m.volume_view(T), VolumeData::default());
    assert_eq!(m.editor_view(T).volume_sub, "Par défaut · 40\u{a0}%");
    assert_eq!(shown_default(&m), "40\u{a0}%");
}

#[test]
fn the_switch_needs_the_page_of_an_alarm_and_a_default() {
    let mut m = model(Lang::En);
    m.volume_open_default();
    assert!(!m.volume_use_default());
    m.volume_close();
    m.apply(&UiUpdate::AlarmDefaultVolume(None), T);
    m.editor_open(0);
    assert!(m.volume_open_alarm(), "the alarm has a volume to change");
    assert!(!m.volume_use_default());
    assert_eq!(m.volume_view(T).default_sub, "");
}

#[test]
fn an_alarm_being_saved_keeps_its_volume() {
    let mut m = model(Lang::En);
    m.editor_open(0);
    assert!(m.volume_open_alarm());
    m.volume_step(2);
    assert!(m.editor_ok().is_some());
    assert!(!m.volume_step(2));
    assert!(!m.volume_use_default());
    assert!(!m.volume_view(T).editable);
    m.volume_close();
    assert!(!m.volume_open_alarm());
}

#[test]
fn the_page_closes_with_its_editor_and_a_new_one_is_another() {
    let mut m = model(Lang::En);
    assert_eq!(m.volume_generation(), None);
    m.editor_open(0);
    m.volume_open_alarm();
    let first = m.volume_generation();
    assert!(first.is_some());
    m.editor_close();
    assert_eq!(m.volume_generation(), None);
    assert_eq!(m.volume_view(T), VolumeData::default());
    m.editor_open(0);
    m.volume_open_alarm();
    assert_ne!(m.volume_generation(), first);
}

#[test]
fn a_ringing_alarm_gives_the_knob_back_to_the_player() {
    let mut m = model(Lang::En);
    m.volume_open_default();
    assert!(m.volume_view(T).knob);
    let ring = Ringing {
        id: "1".into(),
        sound: RingSound::Server,
    };
    m.apply(&UiUpdate::AlarmRinging(Some(ring)), T);
    assert!(!m.volume_view(T).knob);
    m.apply(&UiUpdate::AlarmRinging(None), T);
    assert!(m.volume_view(T).knob);
}

#[test]
fn a_knob_turn_moves_the_open_page_only() {
    let mut m = model(Lang::En);
    assert!(!m.apply(&UiUpdate::Knob(1), T));
    m.volume_open_default();
    assert!(m.apply(&UiUpdate::Knob(-3), T));
    assert_eq!(m.volume_view(T).value, "34%");
    assert!(m.apply(&UiUpdate::Knob(i32::MAX), T));
    assert_eq!(m.volume_view(T).value, "100%");
}

/// Where a press, then more of them and turns of the knob lead from a volume.
struct Floor {
    from: u8,
    less: u8,
    more: u8,
    lowest: u8,
}

const FLOORS: [Floor; 5] = [
    Floor {
        from: 12,
        less: 10,
        more: 14,
        lowest: 10,
    },
    Floor {
        from: 11,
        less: 10,
        more: 13,
        lowest: 10,
    },
    Floor {
        from: 10,
        less: 10,
        more: 12,
        lowest: 10,
    },
    Floor {
        from: 6,
        less: 6,
        more: 10,
        lowest: 6,
    },
    Floor {
        from: 0,
        less: 0,
        more: 10,
        lowest: 0,
    },
];

/// The ways to turn the volume down as far as it goes.
fn turn_down(m: &mut Model, by_knob: bool) {
    for _ in 0..30 {
        if by_knob {
            m.apply(&UiUpdate::Knob(-4), T);
        } else {
            m.volume_step(-VOLUME_STEP);
        }
    }
}

/// What OK sends as the volume of the alarm.
fn alarm_volume_sent(m: &mut Model) -> Option<u8> {
    match m.editor_ok() {
        Some(UiCommand::Lms(LmsRequest {
            action: LmsAction::AlarmUpdate { spec, .. },
            ..
        })) => spec.volume,
        other => panic!("{other:?}"),
    }
}

fn at_volume(volume: u8) -> Model {
    let mut m = model(Lang::En);
    let mut list = alarm_list("Radio Nova", "Morning playlist");
    list[0].spec.volume = Some(volume);
    m.apply(&UiUpdate::Alarms(list), T);
    m.editor_open(0);
    assert!(m.volume_open_alarm());
    m
}

fn at_default(volume: u8) -> Model {
    let mut m = model(Lang::En);
    m.apply(&UiUpdate::AlarmDefaultVolume(Some(volume)), T);
    m.volume_open_default();
    m
}

fn default_sent(m: &mut Model) -> Option<u8> {
    match m.volume_leave()? {
        UiCommand::Lms(LmsRequest {
            action: LmsAction::AlarmDefaultVolume(volume),
            ..
        }) => Some(volume),
        other => panic!("{other:?}"),
    }
}

/// A page on a volume, and what leaving it sends.
type Paged = (fn(u8) -> Model, fn(&mut Model) -> Option<u8>);
const PAGES: [Paged; 2] = [(at_volume, alarm_volume_sent), (at_default, default_sent)];

/// None when a page that shows `volume` has nothing to send.
fn moved_from(from: u8, volume: u8) -> Option<u8> {
    (from != volume).then_some(volume)
}

#[test]
fn a_step_stops_at_the_minimum_volume() {
    for (open, sent) in PAGES {
        for f in FLOORS {
            for (delta, to) in [(-VOLUME_STEP, f.less), (VOLUME_STEP, f.more)] {
                let mut m = open(f.from);
                assert_eq!(m.volume_view(T).percent, f32::from(f.from));
                assert_eq!(m.volume_step(delta), to != f.from, "{} {delta}", f.from);
                assert_eq!(m.volume_view(T).percent, f32::from(to), "{}", f.from);
                assert_eq!(sent(&mut m), moved_from(f.from, to), "{}", f.from);
            }
        }
    }
}

#[test]
fn nothing_under_the_minimum_volume_is_sent() {
    for (open, sent) in PAGES {
        for f in FLOORS {
            for by_knob in [false, true] {
                let mut m = open(f.from);
                turn_down(&mut m, by_knob);
                assert_eq!(m.volume_view(T).percent, f32::from(f.lowest), "{}", f.from);
                assert_eq!(sent(&mut m), moved_from(f.from, f.lowest), "{}", f.from);
            }
        }
    }
}

#[test]
fn the_minus_key_is_off_at_the_minimum_and_under_it() {
    for (open, _) in PAGES {
        for (volume, on) in [(0, false), (6, false), (10, false), (11, true), (100, true)] {
            assert_eq!(open(volume).volume_view(T).can_lower, on, "{volume}");
        }
    }
}

/// Several notches read at once count as one move up to the minimum.
#[test]
fn a_fast_turn_from_under_the_minimum_stops_at_it() {
    for (open, sent) in PAGES {
        let mut m = open(6);
        assert!(m.apply(&UiUpdate::Knob(5), T));
        assert_eq!(m.volume_view(T).value, "10%");
        assert_eq!(sent(&mut m), Some(10));
    }
}

#[test]
fn use_default_takes_a_default_under_the_minimum() {
    let mut m = at_volume(55);
    m.apply(&UiUpdate::AlarmDefaultVolume(Some(6)), T);
    assert!(m.volume_use_default());
    assert_eq!(m.volume_view(T).value, "6%");
    assert!(!m.volume_step(-VOLUME_STEP));
    assert!(m.volume_view(T).default_on);
    let sent = m.editor_ok();
    let Some(UiCommand::Lms(LmsRequest {
        action: LmsAction::AlarmReplace { spec, .. },
        ..
    })) = sent
    else {
        panic!("{sent:?}");
    };
    assert_eq!(spec.volume, None);
}
