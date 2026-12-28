//! The off view turns into the Clock when the player is turned on, and back when it is turned
//! off. All that moves is a function of the time since the start.

use std::time::Duration;

use crate::scenes::Scene;
use crate::transition::half_to_page;
use crate::{AppWindow, Model, OffData, Page, PowerCurve, PowerFrame, PowerWay, WallClock};
use slint::{ComponentHandle, Image};

/// Where the time, on its way to the Clock, takes its next smaller size.
const SIZE_STEPS: [f32; 4] = [0.2, 0.45, 0.7, 0.92];

/// How far `ms` is in the `len` milliseconds after `from`.
fn part(ms: f32, from: f32, len: f32) -> f32 {
    ((ms - from) / len).clamp(0.0, 1.0)
}

fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

/// What `way` shows `ms` after its start.
#[must_use]
pub fn frame(way: PowerWay, ms: f32) -> PowerFrame {
    let mut frame = match way {
        PowerWay::Off => {
            let cards = 1.0 - ease_out(part(ms, 0.0, 150.0));
            PowerFrame {
                travel: 1.0 - ease_out(part(ms, 0.0, 250.0)),
                left: cards,
                right: cards,
                menu: 1.0 - part(ms, 0.0, 100.0),
                // The date passes where it stands: it cannot fade there.
                notice: if ms > 0.0 { 0.0 } else { 1.0 },
                line: part(ms, 150.0, 100.0),
                size_step: 0,
            }
        }
        PowerWay::Wake | PowerWay::None => {
            let menu = part(ms, 280.0, 120.0);
            PowerFrame {
                travel: ease_out(part(ms, 0.0, 300.0)),
                left: ease_out(part(ms, 120.0, 240.0)),
                right: ease_out(part(ms, 160.0, 240.0)),
                menu,
                notice: menu,
                line: 1.0 - part(ms, 0.0, 120.0),
                size_step: 0,
            }
        }
    };
    for limit in SIZE_STEPS {
        frame.size_step += i32::from(frame.travel >= limit);
    }
    frame
}

/// Gives the window its curves, and the half-way image of its background.
pub(crate) fn wire(ui: &AppWindow) {
    ui.global::<PowerCurve>().on_frame(frame);
    let weak = ui.as_weak();
    ui.on_mix_backdrop(move |wanted| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let full = wanted.then(|| ui.get_backdrop().to_rgb8()).flatten();
        ui.set_mixed_ready(full.is_some());
        let half = full.map(|full| Image::from_rgb8(half_to_page(&full)));
        ui.set_mixed_backdrop(half.unwrap_or_default());
    });
}

/// Starts the movement when the player was turned on or off since the last look, or ends the
/// one that no longer leads to what `model` shows. To be called before [`present`]: it reads on
/// the window what was shown until now.
///
/// The movement is drawn on the geometry of the square: a wide Clock comes and goes at once.
///
/// [`present`]: crate::present
pub fn follow(ui: &AppWindow, model: &Model, wall: &WallClock, at: Duration) {
    let way = if model.off() {
        PowerWay::Off
    } else if model.covered() {
        PowerWay::None
    } else {
        PowerWay::Wake
    };
    if ui.get_powering() {
        if ui.get_wide() || model.ringing() || way != ui.get_power_way() {
            ui.invoke_end_power();
        }
    } else if !ui.get_wide() && !model.ringing() && clock_alone(ui) {
        match way {
            PowerWay::Wake if ui.get_off() => {
                let clock = (model.clock_view(wall, at), model.play_view(at));
                start(ui, way, clock, ui.get_off_data());
            }
            PowerWay::Off if !ui.get_covered() && ui.get_power_known() => {
                let clock = (ui.get_clock(), ui.get_play());
                start(ui, way, clock, model.off_view(wall));
            }
            _ => {}
        }
    }
    if way == PowerWay::Wake && model.powered() {
        ui.set_power_known(true);
    }
}

/// Whether nothing but the Clock is shown, or lies under the off view.
fn clock_alone(ui: &AppWindow) -> bool {
    let menu = ui.get_menu_open() || ui.get_menu_shade() > 0.0;
    let over = menu || ui.get_editor().open || ui.get_sheet_open() || ui.get_ringing();
    ui.get_page() == Page::Clock && !ui.get_sliding() && !over
}

fn start(ui: &AppWindow, way: PowerWay, clock: (crate::ClockData, crate::PlayData), off: OffData) {
    ui.set_power_clock(clock.0);
    ui.set_power_play(clock.1);
    ui.set_power_card_cover(ui.get_clock_cover());
    ui.set_power_has_cover(ui.get_has_cover());
    ui.set_power_off(off);
    ui.invoke_start_power(way, ui.get_has_backdrop());
}

/// Shows the frame of a scene `ms` after the start of `way`, and stays there.
pub(crate) fn stop_at(ui: &AppWindow, scene: &Scene, way: PowerWay, ms: f32) {
    let model = &scene.model;
    let clock = (
        model.clock_view(&scene.wall, scene.at),
        model.play_view(scene.at),
    );
    start(ui, way, clock, model.off_view(&scene.wall));
    #[allow(clippy::cast_precision_loss)]
    ui.invoke_power_to(ms / ui.get_power_time() as f32);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of the mockup: travel, size, left card, right card, menu key, alarm line.
    type Row = (f32, [f32; 6]);

    fn values(way: PowerWay, ms: f32) -> [f32; 6] {
        let f = frame(way, ms);
        #[allow(clippy::cast_precision_loss)]
        let size = f.size_step as f32;
        [f.travel, size, f.left, f.right, f.menu, f.line]
    }

    fn assert_rows(way: PowerWay, rows: &[Row]) {
        for (ms, expected) in rows {
            let got = values(way, *ms);
            let near = got.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.001);
            assert!(near, "{way:?} at {ms} ms: {got:?}, expected {expected:?}");
        }
    }

    const OFF: [f32; 6] = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    const CLOCK: [f32; 6] = [1.0, 4.0, 1.0, 1.0, 1.0, 0.0];

    #[test]
    fn the_wake_follows_the_frames_of_the_mockup() {
        let rows = [
            (0.0, OFF),
            (60.0, [0.488, 2.0, 0.0, 0.0, 0.0, 0.5]),
            (120.0, [0.784, 3.0, 0.0, 0.0, 0.0, 0.0]),
            (200.0, [0.963, 4.0, 0.7037, 0.4213, 0.0, 0.0]),
            (300.0, [1.0, 4.0, 0.984_375, 0.9277, 0.166_67, 0.0]),
            (400.0, CLOCK),
        ];
        assert_rows(PowerWay::Wake, &rows);
    }

    #[test]
    fn the_way_back_follows_the_frames_of_the_mockup() {
        let rows = [
            (0.0, CLOCK),
            (50.0, [0.512, 2.0, 0.2963, 0.2963, 0.5, 0.0]),
            (100.0, [0.216, 1.0, 0.037, 0.037, 0.0, 0.0]),
            (150.0, [0.064, 0.0, 0.0, 0.0, 0.0, 0.0]),
            (200.0, [0.008, 0.0, 0.0, 0.0, 0.0, 0.5]),
            (250.0, OFF),
        ];
        assert_rows(PowerWay::Off, &rows);
    }

    #[test]
    fn out_of_its_time_a_way_shows_its_ends() {
        for past in [-50.0, 0.0] {
            assert_eq!(values(PowerWay::Wake, past), OFF);
            assert_eq!(values(PowerWay::Off, past), CLOCK);
        }
        for past in [400.0, 500.0, 60_000.0] {
            assert_eq!(values(PowerWay::Wake, past), CLOCK);
            assert_eq!(values(PowerWay::Off, past), OFF);
        }
    }

    #[test]
    fn the_time_takes_each_size_once_and_in_order() {
        for (way, sizes) in [
            (PowerWay::Wake, [0, 1, 2, 3, 4]),
            (PowerWay::Off, [4, 3, 2, 1, 0]),
        ] {
            let mut seen: Vec<i32> = (0_u16..=400)
                .map(|ms| frame(way, f32::from(ms)).size_step)
                .collect();
            seen.dedup();
            assert_eq!(seen, sizes, "{way:?}");
        }
    }

    #[test]
    fn nothing_goes_back_on_its_way() {
        for (way, sign) in [(PowerWay::Wake, 1.0), (PowerWay::Off, -1.0)] {
            for ms in 0_u16..400 {
                let (a, b) = (f32::from(ms), f32::from(ms + 1));
                let (before, after) = (values(way, a), values(way, b));
                for i in 0..5 {
                    assert!((after[i] - before[i]) * sign >= 0.0, "{way:?} {ms} {i}");
                }
                assert!((after[5] - before[5]) * sign <= 0.0, "{way:?} {ms}");
            }
        }
    }

    /// The date passes where the battery pill and the banner stand.
    #[test]
    fn the_pill_and_the_banner_show_only_while_the_date_is_at_rest() {
        for ms in 0_u16..=400 {
            for way in [PowerWay::Wake, PowerWay::Off] {
                let f = frame(way, f32::from(ms));
                assert!(f.notice <= 0.0 || f.travel >= 0.999, "{way:?} {ms}");
            }
        }
        assert_eq!(frame(PowerWay::Wake, 400.0).notice, 1.0);
        assert_eq!(frame(PowerWay::Off, 0.0).notice, 1.0);
    }
}
