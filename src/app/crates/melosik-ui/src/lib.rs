//! Slint UI: theme, screens, the models bound to them, scale and layout choice.

mod about_screen;
pub mod art;
pub mod browse;
pub mod browse_screen;
mod clock_screen;
pub mod columns;
mod covers;
mod delete;
pub mod editor;
pub mod hold;
pub mod keyboard;
mod keyboard_screen;
mod licences;
mod light_screen;
pub mod modes;
pub mod modes_screen;
pub mod nav;
mod network_screen;
mod night_screen;
mod pixels;
pub mod power_motion;
pub mod queue;
pub mod queue_screen;
pub mod render;
pub mod scale;
pub mod scenes;
mod server_screen;
pub mod sheet;
pub mod sheet_screen;
mod slide;
pub mod swipe;
pub mod text;
pub mod transition;
pub mod view;
pub mod waveform;
pub mod window;
pub mod written;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use browse_screen::Then;
pub use clock_screen::wire_zone_times;
use covers::Arrived;
use editor::{Field, REPEAT_TICK, Repeat};
use melosik_core::{
    BatteryLevel, CommandSink, CoverRef, DateFormat, IdleDelay, Lane, Language, LmsAnswer,
    LmsReply, NightTheme, QueueSaved, ServerCommand, SettingChange, TimeFormat, UiCommand,
    UiUpdate,
};
use slint::{ComponentHandle, Image, Model as _, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};

// The code Slint generates unwraps internally; the workspace lints are for hand-written code.
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod generated {
    slint::include_modules!();
}
pub use generated::*;

/// Fonts embedded beside the ones the Slint compiler embeds: sizes that carry only the glyphs
/// of a few catalog strings (see build.rs).
pub mod fonts {
    use slint::private_unstable_api::re_exports::{BitmapFont, BitmapGlyph, BitmapGlyphs, Slice};

    include!(concat!(env!("OUT_DIR"), "/glyph_subsets.rs"));

    /// Registers the subset fonts with the software renderer of this thread; registering twice
    /// is harmless.
    pub fn register() {
        let renderer: &dyn slint::platform::Renderer =
            &slint::platform::software_renderer::SoftwareRenderer::new();
        for font in ALL {
            renderer.register_bitmap_font(font);
        }
    }
}

/// Creates the window with the subset fonts registered: a text in an unregistered family is
/// drawn from the default font instead.
pub fn new_window() -> Result<AppWindow, slint::PlatformError> {
    // After the window: its generated code registers the compiler's fonts first, so a request
    // that matches no family never falls back on a subset (first font wins a weight tie).
    let ui = AppWindow::new()?;
    fonts::register();
    power_motion::wire(&ui);
    columns::wire(&ui);
    Ok(ui)
}

pub use nav::Navigator;
pub use render::{Capture, CaptureError, offscreen_window, render_capture};
pub use scale::{Layout, ScreenInfo, layout_for, scale_for, strip_scale};
pub use text::Lang;
pub use view::{Model, TransportKey, VOLUME_STEP, WallClock};

/// Sets the theme scale for a screen; returns the layout and the scale.
pub fn set_screen(ui: &AppWindow, screen: ScreenInfo, forced: Option<f32>) -> (Layout, f32) {
    let layout = layout_for(screen.width_px, screen.height_px);
    let strip = layout == Layout::Strip;
    let scale = if strip {
        strip_scale(screen.height_px)
    } else {
        scale_for(screen, forced)
    };
    ui.global::<Theme>().set_strip(strip);
    ui.global::<Theme>().set_scale(scale);
    ui.set_wide(layout == Layout::Wide);
    (layout, scale)
}

pub fn present(ui: &AppWindow, model: &Model, wall: &WallClock, at: Duration) {
    ui.set_clock(model.clock_view(wall, at));
    show_now(ui, model, at);
    transition::show(ui, model, at);
    ui.set_menu(model.menu_view());
    ui.set_menu_queue_sub(model.menu_queue_sub(at).into());
    ui.set_menu_alarms_sub(model.menu_alarms_sub().into());
    ui.set_menu_clock(model.menu_clock_view(wall));
    let (card, now) = model.menu_now_view(at);
    ui.set_menu_card(card);
    ui.set_menu_now(now);
    show_alarms(ui, model, at);
    ui.set_settings(model.settings_view(at));
    keyboard_screen::show(ui, model, at);
    ui.set_language(model.language_view());
    ui.set_idle(model.idle_view());
    ui.set_battery_level(model.battery_level_view());
    show_battery(ui, model, wall);
    ui.set_track_error(model.track_error_view(at));
    clock_screen::show(ui, model);
    ui.set_device_time(model.device_time(wall));
    let dates = model.date_format_view(wall);
    ui.set_date_format(DateFormatData {
        rows: kept_rows(ui.get_date_format().rows, dates.rows),
        ..dates
    });
    about_screen::show(ui, model);
    ui.set_night_theme(model.night_theme_view());
    ui.set_brightness(model.brightness_view());
    ui.set_night_page(model.night_page_view());
    show_preview(ui, model);
    ui.set_night(model.night_view(wall));
    ui.set_asleep(model.asleep());
    ui.set_at_rest(model.at_rest());
    ui.set_off_data(model.off_view(wall));
    ui.set_off(model.off());
    let mut editor = model.editor_view(at);
    editor.days = kept_rows(ui.get_editor().days, editor.days);
    if !editor.open {
        ui.set_picking(false);
    }
    ui.set_editor(editor);
    delete::show(ui, model, at);
    show_volume(ui, model, at);
    let ringing = model.ringing();
    // The ring view is read only while the screen is up.
    if ringing {
        ui.set_ring(model.ringing_view(wall));
    }
    ui.set_ringing(ringing);
}

fn show_battery(ui: &AppWindow, model: &Model, wall: &WallClock) {
    ui.global::<BatteryLook>().set_mark(model.battery_mark());
    ui.set_battery_banner(model.battery_banner(wall));
}

/// What the pages say of the track.
fn show_now(ui: &AppWindow, model: &Model, at: Duration) {
    ui.set_volume_shown(model.volume_shown(at));
    ui.set_now(model.now_view(at));
    ui.set_track(model.track_view(at));
    ui.set_time(model.time_view(at));
    ui.set_play(model.play_view(at));
    ui.set_has_cover(model.has_cover());
}

/// A closed preview keeps what it showed, for its slide to end.
fn show_preview(ui: &AppWindow, model: &Model) {
    if let Some(data) = model.preview_view() {
        ui.set_night_preview(data);
    }
}

/// The model closes the page as soon as it is left, to send its value and give the knob back;
/// what it showed stays until its slide ends.
fn show_volume(ui: &AppWindow, model: &Model, at: Duration) {
    let leaves = ui.get_sliding() && ui.get_page_left() == Page::AlarmVolume;
    let shown = if leaves && model.volume_generation().is_none() {
        VolumeData {
            knob: false,
            ..ui.get_alarm_volume()
        }
    } else {
        model.volume_view(at)
    };
    ui.set_alarm_volume(shown);
}

/// When something shown now changes by itself: the volume banner or the banner of a failed
/// transport key or of a track goes away, a change of track moves on. None when nothing does,
/// so that the caller keeps no timer running.
fn next_hide(model: &Model, at: Duration) -> Option<Duration> {
    // Also under the menu or the ring screen: closing them must not bring back a banner
    // past its time.
    let banner = model.transport_hide_at(at);
    let volume = model.volume_hide_at().filter(|end| *end > at);
    let track = model.transition.next(at);
    let named = model.name_hide_at(at);
    let server = model.server_hide_at(at);
    volume
        .into_iter()
        .chain(banner)
        .chain(track)
        .chain(named)
        .chain(server)
        .chain(model.network_hide_at(at))
        .chain(model.track_error_hide_at(at))
        .min()
}

/// How often a command that must not be lost is offered again to a full queue.
const OFFER_RETRY: Duration = Duration::from_millis(100);

/// Arms `timer` to run `refresh` when the next thing shown changes by itself, or stops it.
pub fn arm_hide(
    timer: &slint::Timer,
    model: &Model,
    at: Duration,
    refresh: impl FnMut() + 'static,
) {
    match next_hide(model, at) {
        Some(when) => {
            // The timers count whole milliseconds, rounded down: too early, nothing is due and
            // the timer is armed again for nothing.
            let wait = when.saturating_sub(at).as_nanos().div_ceil(1_000_000);
            let wait = Duration::from_millis(u64::try_from(wait).unwrap_or(u64::MAX));
            timer.start(slint::TimerMode::SingleShot, wait, refresh);
        }
        None => timer.stop(),
    }
}

/// A list keeps one model, changed row by row: a new model each tick would make the repeater
/// rebuild its rows and drop a touch in progress.
fn kept_rows<T: Clone + PartialEq + 'static>(kept: ModelRc<T>, fresh: ModelRc<T>) -> ModelRc<T> {
    let Some(rows) = kept.as_any().downcast_ref::<VecModel<T>>() else {
        return fresh;
    };
    if rows.row_count() == fresh.row_count() {
        for (index, row) in fresh.iter().enumerate() {
            if rows.row_data(index).as_ref() != Some(&row) {
                rows.set_row_data(index, row);
            }
        }
    } else {
        rows.set_vec(fresh.iter().collect::<Vec<_>>());
    }
    kept
}

/// Hands the window's navigation callbacks to `nav`, which then owns the page shown.
pub fn wire_navigation(ui: &AppWindow, nav: Navigator) {
    let slides = Rc::new(slide::Slides::new(ui, slide::Shown::of(&nav)));
    let nav = Rc::new(RefCell::new(nav));
    let weak = ui.as_weak();
    let s = slides.clone();
    ui.on_end_slide(move || {
        if let Some(ui) = weak.upgrade() {
            s.end(&ui);
        }
    });
    let weak = ui.as_weak();
    let step = move |change: &dyn Fn(&mut Navigator) -> bool| {
        let shown = {
            let mut nav = nav.borrow_mut();
            change(&mut nav).then(|| (slide::Shown::of(&nav), nav.forward()))
        };
        if let (Some((shown, forward)), Some(ui)) = (shown, weak.upgrade()) {
            slides.go(&ui, shown, forward);
        }
    };
    let s = step.clone();
    ui.on_open_menu(move || s(&Navigator::open_menu));
    let s = step.clone();
    ui.on_close_menu(move || s(&Navigator::close_menu));
    let s = step.clone();
    let weak = ui.as_weak();
    ui.on_back(move || match weak.upgrade() {
        Some(ui) if ui.get_sheet_open() => ui.invoke_sheet_close(),
        Some(ui) if ui.get_night_page().sheet => ui.invoke_night_sheet_close(),
        Some(ui) if ui.get_playlist_confirm().open => ui.invoke_playlist_replace_cancel(),
        _ => s(&Navigator::back),
    });
    let s = step.clone();
    ui.on_choose(move |page| s(&|n| n.choose(page)));
    let s = step.clone();
    ui.on_open(move |page| s(&|n| n.open(page)));
    let s = step.clone();
    ui.on_browse(move || s(&|n| n.open(Page::Browse)));
    ui.on_slide(move |page| step(&|n| n.slide(page)));
}

/// Makes `offer` now, then again until it is taken. `timer` holds the last one only.
pub(crate) fn offer_until_taken(timer: &Rc<slint::Timer>, offer: impl Fn() -> bool + 'static) {
    timer.stop();
    if offer() {
        return;
    }
    let weak = Rc::downgrade(timer);
    timer.start(slint::TimerMode::Repeated, OFFER_RETRY, move || {
        if offer()
            && let Some(timer) = weak.upgrade()
        {
            timer.stop();
        }
    });
}

/// Sends what the Now Playing keys ask to `sink`, built from what `model` last showed. `clock`
/// is the monotonic time `present` is given.
pub fn wire_commands(
    ui: &AppWindow,
    model: Rc<RefCell<Model>>,
    sink: Rc<dyn CommandSink>,
    clock: impl Fn() -> Duration + 'static,
) {
    about_screen::wire(ui, model.clone());
    let send_sink = sink.clone();
    let server_sink = server_screen::ServerSink::new(sink.clone());
    let alarm_model = model.clone();
    let clock = Rc::new(clock);
    let network_sink =
        network_screen::NetworkSink::new(ui, model.clone(), sink.clone(), clock.clone());
    let light_sink = light_screen::LightSink::new(model.clone(), sink.clone());
    let (now_clock, now_ui) = (clock.clone(), ui.as_weak());
    let show_now = Rc::new(move |model: &Model| {
        if let Some(ui) = now_ui.upgrade() {
            show_now(&ui, model, now_clock());
        }
    });
    let (shared, show) = (model.clone(), show_now.clone());
    let (page_ui, page_sink, page_clock) = (ui.as_weak(), sink.clone(), clock.clone());
    let (page_server, page_network) = (server_sink.clone(), network_sink.clone());
    let page_light = light_sink.clone();
    ui.on_page_changed(move || {
        let mut model = shared.borrow_mut();
        model.transport_dismissed();
        model.alarm_locked_dismissed();
        model.volume_failure_dismissed();
        model.row_close();
        model.delete_close();
        show(&model);
        let Some(ui) = page_ui.upgrade() else {
            return;
        };
        let at = page_clock();
        delete::show(&ui, &model, at);
        transition::leave(&ui, &mut model, at);
        if ui.get_page() != Page::NightPreview {
            model.preview_close();
        }
        if ui.get_page() != Page::AlarmVolume
            && let Some(command) = model.volume_leave()
            && page_sink.send(command).is_err()
        {
            model.volume_refused();
        }
        if ui.get_page() == Page::PlayerName {
            model.name_open();
        } else {
            model.name_leave();
        }
        if ui.get_page() == Page::PlaylistName {
            model.playlist_open();
        } else {
            model.playlist_leave();
        }
        if ui.get_page() != Page::Search {
            model.search_leave();
        }
        let asked = if ui.get_page() == Page::Server {
            model.server_open()
        } else {
            model.server_leave()
        };
        if let Some(command) = asked
            && !page_server.send(command)
        {
            model.server_refused();
        }
        if ui.get_page() == Page::Network {
            model.network_open(at);
        } else {
            model.network_leave();
        }
        if ui.get_page() == Page::Brightness {
            model.light_open();
        } else {
            model.light_leave();
        }
        if ui.get_page() == Page::Night {
            model.night_open();
        } else {
            model.night_leave();
        }
        keyboard_screen::show(&ui, &model, at);
        ui.set_brightness(model.brightness_view());
        ui.set_night_page(model.night_page_view());
        ui.set_settings(model.settings_view(at));
        show_volume(&ui, &model, at);
        drop(model);
        page_network.flush();
        page_light.flush();
    });
    let knob_sink = sink.clone();
    let knob_retry = Rc::new(slint::Timer::default());
    ui.on_take_knob(move |taken| {
        let sink = knob_sink.clone();
        // Dropped, it would leave the knob on a page that is gone.
        offer_until_taken(&knob_retry, move || {
            sink.send(UiCommand::TakeKnob(taken)).is_ok()
        });
    });
    let send_clock = clock.clone();
    let send_ui = ui.as_weak();
    let send = move |key: TransportKey| {
        // LMS performs one command at a time: a menu slow to come would hold this one back.
        if let Some(ui) = send_ui.upgrade() {
            ui.invoke_sheet_close();
        }
        let mut model = model.borrow_mut();
        let Some(command) = model.transport(key) else {
            return;
        };
        if send_sink.send(command).is_err() {
            model.transport_refused(send_clock());
        }
        // The banner comes and goes now, not at the next refresh.
        show_now(&model);
    };
    let s = send.clone();
    ui.on_toggle(move || s(TransportKey::Toggle));
    let s = send.clone();
    ui.on_previous(move || s(TransportKey::Previous));
    let s = send.clone();
    ui.on_next(move || s(TransportKey::Next));
    ui.on_seek(move |fraction| send(TransportKey::Seek(fraction)));
    let s = sink.clone();
    let weak = ui.as_weak();
    let toggle_model = alarm_model.clone();
    ui.on_alarm_toggle(move |index| {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let mut model = toggle_model.borrow_mut();
        let Some(command) = model.alarm_toggle(index) else {
            return;
        };
        if s.send(command).is_err() {
            model.alarm_refused();
        }
        // The switch moves now, not at the next refresh.
        if let (Some(ui), Some(row)) = (weak.upgrade(), model.alarm_row(index)) {
            ui.get_alarms().rows.set_row_data(index, row);
        }
    });
    wire_locked(ui, alarm_model.clone(), clock.clone());
    delete::wire(ui, alarm_model.clone(), sink.clone(), clock.clone());
    // A refused setting keeps the value shown, and the tap can be repeated.
    let (s, settings_model) = (sink.clone(), alarm_model.clone());
    ui.on_toggle_waveform(move || {
        let _ = s.send(settings_model.borrow().waveform_toggle());
    });
    let s = sink.clone();
    ui.on_choose_language(move |index| {
        let language = match index {
            0 => Language::English,
            _ => Language::French,
        };
        let _ = s.send(UiCommand::Setting(SettingChange::Language(language)));
    });
    let s = sink.clone();
    ui.on_choose_idle(move |row| {
        let delay = usize::try_from(row)
            .ok()
            .and_then(|i| IdleDelay::ALL.get(i));
        if let Some(delay) = delay {
            let _ = s.send(UiCommand::Setting(SettingChange::TurnOffWhenIdle(*delay)));
        }
    });
    let s = sink.clone();
    ui.on_choose_battery_level(move |row| {
        let level = match row {
            0 => BatteryLevel::Bar,
            _ => BatteryLevel::Percent,
        };
        let _ = s.send(UiCommand::Setting(SettingChange::BatteryLevel(level)));
    });
    let s = sink.clone();
    ui.on_choose_time_format(move |twelve| {
        let format = if twelve {
            TimeFormat::H12
        } else {
            TimeFormat::H24
        };
        let _ = s.send(UiCommand::Setting(SettingChange::TimeFormat(format)));
    });
    let s = sink.clone();
    ui.on_choose_date_format(move |row| {
        let format = usize::try_from(row)
            .ok()
            .and_then(|i| DateFormat::ALL.get(i));
        if let Some(format) = format {
            let _ = s.send(UiCommand::Setting(SettingChange::DateFormat(*format)));
        }
    });
    let (battery_model, weak) = (alarm_model.clone(), ui.as_weak());
    ui.on_close_battery_banner(move || {
        battery_model.borrow_mut().battery_banner_close();
        if let Some(ui) = weak.upgrade() {
            ui.set_battery_banner(Default::default());
        }
    });
    let (failed_model, weak) = (alarm_model.clone(), ui.as_weak());
    ui.on_close_track_error(move || {
        failed_model.borrow_mut().track_error_close();
        if let Some(ui) = weak.upgrade() {
            ui.set_track_error(Default::default());
        }
    });
    let s = sink.clone();
    ui.on_turn_off(move || {
        let _ = s.send(UiCommand::Standby(true));
    });
    let s = sink.clone();
    ui.on_choose_night_theme(move |tint| {
        let theme = NightTheme::from(tint);
        let _ = s.send(UiCommand::Setting(SettingChange::NightTheme(theme)));
    });
    let (preview_model, weak) = (alarm_model.clone(), ui.as_weak());
    ui.on_preview_night_theme(move |tint| {
        let mut model = preview_model.borrow_mut();
        model.preview_open(tint.into());
        if let Some(ui) = weak.upgrade() {
            show_preview(&ui, &model);
        }
    });
    let (preview_model, weak) = (alarm_model.clone(), ui.as_weak());
    ui.on_step_night_preview(move |steps| {
        let mut model = preview_model.borrow_mut();
        if model.preview_step(steps)
            && let Some(ui) = weak.upgrade()
        {
            show_preview(&ui, &model);
        }
    });
    // A lost touch only brings the night clock back sooner, or is repeated to wake it.
    let s = sink.clone();
    ui.on_touched(move || {
        let _ = s.send(UiCommand::Touched);
    });
    let s = sink.clone();
    ui.on_wake(move || {
        let _ = s.send(UiCommand::Touched);
    });
    keyboard_screen::wire(
        ui,
        alarm_model.clone(),
        server_sink.clone(),
        network_sink.clone(),
        clock.clone(),
    );
    network_screen::wire(ui, network_sink);
    light_screen::wire(ui, light_sink, clock.clone());
    night_screen::wire(ui, alarm_model.clone(), sink.clone());
    clock_screen::wire(ui, alarm_model.clone(), sink.clone());
    server_screen::wire(ui, alarm_model.clone(), server_sink, clock.clone());
    let retry_model = alarm_model.clone();
    wire_editor(ui, alarm_model, sink.clone(), clock);
    // While retrying, the session empties the queue at once: it is full only when the io
    // thread lags, and then the tap is lost and can be repeated.
    let s = sink.clone();
    ui.on_retry(move || {
        let command = if retry_model.borrow().server_missing() {
            UiCommand::Server(ServerCommand::Search)
        } else {
            UiCommand::Reconnect
        };
        let _ = s.send(command);
    });
    // The screen stays up until the alarm posts that it stopped ringing, so a refused key can
    // be tapped again.
    let s = sink.clone();
    ui.on_snooze(move || {
        let _ = s.send(UiCommand::Snooze);
    });
    ui.on_stop_alarm(move || {
        let _ = sink.send(UiCommand::StopAlarm);
    });
}

/// The alarm editor: opened from a row or from Add, a held ▲▼ key repeating on a timer of the
/// UI thread, OK sent to `sink`.
/// Why an alarm cannot be changed shows at once, and goes away without a refresh from the app.
fn wire_locked(
    ui: &AppWindow,
    model: Rc<RefCell<Model>>,
    clock: Rc<impl Fn() -> Duration + 'static>,
) {
    let weak = ui.as_weak();
    let show = Rc::new(move |model: &Model| {
        if let Some(ui) = weak.upgrade() {
            show_alarms(&ui, model, clock());
        }
        clock()
    });
    let timer = slint::Timer::default();
    ui.on_alarm_locked(move || {
        let at = show(&model.borrow());
        model.borrow_mut().alarm_locked(at);
        show(&model.borrow());
        let (model, show) = (model.clone(), show.clone());
        timer.start(
            slint::TimerMode::SingleShot,
            view::LOCKED_HIDE_AFTER,
            move || {
                show(&model.borrow());
            },
        );
    });
}

fn show_alarms(ui: &AppWindow, model: &Model, at: Duration) {
    let mut alarms = model.alarms_view(at);
    alarms.rows = kept_rows(ui.get_alarms().rows, alarms.rows);
    ui.set_alarms(alarms);
}

fn wire_editor(
    ui: &AppWindow,
    model: Rc<RefCell<Model>>,
    sink: Rc<dyn CommandSink>,
    clock: Rc<impl Fn() -> Duration + 'static>,
) {
    let weak = ui.as_weak();
    let shared = model.clone();
    let change = move |edit: &dyn Fn(&mut Model) -> bool| -> bool {
        let mut model = model.borrow_mut();
        let changed = edit(&mut model);
        if let (true, Some(ui)) = (changed, weak.upgrade()) {
            show_editor(&ui, &model, clock());
        }
        changed
    };
    let c = change.clone();
    ui.on_alarm_open(move |index| {
        c(&|m| usize::try_from(index).is_ok_and(|i| m.editor_open(i)));
    });
    let c = change.clone();
    ui.on_add_alarm(move || {
        c(&|m| {
            m.editor_new();
            true
        });
    });
    let c = change.clone();
    ui.on_editor_day(move |index| {
        c(&|m| {
            if let Ok(i) = usize::try_from(index) {
                m.editor_day(i);
            }
            true
        });
    });
    let c = change.clone();
    ui.on_editor_once(move || {
        c(&|m| {
            m.editor_once();
            true
        });
    });
    let held: Rc<RefCell<Option<Held>>> = Rc::default();
    let timer = Rc::new(slint::Timer::default());
    let (c, h, t) = (change.clone(), held.clone(), timer.clone());
    ui.on_editor_back(move || {
        h.take();
        t.stop();
        c(&|m| {
            m.editor_close();
            true
        });
    });
    let c = change.clone();
    ui.on_volume_open(move |for_alarm| {
        c(&|m| {
            if for_alarm {
                return m.volume_open_alarm();
            }
            m.volume_open_default();
            true
        });
    });
    let (c, h, t) = (change.clone(), held.clone(), timer.clone());
    ui.on_volume_back(move || {
        h.take();
        t.stop();
        c(&|m| {
            m.volume_close();
            true
        });
    });
    let c = change.clone();
    ui.on_volume_default(move || {
        c(&Model::volume_use_default);
    });
    let c = change.clone();
    ui.on_editor_ok(move || {
        c(&|m| {
            if let Some(command) = m.editor_ok()
                && sink.send(command).is_err()
            {
                m.editor_refused();
            }
            true
        });
    });
    let (h, t) = (held.clone(), timer.clone());
    ui.on_editor_release(move || {
        h.take();
        t.stop();
    });
    let weak_timer = Rc::downgrade(&timer);
    let press = Rc::new(move |key: Key, delta: i32| {
        held.take();
        timer.stop();
        if !change(&|m| key.step(m, delta)) {
            return;
        }
        let Some(owner) = key.owner(&shared.borrow()) else {
            return;
        };
        held.replace(Some(Held {
            repeat: Repeat::default(),
            owner,
        }));
        let (c, h, m, weak_timer) = (
            change.clone(),
            held.clone(),
            shared.clone(),
            weak_timer.clone(),
        );
        timer.start(slint::TimerMode::Repeated, REPEAT_TICK, move || {
            let Some((steps, owner)) = h
                .borrow_mut()
                .as_mut()
                .map(|held| (held.repeat.tick(), held.owner))
            else {
                return;
            };
            // The screen closed under the finger, an answer or Back, and may have reopened
            // since: the key no longer exists.
            if key.owner(&m.borrow()) != Some(owner) {
                h.take();
                if let Some(timer) = weak_timer.upgrade() {
                    timer.stop();
                }
                return;
            }
            if steps > 0 {
                c(&|m| (0..steps).all(|_| key.step(m, delta)));
            }
        });
    });
    let p = press.clone();
    ui.on_editor_press(move |field, delta| {
        let field = if field == 0 {
            Field::Hour
        } else {
            Field::Minute
        };
        p(Key::Time(field), delta);
    });
    let p = press.clone();
    ui.on_night_press(move |field, delta| {
        let field = if field == 0 {
            Field::Hour
        } else {
            Field::Minute
        };
        p(Key::Night(field), delta);
    });
    ui.on_volume_press(move |delta| press(Key::Volume, delta));
}

/// A key that repeats while it is held.
#[derive(Clone, Copy)]
enum Key {
    Time(Field),
    Night(Field),
    Volume,
}

impl Key {
    fn step(self, model: &mut Model, delta: i32) -> bool {
        match self {
            Self::Time(field) => model.editor_step(field, delta),
            Self::Night(field) => model.night_sheet_step(field, delta),
            Self::Volume => model.volume_step(delta * VOLUME_STEP),
        }
    }

    /// The opening of the screen that draws the key; None once it is closed.
    fn owner(self, model: &Model) -> Option<u64> {
        match self {
            Self::Time(_) => model.editor_generation(),
            Self::Night(_) => model.night_sheet_generation(),
            Self::Volume => model.volume_generation(),
        }
    }
}

/// A held key and the opening of the screen it belongs to.
struct Held {
    repeat: Repeat,
    owner: u64,
}

fn show_editor(ui: &AppWindow, model: &Model, at: Duration) {
    let mut fresh = model.editor_view(at);
    fresh.days = kept_rows(ui.get_editor().days, fresh.days);
    if !fresh.open {
        ui.set_picking(false);
    }
    ui.set_editor(fresh);
    // The editor opening closed the row moved aside.
    ui.set_alarm_swipe(model.swipe_view());
    ui.set_night_page(model.night_page_view());
    show_volume(ui, model, at);
}

/// A screen that follows the page shown.
trait PageScreen {
    const PAGE: Page;
    fn page_shown(&mut self, ui: &AppWindow, page: Page);
}

impl PageScreen for browse_screen::BrowseScreen {
    const PAGE: Page = Page::Browse;
    fn page_shown(&mut self, ui: &AppWindow, page: Page) {
        self.page_shown(ui, page);
    }
}

impl PageScreen for queue_screen::QueueScreen {
    const PAGE: Page = Page::Queue;
    fn page_shown(&mut self, ui: &AppWindow, page: Page) {
        self.page_shown(ui, page);
    }
}

type Tell = Box<dyn Fn(&AppWindow, Page)>;

fn follower<S: PageScreen + 'static>(screen: Rc<RefCell<S>>) -> (Page, Tell) {
    let tell = move |ui: &AppWindow, page| match screen.try_borrow_mut() {
        Ok(mut screen) => PageScreen::page_shown(&mut *screen, ui, page),
        Err(_) => tracing::debug!("page {page:?} shown while the {:?} screen is busy", S::PAGE),
    };
    (S::PAGE, Box::new(tell))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reader {
    Screens,
    Model,
    Both,
}

/// Who reads the answers of a lane. No catch-all: a new lane left out would lose its answers
/// without a word.
fn reader(lane: Lane) -> Reader {
    match lane {
        Lane::Browse
        | Lane::Pick
        | Lane::Queue
        | Lane::ItemMenu
        | Lane::ItemRun
        | Lane::Repeat
        | Lane::Shuffle
        | Lane::Durations => Reader::Screens,
        Lane::Transport | Lane::Alarms | Lane::AlarmDefault | Lane::PlayerName => Reader::Model,
        // The page of the name is in the model, the banner in the sheets.
        Lane::Playlist => Reader::Both,
    }
}

/// The screens fed by answers of their own lane.
pub struct Screens {
    browse: Rc<RefCell<browse_screen::BrowseScreen>>,
    queue: Rc<RefCell<queue_screen::QueueScreen>>,
    picker: Option<Rc<RefCell<browse_screen::BrowseScreen>>>,
    sheet: Option<Rc<RefCell<sheet_screen::SheetScreen>>>,
    modes: Option<Rc<RefCell<modes_screen::ModesScreen>>>,
}

impl Screens {
    /// "Pick a source", which is no page: it is opened from the alarm editor.
    pub fn with_picker(mut self, picker: Rc<RefCell<browse_screen::BrowseScreen>>) -> Self {
        self.picker = Some(picker);
        self
    }

    /// The menu of an item, over any page.
    pub fn with_sheet(mut self, sheet: Rc<RefCell<sheet_screen::SheetScreen>>) -> Self {
        self.sheet = Some(sheet);
        self
    }

    /// Repeat and shuffle, on Now Playing and on the queue: after `with_sheet`, whose banner
    /// they share.
    pub fn with_modes(mut self, modes: Rc<RefCell<modes_screen::ModesScreen>>) -> Self {
        self.modes = Some(modes);
        self
    }

    /// Hands an update to the screens and to the model, an answer only to those who read it, a
    /// press of the knob to the key it stands for.
    pub fn update(&self, ui: &AppWindow, model: &mut Model, update: UiUpdate, at: Duration) {
        if update == UiUpdate::PlayPause {
            // Not from here: the key borrows the model.
            let ui = ui.as_weak();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(ui) = ui.upgrade() {
                    ui.invoke_toggle();
                }
            });
            return;
        }
        let UiUpdate::Answer(answer) = &update else {
            self.apply(ui, &update);
            model.apply(&update, at);
            // After the model: the editor takes the new source from these alarms.
            if let (UiUpdate::Alarms(_), Some(picker)) = (&update, &self.picker) {
                picker.borrow_mut().alarm_plays(ui, model.editor_plays());
            }
            return;
        };
        let reader = reader(answer.ticket.lane);
        if reader != Reader::Screens {
            model.apply(&update, at);
        }
        if let UiUpdate::Answer(answer) = update
            && reader != Reader::Model
        {
            self.answer(ui, answer);
        }
    }

    pub fn answer(&self, ui: &AppWindow, answer: LmsAnswer) {
        let plays = |plays| if plays { Then::NowPlaying } else { Then::Stay };
        let then = match answer.ticket.lane {
            Lane::Browse => {
                self.queue.borrow_mut().answered_elsewhere(ui, &answer);
                let then = self.browse.borrow_mut().answer(ui, answer);
                let said = self.browse.borrow_mut().take_said();
                if let (Some(sheet), Some(said)) = (&self.sheet, said) {
                    sheet.borrow_mut().say(ui, &said);
                }
                self.tell_sheet(ui);
                then
            }
            Lane::Queue => {
                let then = plays(self.queue.borrow_mut().answer(ui, answer));
                self.tell_sheet(ui);
                then
            }
            Lane::Durations => {
                self.browse.borrow_mut().durations(ui, answer);
                Then::Stay
            }
            Lane::Pick => match &self.picker {
                Some(picker) => picker.borrow_mut().answer(ui, answer),
                None => Then::Stay,
            },
            Lane::ItemMenu | Lane::ItemRun => match &self.sheet {
                Some(sheet) => {
                    self.queue.borrow_mut().answered_elsewhere(ui, &answer);
                    let shown = self.browse.borrow().browse().shown_level();
                    let then = sheet.borrow_mut().answer(ui, &answer, shown);
                    self.tell_sheet(ui);
                    then
                }
                None => Then::Stay,
            },
            Lane::Repeat | Lane::Shuffle => {
                self.queue.borrow_mut().answered_elsewhere(ui, &answer);
                if let Some(modes) = &self.modes {
                    modes.borrow_mut().answer(&answer);
                }
                self.tell_sheet(ui);
                Then::Stay
            }
            Lane::Playlist => {
                // Said even once the page was left: the playlist is there.
                if let Some(sheet) = &self.sheet
                    && matches!(answer.result, Ok(LmsReply::QueueSaved(QueueSaved::Saved)))
                {
                    sheet.borrow_mut().saved(ui);
                }
                Then::Stay
            }
            Lane::Transport | Lane::Alarms | Lane::AlarmDefault | Lane::PlayerName => Then::Stay,
        };
        follow(ui, then, &self.browse);
    }

    pub fn apply(&self, ui: &AppWindow, update: &UiUpdate) {
        let moving = sheet_screen::moving(ui);
        // Before the pages: one that waits for a sheet closed here before its first frame would
        // never be told that it is gone.
        if let Some(sheet) = &self.sheet {
            sheet.borrow_mut().apply(ui, update);
        }
        self.browse.borrow_mut().apply(ui, update);
        if let Some(picker) = &self.picker {
            picker.borrow_mut().apply(ui, update);
        }
        self.queue.borrow_mut().apply(ui, update);
        if moving && !sheet_screen::moving(ui) {
            self.browse.borrow_mut().settle(ui);
            self.queue.borrow_mut().settle(ui);
        }
        if let Some(modes) = &self.modes {
            modes.borrow_mut().apply(ui, update);
        }
        self.tell_sheet(ui);
    }

    /// The sheet open on the queue and the playback modes follow what the queue learns,
    /// whatever taught it.
    fn tell_sheet(&self, ui: &AppWindow) {
        let Some(sheet) = &self.sheet else {
            return;
        };
        let (change, plays_next, item, total) = {
            let mut queue = self.queue.borrow_mut();
            let (change, plays_next) = (queue.take_news(), queue.take_plays_next());
            (change, plays_next, queue.held_item(), queue.total())
        };
        let gone = {
            let sheet = sheet.borrow();
            (change == Some(queue::HeldChange::Lost) && sheet.on_row())
                || (total == 0 && sheet.on_queue())
        };
        if gone {
            ui.invoke_sheet_close();
        }
        let mut open = sheet.borrow_mut();
        if plays_next {
            open.plays_next(ui);
        }
        let (busy, spot) = {
            let queue = self.queue.borrow();
            (queue.takes_no_act(open.on_row()), queue.spot())
        };
        open.set_busy(ui, busy);
        if let Some(change) = change {
            open.queue_changed(ui, change, item, spot);
        }
        open.queue_counted(ui, total);
        drop(open);
        if let Some(modes) = &self.modes {
            modes_screen::tell(ui, modes, &self.queue, sheet);
        }
    }

    pub fn set_server(&self, ui: &AppWindow, detail: String) {
        self.browse.borrow_mut().set_server(ui, detail.clone());
        if let Some(picker) = &self.picker {
            picker.borrow_mut().set_server(ui, detail.clone());
        }
        if let Some(sheet) = &self.sheet {
            sheet.borrow_mut().set_server(ui, detail.clone());
        }
        self.queue.borrow_mut().set_server(ui, detail);
        // The queue also learns from a scroll and from its own timer.
        self.tell_sheet(ui);
    }

    /// Each tick, `today` counted in days like those of the past searches.
    pub fn set_today(&self, ui: &AppWindow, today: i64) {
        self.browse.borrow_mut().set_today(ui, today);
    }

    pub fn thumbs(&self, ui: &AppWindow, arrived: Vec<Arrived>) {
        self.browse.borrow_mut().thumbs(ui, arrived.clone());
        if let Some(picker) = &self.picker {
            picker.borrow_mut().thumbs(ui, arrived.clone());
        }
        self.queue.borrow_mut().thumbs(ui, arrived);
    }
}

/// Goes where an answer leads. No screen may be borrowed: the page that changes tells them.
fn follow(ui: &AppWindow, then: Then, browse: &RefCell<browse_screen::BrowseScreen>) {
    match then {
        Then::Stay => {}
        Then::NowPlaying => ui.invoke_choose(Page::NowPlaying),
        Then::Back => {
            // Back closes a sheet first.
            ui.invoke_sheet_close();
            ui.invoke_back();
        }
        Then::Reread => browse.borrow_mut().reread(ui),
    }
}

/// Tells each screen that follows the page shown which one it is.
pub fn wire_pages(
    ui: &AppWindow,
    browse: Rc<RefCell<browse_screen::BrowseScreen>>,
    queue: Rc<RefCell<queue_screen::QueueScreen>>,
) -> Screens {
    let (weak, edited) = (ui.as_weak(), queue.clone());
    browse.borrow_mut().on_edited(move |edit| {
        if let Some(ui) = weak.upgrade() {
            let mut queue = edited.borrow_mut();
            match edit {
                browse::Edit::Change(ticket) => queue.changed_elsewhere(&ui, ticket),
                browse::Edit::ShuffledLoad(ticket) => queue.loaded_shuffled(&ui, ticket),
            }
        }
    });
    // Queue after Browse: under Now Playing both are left, and Queue wants its covers then.
    follow_pages(ui, vec![follower(browse.clone()), follower(queue.clone())]);
    Screens {
        browse,
        queue,
        picker: None,
        sheet: None,
        modes: None,
    }
}

fn follow_pages(ui: &AppWindow, screens: Vec<(Page, Tell)>) {
    let weak = ui.as_weak();
    // Reached from an answer inside the tick, which holds the `Model`: it must not borrow it.
    ui.on_page_shown(move |page| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        // The screen entered comes last: one left drops the covers it wanted from the shared
        // thumbnail path, which would otherwise drop those of the screen entered.
        let (entered, left): (Vec<_>, Vec<_>) = screens.iter().partition(|(own, _)| *own == page);
        for (_, tell) in left.into_iter().chain(entered) {
            tell(&ui, page);
        }
    });
}

/// The decoded cover of the current track, sized for the screen, and its backdrop.
pub type CoverSet = art::Derived;

/// The sizes a cover is prepared at for a window of `width`×`height` at the current scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoverSides {
    pub cover: u32,
    pub card: u32,
    /// The one of the menu.
    pub tile: u32,
    /// Side of the square backdrop.
    pub viewport: u32,
}

pub fn cover_sizes(ui: &AppWindow, width: u32, height: u32) -> CoverSides {
    let theme = ui.global::<Theme>();
    let px = |l: f32| l.round().max(1.0) as u32;
    CoverSides {
        cover: px(if ui.get_wide() {
            theme.get_pl_wide_cover()
        } else if theme.get_strip() {
            theme.get_pl_strip_cover()
        } else {
            theme.get_pl_cover()
        }),
        card: px(if theme.get_strip() {
            theme.get_cs_cover()
        } else {
            theme.get_card_cover()
        }),
        tile: px(theme.get_mn_cover()),
        viewport: scale::viewport_side(width, height),
    }
}

/// A cover ready to show. The buffers are shared: handing them to the window copies nothing.
#[derive(Clone)]
pub struct CoverPixels {
    pub cover: SharedPixelBuffer<Rgb8Pixel>,
    pub card: SharedPixelBuffer<Rgb8Pixel>,
    pub tile: SharedPixelBuffer<Rgb8Pixel>,
    pub backdrop: SharedPixelBuffer<Rgb8Pixel>,
    /// See [`CoverPixels::over`]; without it, the backdrop changes in one frame.
    pub blend: Option<transition::Blend>,
    /// Which cover it is; `None` stands for the one of the current track.
    pub of: Option<CoverRef>,
}

impl From<&CoverSet> for CoverPixels {
    fn from(set: &CoverSet) -> Self {
        let buffer = |img: &art::RgbImage| {
            SharedPixelBuffer::clone_from_slice(&img.pixels, img.width, img.height)
        };
        Self {
            cover: buffer(&set.cover),
            card: buffer(&set.card),
            tile: buffer(&set.tile),
            backdrop: buffer(&set.backdrop),
            blend: None,
            of: None,
        }
    }
}

pub fn set_cover(ui: &AppWindow, covers: Option<&CoverSet>) {
    set_cover_pixels(ui, covers.map(CoverPixels::from).as_ref());
}

pub fn set_cover_pixels(ui: &AppWindow, covers: Option<&CoverPixels>) {
    match covers {
        Some(c) => {
            ui.set_cover(Image::from_rgb8(c.cover.clone()));
            ui.set_clock_cover(Image::from_rgb8(c.card.clone()));
            ui.set_menu_cover(Image::from_rgb8(c.tile.clone()));
            ui.set_backdrop(Image::from_rgb8(c.backdrop.clone()));
            ui.set_has_backdrop(true);
        }
        None => {
            ui.set_cover(Image::default());
            ui.set_clock_cover(Image::default());
            ui.set_menu_cover(Image::default());
            ui.set_backdrop(Image::default());
            ui.set_has_backdrop(false);
        }
    }
}

/// The window writes into the rows it holds: given the scene's own, the next size would show
/// the model's rows instead.
fn copied_rows<T: Clone + 'static>(rows: &ModelRc<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows.iter().collect::<Vec<_>>()))
}

/// A scene's screens are new but a page already shown keeps its scroll: drop the page, so
/// that the scene's one starts at the top. The pointer event makes Slint apply the change.
fn discard_page(ui: &AppWindow) {
    use slint::ComponentHandle;
    ui.set_page(Page::Clock);
    ui.set_keyboard(KeyboardData::default());
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved {
            position: slint::LogicalPosition::default(),
        });
}

/// Puts a simulated scene on the window, sized for `width`×`height`. An error when the screens
/// did not reach the state the scene is named after.
pub fn show_scene(
    ui: &AppWindow,
    scene: &scenes::Scene,
    width: u32,
    height: u32,
) -> Result<(), String> {
    use slint::ComponentHandle;
    let screen = ScreenInfo {
        width_px: width,
        height_px: height,
        diagonal_mm: None,
    };
    set_screen(ui, screen, None);
    // The bars of the waveform and the ends of the lists follow the size of the window.
    ui.window()
        .set_size(slint::PhysicalSize::new(width, height));
    discard_page(ui);
    ui.invoke_end_power();
    // No list is shown under a sheet that moves, the one left by the scene before included.
    ui.set_sheet_open(false);
    if ui.get_sheet_rise() > 0.0 {
        render::advance_clock(Duration::from_secs(1));
    }
    let sides = cover_sizes(ui, width, height);
    set_cover_pixels(ui, scene.art.and_then(|a| a.covers(sides)).as_ref());
    present(ui, &scene.model, &scene.wall, scene.at);
    scenes::modes::rest(ui, &scene.model);
    if let Some(midway) = scene.midway {
        midway.show(ui, scene, sides);
    }
    if let Some((title, subtitle)) = scene.now_banner {
        let mut now = ui.get_now();
        now.error_title = title.into();
        now.error_sub = subtitle.into();
        ui.set_now(now);
    }
    if let Some([title, sub, action]) = scene.now_state {
        let mut now = ui.get_now();
        now.state_title = title.into();
        now.state_sub = sub.into();
        now.state_action = action.into();
        ui.set_now(now);
    }
    if let Some((menu, [queue, alarms])) = &scene.menu_text {
        ui.set_menu(menu.clone());
        ui.set_menu_queue_sub((*queue).into());
        ui.set_menu_alarms_sub((*alarms).into());
    }
    if let Some(ring) = &scene.ring_text {
        ui.set_ring(ring.clone());
    }
    if let Some(alarms) = &scene.alarms_text {
        ui.set_alarms(AlarmsData {
            rows: copied_rows(&alarms.rows),
            ..alarms.clone()
        });
    }
    if let Some(editor) = &scene.editor_text {
        ui.set_editor(EditorData {
            days: copied_rows(&editor.days),
            ..editor.clone()
        });
    }
    if let Some(confirm) = &scene.confirm_text {
        ui.set_confirm(confirm.clone());
    }
    if let Some(settings) = &scene.settings_text {
        ui.set_settings(settings.clone());
    }
    if let Some(night_theme) = &scene.night_theme_text {
        ui.set_night_theme(night_theme.clone());
    }
    if let Some(preview) = &scene.night_preview_text {
        ui.set_night_preview(preview.clone());
    }
    if let Some(language) = &scene.language_text {
        ui.set_language(language.clone());
    }
    if let Some(idle) = &scene.idle_text {
        ui.set_idle(idle.clone());
    }
    if let Some(volume) = &scene.volume_text {
        ui.set_alarm_volume(volume.clone());
    }
    if let Some(brightness) = &scene.brightness_text {
        ui.set_brightness(brightness.clone());
    }
    if let Some(night) = &scene.night_page_text {
        ui.set_night_page(night.clone());
    }
    if let Some(keyboard) = &scene.keyboard {
        keyboard.apply(ui, scene.model.lang());
    }
    if let Some(name) = &scene.name_text {
        ui.set_player_name(name.clone());
    }
    if let Some(server) = &scene.server_text {
        ui.set_server(ServerData {
            rows: copied_rows(&server.rows),
            ..server.clone()
        });
    }
    if let Some(network) = &scene.network_text {
        ui.set_network(NetworkData {
            rows: copied_rows(&network.rows),
            ..network.clone()
        });
    }
    if let Some(clock) = &scene.clock_text {
        ui.set_clock(clock.clone());
    }
    if let Some(date_time) = &scene.date_time_text {
        ui.set_date_time(date_time.clone());
    }
    wire_navigation(ui, Navigator::at(scene.page, scene.menu));
    ui.set_settings_scroll(0.0);
    ui.set_licences_scroll(0.0);
    ui.set_licence_scroll(0.0);
    scenes::date_time::show(ui, &scene.model);
    if scene.settings_end {
        scenes::scroll_to_end(ui, 0.5);
    }
    if let Some(about) = scene.about {
        scenes::about::show(ui, about, &scene.model);
    }
    if let Some(browse) = scene.browse {
        scenes::browse::show(ui, browse);
    }
    if let Some(search) = scene.search {
        scenes::search::show(ui, search);
    }
    ui.set_picking(false);
    if let Some(pick) = scene.pick {
        scenes::pick::show(ui, pick);
    }
    ui.set_toast(ToastData::default());
    // The banner of the scene before would still be fading.
    if ui.get_toast_shade() > 0.0 {
        render::advance_clock(Duration::from_secs(1));
    }
    ui.set_queue_confirm(ConfirmData::default());
    ui.set_playlist_confirm(scene.model.playlist_confirm());
    if let Some(queue) = scene.queue {
        scenes::queue::show(ui, queue, &scene.model).map_err(|e| format!("{}: {e}", scene.name))?;
    }
    if let Some(sheet) = scene.sheet {
        scenes::sheet::show(ui, sheet, &scene.model);
    }
    if let Some(opened) = scene.opened {
        scenes::opened::show(ui, opened, &scene.model);
    }
    if let Some(modes) = scene.modes {
        scenes::modes::show(ui, modes, &scene.model).map_err(|e| format!("{}: {e}", scene.name))?;
    }
    if let Some(scenes::transition::Midway::Slide(to)) = scene.midway {
        ui.invoke_open(to);
    }
    // Read here so that their animations start before a capture moves the clock.
    ui.get_sheet_rise();
    ui.get_toast_shade();
    if let Some(keyboard) = &scene.keyboard {
        keyboard.press(ui);
    }
    Ok(())
}

/// Shows a simulated scene and renders it: at rest, or early in the slide it is named after.
pub fn capture_scene(
    ui: &AppWindow,
    scene: &scenes::Scene,
    width: u32,
    height: u32,
) -> Result<Capture, String> {
    use slint::ComponentHandle;
    show_scene(ui, scene, width, height)?;
    let captured = if let Some(finger) = scene.finger {
        capture_pressed(ui, finger, width, height)
    } else if ui.get_sliding() {
        let slide = ui.global::<Theme>().get_slide_time();
        let part = Duration::from_millis(u64::try_from(slide / 3).unwrap_or(0));
        render::render_after(ui, width, height, part)
    } else {
        render_capture(ui, width, height)
    };
    captured.map_err(|e| format!("{}: {e}", scene.name))
}

/// Renders the screen under `finger`, once what it animates on appearing is over.
fn capture_pressed(
    ui: &AppWindow,
    finger: scenes::pressed::Finger,
    width: u32,
    height: u32,
) -> Result<Capture, render::CaptureError> {
    use slint::ComponentHandle;
    use slint::platform::{PointerEventButton, WindowEvent};
    let settle = Duration::from_millis(500);
    render::render_after(ui, width, height, settle)?;
    render::render_after(ui, width, height, settle)?;
    // Stopped: what a hold fills shows, and no hold ever ends.
    hold::wire_hold(ui, Rc::new(|| Duration::ZERO));
    let (x, y) = finger.on(width, height);
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    let press = || {
        let event = WindowEvent::PointerPressed { position, button };
        ui.window().dispatch_event(event);
    };
    let release = || {
        let event = WindowEvent::PointerReleased { position, button };
        ui.window().dispatch_event(event);
    };
    if finger.again {
        press();
        release();
        render::render_after(ui, width, height, settle)?;
    }
    press();
    if finger.lifted {
        release();
    }
    // A page or a list holds the press back, and what it animates starts when it is first drawn.
    render::render_after(ui, width, height, hold::DELIVERY)?;
    render::render_after(ui, width, height, Duration::ZERO)?;
    let by = if finger.lifted {
        settle
    } else {
        finger.since.saturating_sub(hold::DELIVERY)
    };
    let captured = render::render_after(ui, width, height, by);
    ui.window().dispatch_event(WindowEvent::PointerExited);
    // The window serves the next capture: the key a touch showed must be gone by then.
    let asked = ui.global::<Theme>().get_sn_ask_time().unsigned_abs();
    render::advance_clock(Duration::ZERO);
    render::advance_clock(Duration::from_millis(asked) + settle);
    captured
}

#[cfg(test)]
mod tests {
    mod night;
    mod press;

    use melosik_core::AmbientView;

    use super::*;

    mod about;
    mod banner;
    mod battery;
    mod brightness;
    mod date_time;
    pub(crate) mod delete;
    mod flick;
    mod formats;
    mod hold;
    mod keyboard;
    mod keyboard_press;
    mod keyboard_slide;
    mod knob_press;
    mod menu;
    mod network;
    mod night_page;
    mod off;
    mod pick;
    mod pixels;
    mod playlist;
    mod power;
    mod preview;
    mod server;
    mod settings;
    mod slide;
    mod snooze;
    mod spinner;
    mod strip;
    mod track_error;
    mod volume;
    mod wheel;
    pub(crate) mod wide;
    mod wide_editor;
    mod wide_keyboard;
    mod wide_lists;
    mod wide_menu;
    mod wide_settings;

    use settings::{Setting, choice_row, settings_row, settings_row_as_is};

    use scenes::{SIZES, WIDE_SIZES};

    fn every_size() -> Vec<(u32, u32)> {
        SIZES.into_iter().chain(WIDE_SIZES).collect()
    }

    /// For what a strip lays out in its own way: a low window that stays a centered square
    /// takes its place.
    fn squares() -> [(u32, u32); SIZES.len()] {
        SIZES.map(|(w, h)| match layout_for(w, h) {
            Layout::Strip => (1000, 400),
            _ => (w, h),
        })
    }

    fn squares_and_wide() -> Vec<(u32, u32)> {
        squares().into_iter().chain(WIDE_SIZES).collect()
    }

    #[test]
    fn an_answer_goes_to_those_who_read_its_lane() {
        let readers = [
            (Lane::Transport, Reader::Model),
            (Lane::Browse, Reader::Screens),
            (Lane::Queue, Reader::Screens),
            (Lane::Alarms, Reader::Model),
            (Lane::AlarmDefault, Reader::Model),
            (Lane::Pick, Reader::Screens),
            (Lane::PlayerName, Reader::Model),
            (Lane::ItemMenu, Reader::Screens),
            (Lane::ItemRun, Reader::Screens),
            (Lane::Repeat, Reader::Screens),
            (Lane::Shuffle, Reader::Screens),
            (Lane::Durations, Reader::Screens),
            (Lane::Playlist, Reader::Both),
        ];
        for (lane, expected) in readers {
            assert_eq!(reader(lane), expected, "{lane:?}");
        }
    }

    fn luma(p: slint::Rgb8Pixel) -> u32 {
        u32::from(p.r) + u32::from(p.g) + u32::from(p.b)
    }

    #[test]
    fn a_scene_keeps_its_own_rows_from_one_size_to_the_next() {
        let ui = offscreen_window().unwrap();
        for name in [
            "alarms-network-down-long",
            "alarms-absent-30",
            "alarm-edit-30",
        ] {
            let scene = scene_named(name);
            let shown = |w, h| {
                show_scene(&ui, &scene, w, h).unwrap();
                let labels: Vec<_> = ui.get_alarms().rows.iter().map(|r| r.label).collect();
                let days: Vec<_> = ui.get_editor().days.iter().map(|d| d.name).collect();
                (labels, days)
            };
            assert_eq!(shown(720, 720), shown(480, 480), "{name}");
        }
    }

    /// What is beside the square of a question, on a wide screen; `None` without one, whatever
    /// else is shown filling the screen.
    fn beside_the_question(ui: &AppWindow) -> Option<u32> {
        if !ui.get_queue_confirm().open && !ui.get_playlist_confirm().open {
            return None;
        }
        let ground = ui.global::<Theme>().get_card_solid().to_argb_u8();
        let ground = slint::Rgb8Pixel::new(ground.red, ground.green, ground.blue);
        Some(luma(ground))
    }

    /// Every scene drawn on the screen `size` renders there; the square is centered, with
    /// nothing around it. `part`: which quarter of the scenes.
    fn every_scene_renders(size: usize, part: usize) {
        let (w, h) = every_size()[size];
        let ui = offscreen_window().unwrap();
        for scene in scenes::all().iter().skip(part).step_by(4) {
            if !scene.sizes().contains(&(w, h)) {
                continue;
            }
            let cap = capture_scene(&ui, scene, w, h).unwrap();
            assert_eq!(cap.pixels.len(), (w * h) as usize);
            let side = w.min(h);
            let (x0, y0) = ((w - side) / 2, (h - side) / 2);
            // The preview is the night clock, black around it.
            let night =
                !ui.get_ringing() && (ui.get_asleep() || ui.get_page() == Page::NightPreview);
            let least = (side * side / if night { 100 } else { 4 }) as usize;
            let beside = if ui.global::<Theme>().get_strip() {
                None
            } else if ui.get_wide() {
                beside_the_question(&ui)
            } else {
                Some(0)
            };
            if let Some(expected) = beside.filter(|_| x0 > 0) {
                for x in [x0 / 2, w - 1 - x0 / 2] {
                    let found = luma(cap.pixel(x, h / 2));
                    assert_eq!(found, expected, "{} {w}x{h}", scene.name);
                }
            }
            if y0 > 0 {
                assert_eq!(luma(cap.pixel(w / 2, y0 / 2)), 0, "{} {w}x{h}", scene.name);
            }
            let black = slint::Rgb8Pixel::default();
            let mut lit = cap.pixels.iter().filter(|p| **p != black);
            assert!(lit.nth(least).is_some(), "{} {w}x{h}", scene.name);
        }
    }

    /// One test per size and quarter of the scenes.
    macro_rules! every_scene_renders {
        ($($name:ident: $size:literal),* $(,)?) => {
            $(mod $name {
                #[test]
                fn part_1() {
                    super::every_scene_renders($size, 0);
                }

                #[test]
                fn part_2() {
                    super::every_scene_renders($size, 1);
                }

                #[test]
                fn part_3() {
                    super::every_scene_renders($size, 2);
                }

                #[test]
                fn part_4() {
                    super::every_scene_renders($size, 3);
                }
            })*

            #[test]
            fn every_scene_renders_at_every_size() {
                assert!([$($size),*].into_iter().eq(0..every_size().len()));
            }
        };
    }

    every_scene_renders! {
        every_scene_at_720x720: 0,
        every_scene_at_480x480: 1,
        every_scene_at_1080x1080: 2,
        every_scene_at_1280x400: 3,
        every_scene_at_800x480: 4,
        every_scene_at_1280x720: 5,
        every_scene_at_1024x600: 6,
        every_scene_at_1280x800: 7,
    }

    #[test]
    fn screen_sets_the_theme_scale() {
        let ui = offscreen_window().unwrap();
        let screen = ScreenInfo {
            width_px: 1080,
            height_px: 1080,
            diagonal_mm: None,
        };
        assert_eq!(set_screen(&ui, screen, None), (Layout::Square, 1.5));
        assert_eq!(ui.global::<Theme>().get_scale(), 1.5);
        assert_eq!(set_screen(&ui, screen, Some(2.0)).1, 2.0);
    }

    #[test]
    fn covers_are_sized_for_the_scale() {
        let ui = offscreen_window().unwrap();
        ui.global::<Theme>().set_scale(1.5);
        let sides = cover_sizes(&ui, 1280, 1080);
        let expected = CoverSides {
            cover: 450,
            card: 180,
            tile: 240,
            viewport: 1080,
        };
        assert_eq!(sides, expected);
        let set = art::derive(&scenes::Art::Dark.render(64), sides).unwrap();
        assert_eq!(set.backdrop.width, 1080);
        assert_eq!(scenes::Art::Light.render(0).width, 1);
    }

    /// As it is drawn: a cover of any other side would be scaled at each frame.
    #[test]
    fn the_cover_follows_the_shape_of_the_window() {
        let ui = offscreen_window().unwrap();
        for ((w, h), cover) in [
            ((720, 720), 300),
            ((1280, 720), 592),
            ((1024, 600), 493),
            ((1280, 400), 368),
            ((800, 480), 395),
            ((1280, 800), 658),
            ((720, 720), 300),
        ] {
            let screen = ScreenInfo {
                width_px: w,
                height_px: h,
                diagonal_mm: None,
            };
            set_screen(&ui, screen, None);
            assert_eq!(cover_sizes(&ui, w, h).cover, cover, "{w}x{h}");
        }
    }

    #[test]
    fn the_cover_of_the_menu_has_the_side_it_is_drawn_at() {
        let ui = offscreen_window().unwrap();
        for (width_px, height_px, tile) in [
            (720, 720, 160),
            (1280, 720, 160),
            (1024, 600, 133),
            (800, 480, 107),
            (1280, 800, 178),
        ] {
            let screen = ScreenInfo {
                width_px,
                height_px,
                diagonal_mm: None,
            };
            set_screen(&ui, screen, None);
            let asked = cover_sizes(&ui, width_px, height_px).tile;
            assert_eq!(asked, tile, "{width_px}x{height_px}");
            let drawn = ui.global::<Theme>().get_mn_cover();
            assert!((drawn - asked as f32).abs() < 0.5, "{drawn} {asked}");
        }
    }

    /// The page slides: the playing screen and the clock do not draw the same pixels.
    #[test]
    fn pages_differ() {
        let ui = offscreen_window().unwrap();
        let all = scenes::all();
        let day = all.iter().find(|s| s.name == "clock-day").unwrap();
        show_scene(&ui, day, 720, 720).unwrap();
        let clock = render_capture(&ui, 720, 720).unwrap().pixels;
        ui.set_page(Page::NowPlaying);
        let now = render_capture(&ui, 720, 720).unwrap().pixels;
        assert_ne!(clock, now);
        set_cover(&ui, None);
        assert!(!ui.get_has_backdrop());
    }

    /// Taps on previous and play/pause; counts what reached the app.
    fn taps_through(name: &str) -> u32 {
        use slint::platform::{PointerEventButton, WindowEvent};
        use std::{cell::Cell, rc::Rc};
        let ui = offscreen_window().unwrap();
        let scene = scenes::all().into_iter().find(|s| s.name == name).unwrap();
        show_scene(&ui, &scene, 720, 720).unwrap();
        render_capture(&ui, 720, 720).unwrap();
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        ui.on_toggle(move || h.set(h.get() + 1));
        let h = hits.clone();
        ui.on_previous(move || h.set(h.get() + 1));
        // Centers of the previous and play/pause controls at scale 1.
        for (x, y) in [(212.0, 620.0), (360.0, 620.0)] {
            let position = slint::LogicalPosition::new(x, y);
            let button = PointerEventButton::Left;
            ui.window()
                .dispatch_event(WindowEvent::PointerPressed { position, button });
            ui.window()
                .dispatch_event(WindowEvent::PointerReleased { position, button });
        }
        hits.get()
    }

    #[test]
    fn an_error_banner_swallows_touches_and_the_volume_banner_does_not() {
        assert_eq!(taps_through("now-playing"), 2);
        assert_eq!(taps_through("now-network-down"), 0);
        assert_eq!(taps_through("now-playing-volume"), 2);
    }

    fn capture_of(ui: &AppWindow, name: &str) -> Vec<slint::Rgb8Pixel> {
        let scene = scenes::all().into_iter().find(|s| s.name == name).unwrap();
        show_scene(ui, &scene, 720, 720).unwrap();
        render_capture(ui, 720, 720).unwrap().pixels
    }

    #[test]
    fn a_scene_starts_at_the_top_whatever_was_shown_before() {
        let ui = offscreen_window().unwrap();
        let alone = capture_of(&ui, "queue-play-refused");
        capture_of(&ui, "queue-network-down-end");
        assert!(capture_of(&ui, "queue-play-refused") == alone);
    }

    #[test]
    fn a_scene_keeps_its_pill_when_the_wait_of_the_one_before_ends() {
        let ui = offscreen_window().unwrap();
        capture_of(&ui, "now-modes-waiting");
        capture_of(&ui, "now-modes-far");
        crate::render::advance_clock(Duration::from_secs(60));
        assert_eq!(ui.get_pill().text, "1234/1500");
        assert!(!ui.get_repeat_mode().dim && !ui.get_shuffle_mode().dim);
    }

    #[test]
    fn the_volume_banner_shows_on_every_page_and_over_the_menu() {
        let ui = offscreen_window().unwrap();
        assert_ne!(
            capture_of(&ui, "clock-day"),
            capture_of(&ui, "clock-volume")
        );
        assert_ne!(capture_of(&ui, "menu"), capture_of(&ui, "menu-volume"));
    }

    #[test]
    fn the_menu_title_follows_the_language() {
        let ui = offscreen_window().unwrap();
        capture_of(&ui, "menu-fr");
        assert_eq!(ui.get_menu().title, text::Lang::Fr.label(text::Label::Menu));
        assert_eq!(ui.get_menu().clock, "Horloge");
        assert!(ui.get_menu_open());
    }

    fn tap(ui: &AppWindow, x: f32, y: f32) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let position = slint::LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        ui.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        ui.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
    }

    #[test]
    fn header_menu_opens_and_back_returns_to_the_page() {
        let ui = offscreen_window().unwrap();
        let scene = scenes::all()
            .into_iter()
            .find(|s| s.name == "now-playing")
            .unwrap();
        show_scene(&ui, &scene, 720, 720).unwrap();
        let toggles = std::rc::Rc::new(std::cell::Cell::new(0));
        let t = toggles.clone();
        ui.on_toggle(move || t.set(t.get() + 1));
        // Renders between taps so the menu items exist before they are hit.
        let tap_at = |x: f32, y: f32| {
            render_capture(&ui, 720, 720).unwrap();
            tap(&ui, x, y);
        };
        tap_at(60.0, 44.0);
        assert!(ui.get_menu_open());
        // The Settings tile lies over play/pause.
        tap_at(380.0, 620.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::Settings);
        assert_eq!(toggles.get(), 0, "the page under the menu took a tap");
        tap_at(60.0, 44.0);
        assert!(ui.get_menu_open(), "back leads to the menu it came from");
        assert_eq!(ui.get_page(), Page::NowPlaying);
        tap_at(660.0, 44.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::NowPlaying);
        tap_at(660.0, 44.0);
        assert_eq!(ui.get_page(), Page::Queue);
        assert!(
            ui.get_page_over(),
            "opened over Now Playing, the header has back"
        );
        tap_at(60.0, 44.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::NowPlaying);

        tap_at(60.0, 44.0);
        tap_at(184.0, 242.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::Clock);
        tap_at(60.0, 44.0);
        assert!(ui.get_menu_open(), "the clock opens the menu too");
        tap_at(536.0, 246.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::NowPlaying);

        tap_at(60.0, 44.0);
        ui.invoke_back();
        ui.invoke_end_slide();
        assert!(!ui.get_menu_open());
        ui.invoke_back();
        ui.invoke_end_slide();
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::NowPlaying);

        tap_at(60.0, 44.0);
        tap_at(184.0, 632.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::Alarms);
        // The Alarms header has back where the others have the menu.
        tap_at(60.0, 44.0);
        assert!(ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::NowPlaying);
        tap_at(184.0, 472.0);
        assert_eq!(ui.get_page(), Page::Queue);
        assert!(
            !ui.get_page_over(),
            "chosen from the menu, the header has the menu key"
        );
        tap_at(60.0, 44.0);
        assert!(ui.get_menu_open());
        tap_at(536.0, 472.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::Browse);
    }

    /// A title at weight 600 in a script no subset carries still lights pixels: it is not
    /// drawn from a subset with blank glyphs.
    #[test]
    fn a_bold_title_outside_the_subsets_lights_pixels() {
        let ui = offscreen_window().unwrap();
        let titled = capture_of(&ui, "now-playing-cyrillic");
        let mut track = ui.get_track();
        track.title = "".into();
        ui.set_track(track);
        let untitled = render_capture(&ui, 720, 720).unwrap().pixels;
        assert_ne!(titled, untitled);
    }

    fn scene_named(name: &str) -> scenes::Scene {
        scenes::all().into_iter().find(|s| s.name == name).unwrap()
    }

    /// A drag of the list moves its rows and leaves the header and the button in place.
    #[test]
    fn the_alarm_list_scrolls_past_the_visible_rows_with_the_button_in_place() {
        use slint::platform::{PointerEventButton, WindowEvent};
        let ui = offscreen_window().unwrap();
        let shown = capture_of(&ui, "alarms-six");
        let at = |y: f32| slint::LogicalPosition::new(400.0, y);
        let button = PointerEventButton::Left;
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: at(560.0),
            button,
        });
        for step in 1..=10_u8 {
            let y = 560.0 - 400.0 * f32::from(step) / 10.0;
            ui.window()
                .dispatch_event(WindowEvent::PointerMoved { position: at(y) });
        }
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: at(160.0),
            button,
        });
        let scrolled = render_capture(&ui, 720, 720).unwrap().pixels;
        let band = |pixels: &[slint::Rgb8Pixel], from: usize, to: usize| {
            pixels[from * 720..to * 720].to_vec()
        };
        assert_eq!(ui.get_page(), Page::Alarms, "the drag slid the page");
        assert_ne!(band(&shown, 100, 588), band(&scrolled, 100, 588));
        assert_eq!(band(&shown, 0, 100), band(&scrolled, 0, 100));
        assert_eq!(band(&shown, 588, 720), band(&scrolled, 588, 720));
    }

    /// Centers, at scale 1, of the switch of the first row, of its label, and of the button.
    const SWITCH: (f32, f32) = (636.0, 160.0);
    const ROW: (f32, f32) = (400.0, 160.0);
    const ADD: (f32, f32) = (360.0, 640.0);

    fn alarms_with_sink(name: &str) -> (AppWindow, Rc<RefCell<Model>>, Rc<Sink>) {
        alarms_later(name, Duration::ZERO)
    }

    fn alarms_at(size: (u32, u32), name: &str) -> (AppWindow, Rc<RefCell<Model>>, Rc<Sink>) {
        alarms_later_at(size, name, Duration::ZERO)
    }

    /// The scene, its taps seen `later` than it was shown.
    fn alarms_later(name: &str, later: Duration) -> (AppWindow, Rc<RefCell<Model>>, Rc<Sink>) {
        alarms_later_at((720, 720), name, later)
    }

    fn alarms_later_at(
        (w, h): (u32, u32),
        name: &str,
        later: Duration,
    ) -> (AppWindow, Rc<RefCell<Model>>, Rc<Sink>) {
        let ui = offscreen_window().unwrap();
        let scene = scene_named(name);
        show_scene(&ui, &scene, w, h).unwrap();
        render_capture(&ui, w, h).unwrap();
        let model = Rc::new(RefCell::new(scene.model));
        let sink = Rc::new(Sink::default());
        let at = scene.at + later;
        wire_commands(&ui, model.clone(), sink.clone(), move || at);
        (ui, model, sink)
    }

    #[test]
    fn a_tap_on_the_waveform_row_or_its_switch_asks_for_the_other_value() {
        for (name, asked) in [("settings", false), ("settings-waveform-off", true)] {
            for on_switch in [false, true] {
                let (ui, model, sink) = alarms_with_sink(name);
                let (x, y) = settings_row(&ui, Setting::Waveform);
                tap(&ui, if on_switch { SWITCH.0 } else { x }, y);
                let sent = sink.sent.borrow().clone();
                assert!(
                    matches!(sent[..], [UiCommand::Setting(SettingChange::Waveform(on))] if on == asked),
                    "{sent:?}"
                );
                // The switch follows the settings task, not the finger.
                assert_eq!(
                    model.borrow().settings_view(Duration::ZERO).waveform_on,
                    !asked
                );
            }
        }
    }

    #[test]
    fn the_rows_of_the_settings_open_their_screen_and_back_returns() {
        let (ui, _model, sink) = alarms_with_sink("settings");
        for (row, page) in [
            (Setting::Language, Page::Language),
            (Setting::Night, Page::Night),
            (Setting::Idle, Page::IdleDelay),
            (Setting::Server, Page::Server),
            (Setting::Player, Page::PlayerName),
            (Setting::About, Page::About),
        ] {
            let (x, y) = settings_row(&ui, row);
            tap(&ui, x, y);
            assert_eq!(ui.get_page(), page);
            render_capture(&ui, 720, 720).unwrap();
            tap(&ui, 60.0, 44.0);
            assert_eq!(ui.get_page(), Page::Settings);
            render_capture(&ui, 720, 720).unwrap();
        }
        assert!(asked(&sink).is_empty());
    }

    /// Centers, at scale 1, of the keys and of the switch row of the volume page.
    const LESS: (f32, f32) = (216.0, 386.0);
    const MORE: (f32, f32) = (504.0, 386.0);
    const USE_DEFAULT: (f32, f32) = (300.0, 590.0);
    /// The Volume row of the editor.
    const VOLUME_ROW: (f32, f32) = (300.0, 646.0);

    /// Everything sent but the use of the knob, which follows the page.
    fn asked(sink: &Sink) -> Vec<melosik_core::LmsAction> {
        sink.sent
            .borrow()
            .iter()
            .filter_map(|c| match c {
                UiCommand::Lms(request) => Some(request.action.clone()),
                _ => None,
            })
            .collect()
    }

    fn knob_uses(sink: &Sink) -> Vec<bool> {
        sink.sent
            .borrow()
            .iter()
            .filter_map(|c| match c {
                UiCommand::TakeKnob(taken) => Some(*taken),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_default_volume_is_sent_when_its_page_is_left() {
        use melosik_core::LmsAction;
        let (ui, _model, sink) = alarms_with_sink("settings");
        let (x, y) = settings_row(&ui, Setting::Volume);
        tap(&ui, x, y);
        assert_eq!(ui.get_page(), Page::AlarmVolume);
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!(ui.get_alarm_volume().value, "35%");
        tap(&ui, MORE.0, MORE.1);
        tap(&ui, MORE.0, MORE.1);
        tap(&ui, LESS.0, LESS.1);
        assert_eq!(ui.get_alarm_volume().value, "37%");
        // No switch here.
        tap(&ui, USE_DEFAULT.0, USE_DEFAULT.1);
        assert_eq!(ui.get_alarm_volume().value, "37%");
        assert!(asked(&sink).is_empty(), "nothing before the page is left");
        assert_eq!(knob_uses(&sink), [true]);
        tap(&ui, BACK.0, BACK.1);
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!(ui.get_page(), Page::Settings);
        assert!(
            matches!(asked(&sink)[..], [LmsAction::AlarmDefaultVolume(37)]),
            "{:?}",
            sink.sent.borrow()
        );
        assert_eq!(ui.get_settings().volume_sub, "37%");
        assert_eq!(knob_uses(&sink), [true, false]);
    }

    #[test]
    fn a_default_volume_refused_by_a_full_queue_goes_back() {
        let (ui, _model, sink) = alarms_with_sink("settings");
        let (x, y) = settings_row(&ui, Setting::Volume);
        tap(&ui, x, y);
        render_capture(&ui, 720, 720).unwrap();
        tap(&ui, MORE.0, MORE.1);
        assert_eq!(ui.get_alarm_volume().value, "37%");
        sink.full.set(true);
        tap(&ui, BACK.0, BACK.1);
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!(ui.get_settings().volume_sub, "35%");
        assert!(asked(&sink).is_empty());
    }

    #[test]
    fn the_default_volume_does_not_move_without_a_server() {
        for name in ["alarm-volume-unreachable", "alarm-volume-network-down"] {
            let (ui, _model, sink) = alarms_with_sink(name);
            assert!(ui.get_alarm_volume().banner, "{name}");
            tap(&ui, MORE.0, MORE.1);
            assert_eq!(ui.get_alarm_volume().value, "35%", "{name}");
            tap(&ui, BACK.0, BACK.1);
            render_capture(&ui, 720, 720).unwrap();
            assert!(asked(&sink).is_empty(), "{name}");
            assert!(knob_uses(&sink).is_empty(), "{name}: left to the player");
        }
    }

    #[test]
    fn an_alarm_that_rings_over_the_volume_page_gives_the_knob_back() {
        use melosik_core::{RingSound, Ringing, UiUpdate};
        let (ui, model, sink) = alarms_with_sink("settings");
        let (x, y) = settings_row(&ui, Setting::Volume);
        tap(&ui, x, y);
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!(knob_uses(&sink), [true]);
        let ring = Ringing {
            id: "1".into(),
            sound: RingSound::Server,
        };
        for (ringing, uses) in [
            (Some(ring), &[true, false][..]),
            (None, &[true, false, true]),
        ] {
            model
                .borrow_mut()
                .apply(&UiUpdate::AlarmRinging(ringing), Duration::ZERO);
            present(&ui, &model.borrow(), &scenes::all()[0].wall, Duration::ZERO);
            render_capture(&ui, 720, 720).unwrap();
            assert_eq!(knob_uses(&sink), uses);
        }
        assert_eq!(ui.get_page(), Page::AlarmVolume);
    }

    #[test]
    fn the_volume_of_an_alarm_goes_back_to_the_editor_and_leaves_with_ok() {
        use melosik_core::LmsAction;
        let (ui, model, sink) = alarms_with_sink("alarm-edit");
        assert_eq!(ui.get_editor().volume_sub, "Default · 35%");
        tap(&ui, VOLUME_ROW.0, VOLUME_ROW.1);
        render_capture(&ui, 720, 720).unwrap();
        let page = ui.get_alarm_volume();
        assert!(page.for_alarm && page.default_on);
        tap(&ui, MORE.0, MORE.1);
        // The knob, whose turns come from the controls.
        model
            .borrow_mut()
            .apply(&melosik_core::UiUpdate::Knob(4), Duration::ZERO);
        present(&ui, &model.borrow(), &scenes::all()[0].wall, Duration::ZERO);
        assert_eq!(ui.get_alarm_volume().value, "45%");
        assert!(!ui.get_alarm_volume().default_on);
        tap(&ui, BACK.0, BACK.1);
        render_capture(&ui, 720, 720).unwrap();
        assert!(!ui.get_alarm_volume().for_alarm, "closed");
        assert!(ui.get_editor().open);
        assert_eq!(ui.get_editor().volume_sub, "45%");
        assert!(asked(&sink).is_empty());
        assert_eq!(knob_uses(&sink), [true, false]);
        tap(&ui, OK.0, OK.1);
        let sent = asked(&sink);
        let [LmsAction::AlarmUpdate { id, spec }] = sent.as_slice() else {
            panic!("{sent:?}");
        };
        assert_eq!((id.as_str(), spec.volume), ("1", Some(45)));
    }

    fn doze(ui: &AppWindow, model: &RefCell<Model>, ambient: AmbientView) {
        let update = melosik_core::UiUpdate::Ambient(ambient);
        model.borrow_mut().apply(&update, Duration::ZERO);
        present(ui, &model.borrow(), &scenes::all()[0].wall, Duration::ZERO);
        render_capture(ui, 720, 720).unwrap();
    }

    #[test]
    fn falling_asleep_on_the_default_volume_page_sends_the_moved_value() {
        use melosik_core::LmsAction;
        let (ui, model, sink) = alarms_with_sink("settings");
        let (x, y) = settings_row(&ui, Setting::Volume);
        tap(&ui, x, y);
        render_capture(&ui, 720, 720).unwrap();
        tap(&ui, MORE.0, MORE.1);
        doze(&ui, &model, AmbientView::NightClock);
        assert_eq!(ui.get_page(), Page::Clock);
        let sent = asked(&sink);
        assert!(
            matches!(sent.as_slice(), [LmsAction::AlarmDefaultVolume(37)]),
            "{sent:?}"
        );
        assert_eq!(knob_uses(&sink), [true, false]);
    }

    #[test]
    fn falling_asleep_on_the_volume_of_an_alarm_closes_it_with_the_editor() {
        let (ui, model, sink) = alarms_with_sink("alarm-edit");
        tap(&ui, VOLUME_ROW.0, VOLUME_ROW.1);
        render_capture(&ui, 720, 720).unwrap();
        tap(&ui, MORE.0, MORE.1);
        doze(&ui, &model, AmbientView::NightClock);
        assert_eq!(ui.get_page(), Page::Clock);
        assert!(!ui.get_editor().open);
        assert!(!ui.get_alarm_volume().for_alarm);
        assert!(asked(&sink).is_empty());
        assert_eq!(knob_uses(&sink), [true, false]);

        doze(&ui, &model, AmbientView::Awake);
        ui.invoke_choose(Page::Alarms);
        render_capture(&ui, 720, 720).unwrap();
        tap(&ui, ROW.0, ROW.1);
        render_capture(&ui, 720, 720).unwrap();
        assert!(ui.get_editor().open);
        assert!(!ui.get_alarm_volume().for_alarm);
        assert_eq!(knob_uses(&sink), [true, false]);
    }

    #[test]
    fn the_switch_puts_the_default_back_and_ok_asks_to_follow_it() {
        use melosik_core::LmsAction;
        let (ui, _model, sink) = alarms_with_sink("alarm-volume-own");
        assert_eq!(ui.get_alarm_volume().value, "45%");
        tap(&ui, USE_DEFAULT.0, USE_DEFAULT.1);
        assert_eq!(ui.get_alarm_volume().value, "35%");
        assert!(ui.get_alarm_volume().default_on);
        tap(&ui, BACK.0, BACK.1);
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!(ui.get_editor().volume_sub, "Default · 35%");
        tap(&ui, OK.0, OK.1);
        let sent = asked(&sink);
        let [
            LmsAction::AlarmReplace {
                id,
                copy: None,
                default: Some(35),
                ..
            },
        ] = sent.as_slice()
        else {
            panic!("{sent:?}");
        };
        assert_eq!(id, "1");
    }

    /// A held key repeats, and stops with the page.
    #[test]
    fn a_held_volume_key_repeats_until_the_page_closes() {
        let (ui, model, _sink) = alarms_with_sink("alarm-volume-own");
        press(&ui, LESS);
        assert_eq!(ui.get_alarm_volume().value, "43%");
        held_for(400);
        assert_eq!(ui.get_alarm_volume().value, "41%");
        ui.invoke_volume_back();
        held_for(1000);
        assert_eq!(model.borrow().editor_view(Duration::ZERO).volume_sub, "41%");
    }

    #[test]
    fn a_language_row_asks_for_its_language() {
        let (ui, _model, sink) = alarms_with_sink("language");
        for index in [1, 0] {
            let (x, y) = choice_row(index);
            tap(&ui, x, y);
        }
        let sent = sink.sent.borrow().clone();
        assert!(
            matches!(
                sent[..],
                [
                    UiCommand::Setting(SettingChange::Language(Language::French)),
                    UiCommand::Setting(SettingChange::Language(Language::English)),
                ]
            ),
            "{sent:?}"
        );
    }

    /// With the banner the list is cut above it: the last row is reached by a scroll.
    #[test]
    fn the_list_scrolls_above_the_storage_banner() {
        use slint::platform::{PointerEventButton, WindowEvent};
        let (ui, _model, _sink) = alarms_with_sink("settings-not-kept");
        let (x, y) = settings_row_as_is(&ui, Setting::Server);
        assert!(y > 598.0 && y < 720.0, "{y}");
        tap(&ui, x, y);
        assert_eq!(ui.get_page(), Page::Settings, "the banner covers the list");
        let button = PointerEventButton::Left;
        let at = |y: f32| slint::LogicalPosition::new(300.0, y);
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: at(560.0),
            button,
        });
        for step in 1..=10_u8 {
            let position = at(560.0 - 44.0 * f32::from(step));
            ui.window()
                .dispatch_event(WindowEvent::PointerMoved { position });
        }
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: at(120.0),
            button,
        });
        render_capture(&ui, 720, 720).unwrap();
        held_for(2000);
        render_capture(&ui, 720, 720).unwrap();
        let scrolled = ui.get_settings_scroll();
        let (x, y) = settings_row(&ui, Setting::Language);
        assert_eq!(ui.get_settings_scroll(), scrolled, "already whole");
        assert!(y < 598.0 - 44.0, "{y}");
        tap(&ui, x, y);
        assert_eq!(ui.get_page(), Page::Language);
    }

    /// The page on screen and those under it are relabelled, and none is closed.
    #[test]
    fn a_language_change_relabels_every_page_and_keeps_the_stack() {
        let (ui, model, _sink) = alarms_with_sink("now-waveform-dark");
        let wall = scenes::all()[0].wall;
        ui.invoke_open_menu();
        ui.invoke_choose(Page::Settings);
        ui.invoke_end_slide();
        ui.invoke_open(Page::Language);
        ui.invoke_end_slide();
        let change = |language| {
            model.borrow_mut().apply(
                &melosik_core::UiUpdate::Settings(melosik_core::SettingsView {
                    language,
                    waveform: true,
                    ..Default::default()
                }),
                Duration::ZERO,
            );
            present(&ui, &model.borrow(), &wall, Duration::ZERO);
        };
        change(Language::English);
        let date = ui.get_clock().date;
        assert_eq!(ui.get_language().selected, 0);
        change(Language::French);
        assert_eq!(ui.get_page(), Page::Language);
        assert_eq!(ui.get_language().title, "Langue");
        assert_eq!(ui.get_language().selected, 1);
        assert_eq!(ui.get_settings().title, "Réglages");
        assert_eq!(ui.get_settings().language_sub, "Français");
        assert_eq!(ui.get_menu().clock, "Horloge");
        assert_eq!(ui.get_alarms().title, "Réveils");
        assert_ne!(ui.get_clock().date, date);
        ui.invoke_back();
        ui.invoke_end_slide();
        assert_eq!(ui.get_page(), Page::Settings);
        ui.invoke_back();
        ui.invoke_end_slide();
        assert_eq!(ui.get_page(), Page::NowPlaying);
        assert!(ui.get_menu_open());
    }

    #[test]
    fn a_setting_refused_by_a_full_queue_keeps_the_value_shown() {
        let (ui, model, sink) = alarms_with_sink("settings");
        sink.full.set(true);
        let (_, y) = settings_row(&ui, Setting::Waveform);
        tap(&ui, SWITCH.0, y);
        present(&ui, &model.borrow(), &scenes::all()[0].wall, Duration::ZERO);
        assert!(ui.get_settings().waveform_on);
        let (ui, model, sink) = alarms_with_sink("language");
        sink.full.set(true);
        let (x, y) = choice_row(1);
        tap(&ui, x, y);
        present(&ui, &model.borrow(), &scenes::all()[0].wall, Duration::ZERO);
        assert_eq!(ui.get_language().selected, 0);
    }

    fn first_row(ui: &AppWindow) -> AlarmRow {
        ui.get_alarms().rows.row_data(0).unwrap()
    }

    #[test]
    fn a_switch_tap_sends_the_alarm_and_moves_the_switch_at_once() {
        use melosik_core::{LmsAction, LmsRequest};
        let (ui, _model, sink) = alarms_with_sink("alarms");
        assert!(first_row(&ui).enabled);
        tap(&ui, SWITCH.0, SWITCH.1);
        let sent = sink.sent.borrow().clone();
        let [
            UiCommand::Lms(LmsRequest {
                action: LmsAction::AlarmUpdate { id, spec },
                ..
            }),
        ] = sent.as_slice()
        else {
            panic!("{sent:?}");
        };
        assert_eq!((id.as_str(), spec.enabled), ("1", false));
        assert!(!first_row(&ui).enabled);
    }

    /// Centers, at scale 1, of the editor keys.
    const HOUR_UP: (f32, f32) = (202.0, 132.0);
    const MINUTE_UP: (f32, f32) = (518.0, 132.0);
    const MINUTE_DOWN: (f32, f32) = (518.0, 308.0);
    const OK: (f32, f32) = (652.0, 44.0);
    const BACK: (f32, f32) = (60.0, 44.0);

    /// Center of the pill of `day`, counted from Monday.
    fn pill(day: u8) -> (f32, f32) {
        (72.0 + 96.0 * f32::from(day), 438.0)
    }

    pub(crate) fn press(ui: &AppWindow, (x, y): (f32, f32)) {
        use slint::platform::{PointerEventButton, WindowEvent};
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: slint::LogicalPosition::new(x, y),
            button: PointerEventButton::Left,
        });
    }

    pub(crate) fn release(ui: &AppWindow, (x, y): (f32, f32)) {
        use slint::platform::{PointerEventButton, WindowEvent};
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: slint::LogicalPosition::new(x, y),
            button: PointerEventButton::Left,
        });
    }

    fn shown_time(ui: &AppWindow) -> String {
        ui.get_editor().time.to_string()
    }

    fn days_on(ui: &AppWindow) -> Vec<bool> {
        ui.get_editor().days.iter().map(|d| d.on).collect()
    }

    fn sent_alarm(sink: &Sink) -> melosik_core::LmsAction {
        use melosik_core::LmsRequest;
        let sent = sink.sent.borrow().clone();
        let [UiCommand::Lms(LmsRequest { action, .. })] = sent.as_slice() else {
            panic!("{sent:?}");
        };
        action.clone()
    }

    /// What a tap on the open editor moves, the volume page closed again if it opened.
    fn moved_by(ui: &AppWindow, (x, y): (f32, f32)) -> Vec<String> {
        let state = || {
            let editor = ui.get_editor();
            let mut state = vec![editor.time.hour.to_string(), editor.time.minute.to_string()];
            state.extend(days_on(ui).iter().map(bool::to_string));
            state
        };
        let before = state();
        tap(ui, x, y);
        render_capture(ui, 720, 720).unwrap();
        let mut moved: Vec<String> = (before.iter().zip(state()))
            .zip(["hour", "minute", "0", "1", "2", "3", "4", "5", "6"])
            .filter(|((was, is), _)| *was != is)
            .map(|((was, is), name)| match name {
                "hour" | "minute" if *was < is => format!("{name}+"),
                "hour" | "minute" => format!("{name}-"),
                day => format!("day {day}"),
            })
            .collect();
        if ui.get_alarm_volume().for_alarm {
            moved.push("volume".into());
            tap(ui, BACK.0, BACK.1);
            render_capture(ui, 720, 720).unwrap();
        }
        moved
    }

    #[test]
    fn no_target_of_the_editor_covers_another() {
        let (ui, _model, _sink) = alarms_with_sink("alarm-edit");
        // Name, then left, top, width and height at scale 1.
        let mut targets = vec![
            ("hour+".to_string(), (102.0, 88.0, 200.0, 88.0)),
            ("hour-".to_string(), (102.0, 264.0, 200.0, 88.0)),
            ("minute+".to_string(), (418.0, 88.0, 200.0, 88.0)),
            ("minute-".to_string(), (418.0, 264.0, 200.0, 88.0)),
            ("volume".to_string(), (0.0, 595.0, 720.0, 100.0)),
        ];
        for day in 0..7u8 {
            let x = 28.0 + 96.0 * f32::from(day);
            targets.push((format!("day {day}"), (x, 394.0, 88.0, 88.0)));
        }
        for (name, (x, y, w, h)) in &targets {
            for dx in [2.0, w - 2.0] {
                for dy in [2.0, h - 2.0] {
                    let at = (x + dx, y + dy);
                    assert_eq!(moved_by(&ui, at), [name.as_str()], "{at:?}");
                }
            }
        }
        for at in [(360.0, 486.0), (360.0, 542.0), (360.0, 591.0)] {
            assert!(moved_by(&ui, at).is_empty(), "between the days and Volume");
        }
    }

    #[test]
    fn a_row_tap_opens_the_editor_and_ok_sends_the_new_time() {
        use melosik_core::LmsAction;
        let (ui, _model, sink) = alarms_with_sink("alarms");
        tap(&ui, ROW.0, ROW.1);
        assert!(ui.get_editor().open);
        assert_eq!(shown_time(&ui), "06:45");
        tap(&ui, HOUR_UP.0, HOUR_UP.1);
        tap(&ui, MINUTE_DOWN.0, MINUTE_DOWN.1);
        tap(&ui, pill(5).0, pill(5).1);
        assert_eq!(shown_time(&ui), "07:44");
        tap(&ui, OK.0, OK.1);
        let LmsAction::AlarmUpdate { id, spec } = sent_alarm(&sink) else {
            panic!("not an update");
        };
        assert_eq!(id, "1");
        assert_eq!(spec.time, Duration::from_secs(7 * 3600 + 44 * 60));
        assert_eq!(spec.days, [1, 2, 3, 4, 5, 6]);
        // Open until the server answers; a second OK sends nothing more, and the time and the
        // days stay what was sent.
        tap(&ui, OK.0, OK.1);
        assert!(ui.get_editor().open);
        assert_eq!(sink.sent.borrow().len(), 1);
        assert!(!ui.get_editor().editable);
        tap(&ui, HOUR_UP.0, HOUR_UP.1);
        tap(&ui, pill(0).0, pill(0).1);
        assert_eq!(shown_time(&ui), "07:44");
        assert!(days_on(&ui)[0]);
    }

    #[test]
    fn the_add_button_opens_seven_on_weekdays_and_ok_adds_it() {
        use melosik_core::LmsAction;
        let (ui, _model, sink) = alarms_with_sink("alarms");
        tap(&ui, ADD.0, ADD.1);
        assert_eq!(shown_time(&ui), "07:00");
        assert_eq!(days_on(&ui), [true, true, true, true, true, false, false]);
        tap(&ui, OK.0, OK.1);
        let LmsAction::AlarmAdd(spec) = sent_alarm(&sink) else {
            panic!("not an add");
        };
        assert_eq!(spec.time, Duration::from_secs(7 * 3600));
        assert_eq!(spec.days, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn ok_without_a_day_and_back_send_nothing() {
        let (ui, _model, sink) = alarms_with_sink("alarms");
        tap(&ui, ADD.0, ADD.1);
        for day in 0..5 {
            tap(&ui, pill(day).0, pill(day).1);
        }
        assert!(!ui.get_editor().ok_enabled);
        tap(&ui, OK.0, OK.1);
        assert!(ui.get_editor().open);
        tap(&ui, BACK.0, BACK.1);
        assert!(!ui.get_editor().open);
        assert!(sink.sent.borrow().is_empty());
        assert_eq!(ui.get_page(), Page::Alarms);
    }

    #[test]
    fn an_alarm_added_from_the_clock_leads_back_to_the_clock() {
        use melosik_core::{ConnectionState, LmsAnswer, LmsReply, UiUpdate};
        const ADD_ON_CLOCK: (f32, f32) = (160.0, 590.0);
        for saved in [false, true] {
            let (ui, model, sink) = alarms_with_sink("clock-no-alarm");
            let connected = UiUpdate::Connection(ConnectionState::Connected {
                version: "9".into(),
            });
            model.borrow_mut().apply(&connected, Duration::ZERO);
            tap(&ui, ADD_ON_CLOCK.0, ADD_ON_CLOCK.1);
            assert!(ui.get_editor().open);
            assert_eq!(ui.get_page(), Page::Clock);
            if saved {
                tap(&ui, OK.0, OK.1);
                let [UiCommand::Lms(request)] = &sink.sent.borrow().clone()[..] else {
                    panic!("nothing sent");
                };
                let answer = UiUpdate::Answer(LmsAnswer {
                    ticket: request.ticket,
                    result: Ok(LmsReply::Done),
                });
                let wall = &scenes::all()[0].wall;
                model.borrow_mut().apply(&answer, Duration::ZERO);
                present(&ui, &model.borrow(), wall, Duration::ZERO);
            } else {
                tap(&ui, BACK.0, BACK.1);
                assert!(sink.sent.borrow().is_empty());
            }
            assert!(!ui.get_editor().open);
            assert_eq!(ui.get_page(), Page::Clock);
            assert!(!ui.get_menu_open());
        }
    }

    #[test]
    fn the_volume_of_an_alarm_added_from_the_clock_leads_back_to_the_editor_then_the_clock() {
        use melosik_core::{ConnectionState, UiUpdate};
        const ADD_ON_CLOCK: (f32, f32) = (160.0, 590.0);
        let (ui, model, sink) = alarms_with_sink("clock-no-alarm");
        for update in [
            UiUpdate::Connection(ConnectionState::Connected {
                version: "9".into(),
            }),
            UiUpdate::AlarmDefaultVolume(Some(35)),
        ] {
            model.borrow_mut().apply(&update, Duration::ZERO);
        }
        tap(&ui, ADD_ON_CLOCK.0, ADD_ON_CLOCK.1);
        render_capture(&ui, 720, 720).unwrap();
        tap(&ui, VOLUME_ROW.0, VOLUME_ROW.1);
        render_capture(&ui, 720, 720).unwrap();
        assert!(ui.get_alarm_volume().for_alarm);
        tap(&ui, MORE.0, MORE.1);
        tap(&ui, BACK.0, BACK.1);
        render_capture(&ui, 720, 720).unwrap();
        assert!(!ui.get_alarm_volume().for_alarm);
        assert!(ui.get_editor().open);
        assert_eq!(ui.get_editor().volume_sub, "37%");
        assert_eq!(ui.get_page(), Page::Clock);
        tap(&ui, BACK.0, BACK.1);
        assert!(!ui.get_editor().open);
        assert_eq!(ui.get_page(), Page::Clock);
        assert!(!ui.get_menu_open());
        assert!(asked(&sink).is_empty());
        assert_eq!(knob_uses(&sink), [true, false]);
    }

    #[test]
    fn ok_with_the_server_unreachable_sends_nothing() {
        for name in ["alarms-unreachable", "alarms-network-down"] {
            let (ui, _model, sink) = alarms_with_sink(name);
            tap(&ui, ROW.0, ROW.1);
            assert!(ui.get_editor().open, "{name}");
            assert!(ui.get_editor().banner, "{name}");
            assert!(!ui.get_editor().ok_enabled, "{name}");
            tap(&ui, OK.0, OK.1);
            assert!(sink.sent.borrow().is_empty(), "{name}");
        }
    }

    /// The countdown is the time left when the editor opens, not the whole delay.
    #[test]
    fn the_editor_opens_on_the_retry_time_left() {
        let (ui, _model, _sink) = alarms_later("alarms-unreachable", Duration::from_secs(2));
        assert!(ui.get_alarms().banner_sub.ends_with("retrying in 5 s"));
        tap(&ui, ROW.0, ROW.1);
        let editor = ui.get_editor();
        assert!(editor.open && editor.banner);
        assert!(
            editor.banner_sub.ends_with("retrying in 3 s"),
            "{}",
            editor.banner_sub
        );
    }

    #[test]
    fn a_refused_ok_keeps_the_editor_with_a_banner() {
        let (ui, _model, sink) = alarms_with_sink("alarms");
        sink.full.set(true);
        tap(&ui, ROW.0, ROW.1);
        tap(&ui, OK.0, OK.1);
        let editor = ui.get_editor();
        assert!(editor.open);
        assert!(editor.banner);
        assert!(editor.ok_enabled, "OK can be tried again");
    }

    fn held_for(ms: u64) {
        for _ in 0..ms / 50 {
            render::advance_clock(Duration::from_millis(50));
        }
    }

    /// A held key waits, repeats, speeds up, and stops on release.
    #[test]
    fn a_held_key_scrolls_faster_and_stops_on_release() {
        let (ui, _model, _sink) = alarms_with_sink("alarms");
        tap(&ui, ROW.0, ROW.1);
        press(&ui, MINUTE_UP);
        assert_eq!(shown_time(&ui), "06:46");
        held_for(350);
        assert_eq!(shown_time(&ui), "06:46", "a short press steps once");
        held_for(50);
        assert_eq!(shown_time(&ui), "06:47");
        // Ten repeats over the next 1.5 s, then ten over 0.5 s; the minutes wrap alone.
        held_for(1500);
        assert_eq!(shown_time(&ui), "06:57");
        held_for(500);
        assert_eq!(shown_time(&ui), "06:07");
        release(&ui, MINUTE_UP);
        held_for(1000);
        assert_eq!(shown_time(&ui), "06:07");
    }

    /// A held key stops when the editor closes under the finger: an answer or Back.
    #[test]
    fn closing_the_editor_stops_a_held_key() {
        type Close = fn(&AppWindow, &RefCell<Model>);
        let closes: [Close; 2] = [
            |_, model| model.borrow_mut().editor_close(),
            |ui, _| ui.invoke_editor_back(),
        ];
        for close in closes {
            let (ui, model, _sink) = alarms_with_sink("alarms");
            tap(&ui, ROW.0, ROW.1);
            press(&ui, HOUR_UP);
            close(&ui, &model);
            held_for(500);
            model.borrow_mut().editor_open(0);
            held_for(500);
            assert_eq!(model.borrow().editor_view(Duration::ZERO).time.hour, "06");
        }
    }

    /// The key keeps the touch it took on press: lifting the finger elsewhere still ends
    /// the repeat.
    #[test]
    fn a_held_key_stops_when_the_finger_slides_off_before_lifting() {
        use slint::platform::WindowEvent;
        let (ui, _model, _sink) = alarms_with_sink("alarms");
        tap(&ui, ROW.0, ROW.1);
        press(&ui, HOUR_UP);
        assert_eq!(shown_time(&ui), "07:45");
        let colon = (360.0, 220.0);
        ui.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(colon.0, colon.1),
        });
        release(&ui, colon);
        held_for(2000);
        assert_eq!(shown_time(&ui), "07:45");
    }

    /// A key held while an answer closes the editor leaves the next one alone, even one
    /// opened before the repeat starts.
    #[test]
    fn a_held_key_leaves_a_reopened_editor_alone() {
        let (ui, model, _sink) = alarms_with_sink("alarms");
        tap(&ui, ROW.0, ROW.1);
        press(&ui, HOUR_UP);
        model.borrow_mut().editor_close();
        model.borrow_mut().editor_open(0);
        held_for(2000);
        assert_eq!(model.borrow().editor_view(Duration::ZERO).time.hour, "06");
    }

    #[test]
    fn the_clock_card_opens_the_alarms_and_its_button_the_editor() {
        let (ui, _model, _sink) = alarms_with_sink("clock-day");
        tap(&ui, 186.0, 540.0);
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!(ui.get_page(), Page::Alarms);
        assert!(!ui.get_editor().open);

        let (ui, _model, _sink) = alarms_with_sink("clock-no-alarm");
        tap(&ui, 186.0, 594.0);
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!(ui.get_page(), Page::Clock);
        assert!(ui.get_editor().open);
        assert_eq!(shown_time(&ui), "07:00");
    }

    #[test]
    fn a_tap_with_the_server_unreachable_sends_nothing() {
        for name in ["alarms-unreachable", "alarms-network-down"] {
            let (ui, _model, sink) = alarms_with_sink(name);
            assert!(ui.get_alarms().banner, "{name}");
            tap(&ui, SWITCH.0, SWITCH.1);
            assert!(sink.sent.borrow().is_empty(), "{name}");
            assert!(first_row(&ui).enabled, "{name}");
        }
    }

    /// Middle of the first row and of its switch, and of the key of the banner, when the usual
    /// server is absent.
    const ABSENT_ROW: (f32, f32) = (300.0, 375.0);
    const ABSENT_SWITCH: (f32, f32) = (636.0, 375.0);
    const CHOOSE: (f32, f32) = (360.0, 262.0);

    #[test]
    fn a_tap_on_an_alarm_of_an_absent_server_says_why_and_changes_nothing() {
        for (x, y) in [ABSENT_ROW, ABSENT_SWITCH, ADD] {
            let (ui, _model, sink) = alarms_with_sink("alarms-absent");
            assert_eq!(ui.get_alarms().notice, "");
            tap(&ui, x, y);
            assert_eq!(ui.get_alarms().notice, "Cannot be edited without Salon");
            assert!(!ui.get_editor().open);
            assert!(first_row(&ui).enabled);
            assert!(sink.sent.borrow().is_empty());
            assert_eq!(ui.get_page(), Page::Alarms);
        }
    }

    /// Lines of the screen that change with the alarms, when all but the first `kept` go.
    fn lines_of_rows_after(name: &str, kept: usize) -> (usize, usize) {
        use slint::Model as _;
        let (ui, _model, _sink) = alarms_with_sink(name);
        let all = render_capture(&ui, 720, 720).unwrap().pixels;
        let data = ui.get_alarms();
        let rows: Vec<_> = data.rows.iter().take(kept).collect();
        ui.set_alarms(AlarmsData {
            rows: slint::ModelRc::new(slint::VecModel::from(rows)),
            ..data
        });
        let fewer = render_capture(&ui, 720, 720).unwrap().pixels;
        let changed = |y: &usize| all[y * 720..(y + 1) * 720] != fewer[y * 720..(y + 1) * 720];
        let first = (0..720).find(changed).unwrap();
        (first, (0..720).rfind(changed).unwrap())
    }

    #[test]
    fn three_alarms_fit_between_the_banner_of_the_absent_server_and_the_key() {
        for name in ["alarms-absent", "alarms-absent-fr", "alarms-absent-30"] {
            for row in 0..3 {
                let (first, last) = lines_of_rows_after(name, row);
                let top = 316 + 100 * row;
                assert!(first >= top && first < top + 30, "{name} {row}: {first}");
                assert!(last > 590 && last < 616, "{name} {row}: {last}");
            }
        }
        // The rows are closer in that state only.
        let (first, _) = lines_of_rows_after("alarms", 2);
        assert!(first >= 100 + 2 * 124, "{first}");
    }

    #[test]
    fn an_empty_list_of_an_absent_server_does_not_ask_for_an_alarm() {
        for (name, asked) in [("alarms-absent-empty", false), ("alarms-empty", true)] {
            let (ui, _model, _sink) = alarms_with_sink(name);
            let shown = render_capture(&ui, 720, 720).unwrap().pixels;
            let data = ui.get_alarms();
            assert_eq!(data.empty_text, "Add one to wake up to");
            ui.set_alarms(AlarmsData {
                empty_text: "".into(),
                ..data
            });
            let without = render_capture(&ui, 720, 720).unwrap().pixels;
            assert_eq!(shown != without, asked, "{name}");
        }
    }

    #[test]
    fn the_reason_goes_away_by_itself_after_two_seconds() {
        let ui = offscreen_window().unwrap();
        let scene = scene_named("alarms-absent");
        show_scene(&ui, &scene, 720, 720).unwrap();
        render_capture(&ui, 720, 720).unwrap();
        let at = Rc::new(std::cell::Cell::new(scene.at));
        let model = Rc::new(RefCell::new(scene.model));
        let clock = at.clone();
        wire_commands(&ui, model, Rc::new(Sink::default()), move || clock.get());
        let pass = |ms: u64| {
            at.set(at.get() + Duration::from_millis(ms));
            render::advance_clock(Duration::from_millis(ms));
        };
        tap(&ui, ADD.0, ADD.1);
        pass(1500);
        assert_ne!(ui.get_alarms().notice, "");
        // The next tap starts the two seconds again.
        render_capture(&ui, 720, 720).unwrap();
        tap(&ui, ABSENT_ROW.0, ABSENT_ROW.1);
        pass(1500);
        assert_ne!(ui.get_alarms().notice, "");
        pass(600);
        assert_eq!(ui.get_alarms().notice, "");
    }

    #[test]
    fn the_key_of_the_absent_server_opens_the_server_screen() {
        let (ui, _model, _sink) = alarms_with_sink("alarms-absent");
        tap(&ui, CHOOSE.0, CHOOSE.1);
        assert_eq!(ui.get_page(), Page::Server);
    }

    #[test]
    fn a_refused_switch_stays_where_it_was() {
        let (ui, model, sink) = alarms_with_sink("alarms");
        sink.full.set(true);
        tap(&ui, SWITCH.0, SWITCH.1);
        assert!(first_row(&ui).enabled);
        present(&ui, &model.borrow(), &scenes::all()[0].wall, Duration::ZERO);
        assert!(first_row(&ui).enabled);
    }

    /// A tick with nothing new keeps the list model, so a touch on a row is not lost.
    #[test]
    fn a_tick_keeps_the_alarm_list_model() {
        let (ui, model, _sink) = alarms_with_sink("alarms");
        let wall = scenes::all()[0].wall;
        present(&ui, &model.borrow(), &wall, Duration::ZERO);
        let rows = ui.get_alarms().rows;
        present(&ui, &model.borrow(), &wall, Duration::from_secs(1));
        assert!(ui.get_alarms().rows == rows);
    }

    /// A changed alarm redraws its row in the model already shown; a new alarm grows it.
    #[test]
    fn an_alarm_change_updates_the_rows_in_place() {
        let (ui, model, _sink) = alarms_with_sink("alarms");
        let wall = scenes::all()[0].wall;
        present(&ui, &model.borrow(), &wall, Duration::ZERO);
        let rows = ui.get_alarms().rows;
        let mut alarms = scenes::alarm_list("Radio Nova", "Morning playlist");
        alarms[0].spec.enabled = false;
        let update = |list| melosik_core::UiUpdate::Alarms(list);
        model
            .borrow_mut()
            .apply(&update(alarms.clone()), Duration::ZERO);
        present(&ui, &model.borrow(), &wall, Duration::from_secs(1));
        assert!(ui.get_alarms().rows == rows);
        assert!(!first_row(&ui).enabled);

        let mut extra = alarms[0].clone();
        extra.id = "9".into();
        alarms.push(extra);
        model.borrow_mut().apply(&update(alarms), Duration::ZERO);
        present(&ui, &model.borrow(), &wall, Duration::from_secs(2));
        assert!(ui.get_alarms().rows == rows);
        assert_eq!(rows.row_count(), 4);
    }

    /// A deleted alarm shrinks the model already shown instead of replacing it.
    #[test]
    fn a_deleted_alarm_shrinks_the_rows_in_place() {
        let (ui, model, _sink) = alarms_with_sink("alarms");
        let wall = scenes::all()[0].wall;
        present(&ui, &model.borrow(), &wall, Duration::ZERO);
        let rows = ui.get_alarms().rows;
        let before: Vec<_> = rows.iter().collect();
        let mut alarms = scenes::alarm_list("Radio Nova", "Morning playlist");
        alarms.retain(|a| a.id != "2");
        model
            .borrow_mut()
            .apply(&melosik_core::UiUpdate::Alarms(alarms), Duration::ZERO);
        present(&ui, &model.borrow(), &wall, Duration::from_secs(1));
        assert!(ui.get_alarms().rows == rows);
        assert_eq!(rows.row_count(), before.len() - 1);
        let left: Vec<_> = rows.iter().collect();
        assert!(before.iter().any(|r| r.time.to_string().contains("8:30")));
        assert!(!left.iter().any(|r| r.time.to_string().contains("8:30")));
        assert!(left.iter().all(|r| before.contains(r)));
    }

    /// A row that changes while the count stays the same redraws that row only: a filter
    /// over the model re-runs for every row when the model is reset, once when one changes.
    #[test]
    fn a_changed_row_leaves_the_others_untouched() {
        use std::cell::Cell;
        use std::rc::Rc;
        let (ui, model, _sink) = alarms_with_sink("alarms");
        let wall = scenes::all()[0].wall;
        present(&ui, &model.borrow(), &wall, Duration::ZERO);
        let calls = Rc::new(Cell::new(0_usize));
        let seen = calls.clone();
        let watcher = slint::FilterModel::new(ui.get_alarms().rows, move |_| {
            seen.set(seen.get() + 1);
            true
        });
        assert_eq!(watcher.row_count(), 3);
        calls.set(0);
        let mut alarms = scenes::alarm_list("Radio Nova", "Morning playlist");
        alarms[0].spec.enabled = false;
        model
            .borrow_mut()
            .apply(&melosik_core::UiUpdate::Alarms(alarms), Duration::ZERO);
        present(&ui, &model.borrow(), &wall, Duration::from_secs(1));
        assert_eq!(watcher.row_count(), 3);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn a_drag_slides_between_pages() {
        use slint::platform::{PointerEventButton, WindowEvent};
        let ui = offscreen_window().unwrap();
        let scene = scenes::all()
            .into_iter()
            .find(|s| s.name == "clock-day")
            .unwrap();
        show_scene(&ui, &scene, 720, 720).unwrap();
        render_capture(&ui, 720, 720).unwrap();
        let button = PointerEventButton::Left;
        let drag = |from: f32, to: f32| {
            let at = |x: f32| slint::LogicalPosition::new(x, 360.0);
            ui.window().dispatch_event(WindowEvent::PointerPressed {
                position: at(from),
                button,
            });
            for step in 1..=10_u8 {
                let x = from + (to - from) * f32::from(step) / 10.0;
                ui.window()
                    .dispatch_event(WindowEvent::PointerMoved { position: at(x) });
            }
            ui.window().dispatch_event(WindowEvent::PointerReleased {
                position: at(to),
                button,
            });
        };
        drag(600.0, 100.0);
        assert_eq!(ui.get_page(), Page::NowPlaying);
        assert!(ui.get_sliding());
        render_capture(&ui, 720, 720).unwrap();
        assert!(!ui.get_sliding());
        drag(100.0, 600.0);
        assert_eq!(ui.get_page(), Page::Clock);
    }

    #[derive(Default)]
    struct Sink {
        /// All but the touches, which come with every tap.
        sent: RefCell<Vec<UiCommand>>,
        touches: std::cell::Cell<usize>,
        full: std::cell::Cell<bool>,
    }

    impl CommandSink for Sink {
        fn send(&self, cmd: UiCommand) -> Result<(), melosik_core::Busy> {
            if self.full.get() {
                return Err(melosik_core::Busy);
            }
            if cmd == UiCommand::Touched {
                self.touches.set(self.touches.get() + 1);
            } else {
                self.sent.borrow_mut().push(cmd);
            }
            Ok(())
        }
    }

    #[test]
    fn a_knob_use_refused_by_a_full_queue_is_offered_again() {
        let (ui, _model, sink) = alarms_with_sink("settings");
        sink.full.set(true);
        ui.invoke_take_knob(true);
        // The latest use wins over the one still waiting.
        ui.invoke_take_knob(false);
        render::advance_clock(OFFER_RETRY);
        assert!(knob_uses(&sink).is_empty());
        sink.full.set(false);
        render::advance_clock(OFFER_RETRY);
        render::advance_clock(OFFER_RETRY);
        assert_eq!(knob_uses(&sink), [false]);
    }

    #[test]
    fn transport_keys_reach_the_sink() {
        use melosik_core::{LmsAction, LmsFailure, LmsRequest, NowPlaying, PlayMode, Track};
        let ui = offscreen_window().unwrap();
        let mut model = Model::new(Lang::En, "lms");
        let song = NowPlaying {
            mode: PlayMode::Play,
            track: Some(Track {
                duration: Some(Duration::from_secs(100)),
                ..Default::default()
            }),
            ..Default::default()
        };
        model.apply(&melosik_core::UiUpdate::NowPlaying(song), Duration::ZERO);
        let model = Rc::new(RefCell::new(model));
        let sink = Rc::new(Sink::default());
        wire_commands(&ui, model.clone(), sink.clone(), || Duration::ZERO);

        ui.invoke_toggle();
        ui.invoke_previous();
        ui.invoke_next();
        ui.invoke_seek(0.5);
        ui.invoke_retry();
        let actions: Vec<_> = sink
            .sent
            .borrow()
            .iter()
            .map(|c| match c {
                UiCommand::Lms(LmsRequest { ticket, action }) => Some((ticket.seq, action.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            actions,
            [
                Some((1, LmsAction::Pause)),
                Some((2, LmsAction::Previous)),
                Some((3, LmsAction::Next)),
                Some((4, LmsAction::Seek(Duration::from_secs(50)))),
                None,
            ]
        );
        assert_eq!(sink.sent.borrow()[4], UiCommand::Reconnect);
        assert_eq!(model.borrow().transport_failure(), None);

        sink.full.set(true);
        ui.invoke_next();
        ui.invoke_retry();
        assert_eq!(sink.sent.borrow().len(), 5);
        assert_eq!(model.borrow().transport_failure(), Some(&LmsFailure::Busy));
        assert!(ui.get_now().error_shown);

        sink.full.set(false);
        ui.invoke_next();
        assert!(!ui.get_now().error_shown);

        // Left with its banner, the page comes back without it.
        ui.set_page(Page::NowPlaying);
        render_capture(&ui, 720, 720).unwrap();
        sink.full.set(true);
        ui.invoke_next();
        assert!(ui.get_now().error_shown);
        ui.set_page(Page::Clock);
        render_capture(&ui, 720, 720).unwrap();
        assert!(!ui.get_now().error_shown);
        assert_eq!(model.borrow().transport_failure(), None);
    }

    #[test]
    fn a_failed_key_banner_goes_at_its_deadline_even_after_the_menu() {
        use melosik_core::{NowPlaying, Track, UiUpdate};
        const S: fn(u64) -> Duration = Duration::from_secs;
        let ui = offscreen_window().unwrap();
        let wall = scenes::all()[0].wall;
        let mut model = Model::new(Lang::En, "lms");
        let song = NowPlaying {
            track: Some(Track::default()),
            ..Default::default()
        };
        model.apply(&UiUpdate::NowPlaying(song), S(0));
        let model = Rc::new(RefCell::new(model));
        let sink = Rc::new(Sink::default());
        sink.full.set(true);
        let now = Rc::new(std::cell::Cell::new(S(10)));
        let clock = now.clone();
        wire_commands(&ui, model.clone(), sink.clone(), move || clock.get());
        ui.set_page(Page::NowPlaying);
        render_capture(&ui, 720, 720).unwrap();
        let next = |at| next_hide(&model.borrow(), at);
        let refresh = |at| {
            present(&ui, &model.borrow(), &wall, at);
            ui.get_now().error_shown
        };
        assert_eq!(next(S(10)), None);

        ui.invoke_next();
        assert!(ui.get_now().error_shown);
        assert_eq!(next(S(10)), Some(S(14)));
        now.set(S(12));
        ui.invoke_next();
        assert_eq!(next(S(12)), Some(S(16)), "a new failure starts over");
        assert!(refresh(S(16) - Duration::from_millis(1)));
        assert!(!refresh(S(16)));
        assert_eq!(next(S(16)), None);

        // The earliest of the two banners.
        now.set(S(20));
        ui.invoke_next();
        model.borrow_mut().apply(&UiUpdate::Volume(40), S(21));
        assert_eq!(next(S(21)), Some(S(23)));
        assert_eq!(next(S(23)), Some(S(24)));

        // A tick under the menu keeps the deadline: the banner is gone once it is closed.
        ui.set_menu_open(true);
        assert_eq!(next(S(23)), Some(S(24)), "under the menu");
        ui.set_menu_open(false);
        assert!(refresh(S(23)));
        ui.set_ringing(true);
        assert_eq!(next(S(23)), Some(S(24)), "under the ring screen");
        assert!(!refresh(S(24)));
        ui.set_ringing(false);
        assert!(!ui.get_now().error_shown);
    }

    #[test]
    fn the_hide_timer_takes_the_failed_key_banner_away() {
        use melosik_core::{NowPlaying, Track, UiUpdate};
        let ui = offscreen_window().unwrap();
        let wall = scenes::all()[0].wall;
        let mut model = Model::new(Lang::En, "lms");
        let song = NowPlaying {
            track: Some(Track::default()),
            ..Default::default()
        };
        model.apply(&UiUpdate::NowPlaying(song), Duration::ZERO);
        model.transport_refused(Duration::ZERO);
        present(&ui, &model, &wall, Duration::ZERO);
        render_capture(&ui, 720, 720).unwrap();
        assert!(ui.get_now().error_shown);

        let end = model.transport_hide_at(Duration::ZERO).unwrap();
        let model = Rc::new(RefCell::new(model));
        let timer = slint::Timer::default();
        let (weak, seen) = (ui.as_weak(), model.clone());
        arm_hide(&timer, &model.borrow(), Duration::ZERO, move || {
            present(&weak.unwrap(), &seen.borrow(), &wall, end);
        });
        render::advance_clock(end - Duration::from_millis(1));
        assert!(ui.get_now().error_shown);
        render::advance_clock(Duration::from_millis(1));
        assert!(!ui.get_now().error_shown);

        model.borrow_mut().transport_refused(end);
        arm_hide(&timer, &model.borrow(), end, || {});
        assert!(timer.running());
        model.borrow_mut().transport_dismissed();
        arm_hide(&timer, &model.borrow(), end, || {});
        assert!(!timer.running(), "nothing left to hide");
    }

    /// Left, top, width and height of the waveform, at scale 1.
    const WAVE: (f32, f32, f32, f32) = (112.0, 456.0, 496.0, 64.0);

    /// The waveform of a page in a `w`×`h` window.
    struct Wave {
        /// As `WAVE`, from the corner of the page.
        area: (f32, f32, f32, f32),
        bars: usize,
        low: f32,
        high: f32,
        /// The corner of the page and its size, in pixels.
        page: (u32, u32, u32, u32),
        scale: f32,
    }

    impl Wave {
        fn at(w: u32, h: u32) -> Self {
            let side = w.min(h);
            let scale = side as f32 / 720.0;
            let bars = match (w, h) {
                (1280, 720) => 48,
                (1024, 600) => 42,
                (800, 480) => 39,
                (1280, 800) => 34,
                _ => {
                    return Self {
                        area: WAVE,
                        bars: 55,
                        low: 10.0,
                        high: 56.0,
                        page: ((w - side) / 2, (h - side) / 2, side, side),
                        scale,
                    };
                }
            };
            Self {
                area: (736.0, 456.0, w as f32 / scale - 848.0, 64.0),
                bars,
                low: 14.0,
                high: 52.0,
                page: (0, 0, w, h),
                scale,
            }
        }
    }

    fn waveform_of(ui: &AppWindow, heights: &[f32], w: u32, h: u32) -> render::Capture {
        ui.set_wave_heights(ModelRc::from(heights));
        render_capture(ui, w, h).unwrap()
    }

    /// Start and length of each run of `line` where the two captures differ.
    fn runs(line: std::ops::Range<u32>, differs: impl Fn(u32) -> bool) -> Vec<(u32, u32)> {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for at in line.filter(|&at| differs(at)) {
            match runs.last_mut() {
                Some((start, length)) if *start + *length == at => *length += 1,
                _ => runs.push((at, 1)),
            }
        }
        runs
    }

    #[test]
    fn the_waveform_has_all_its_bars_at_every_size() {
        let ui = offscreen_window().unwrap();
        let scene = scene_named("now-waveform-light");
        for (w, h) in squares_and_wide() {
            show_scene(&ui, &scene, w, h).unwrap();
            let wave = Wave::at(w, h);
            let (scale, area) = (wave.scale, wave.area);
            let near = |found: u32, expected: f32| (found as f32 - expected).abs() <= 1.0;
            let (left, top, width, height) = wave.page;
            let axis = top as f32 + (area.1 + area.3 / 2.0) * scale;
            let middle = axis as u32;

            let none = waveform_of(&ui, &[], w, h);
            let full = waveform_of(&ui, &vec![1.0; wave.bars], w, h);
            let silent = waveform_of(&ui, &vec![0.0; wave.bars], w, h);
            // Above the line, and above a silent bar.
            let row = middle - (12.0 * scale) as u32;
            let bars = runs(left..left + width, |x| {
                none.pixel(x, row) != full.pixel(x, row)
            });
            assert_eq!(bars.len(), wave.bars, "{w}x{h}: {bars:?}");
            for (bar, (start, length)) in bars.iter().enumerate() {
                assert!(near(start - left, (area.0 + 9.0 * bar as f32) * scale));
                assert!(near(*length, 6.0 * scale), "{w}x{h}: {length}");
            }
            for (capture, tall) in [(&full, wave.high), (&silent, wave.low)] {
                let column = bars[0].0 + bars[0].1 / 2;
                let bar = runs(top..top + height, |y| {
                    none.pixel(column, y) != capture.pixel(column, y)
                });
                let [(start, length)] = bar[..] else {
                    panic!("{w}x{h}: {bar:?}");
                };
                assert!(near(length, tall * scale), "{w}x{h}: {length}");
                let centre = start as f32 + length as f32 / 2.0;
                assert!((centre - axis).abs() < 1.0, "{w}x{h}: {bar:?}");
            }
        }
    }

    #[test]
    fn the_waveform_line_is_drawn_at_every_size() {
        let ui = offscreen_window().unwrap();
        let scene = scene_named("now-waveform-dark");
        for (w, h) in squares_and_wide() {
            show_scene(&ui, &scene, w, h).unwrap();
            let line = waveform_of(&ui, &[], w, h);
            let wave = Wave::at(w, h);
            let (scale, area) = (wave.scale, wave.area);
            let x = wave.page.0 + ((area.0 + area.2 - 2.0) * scale) as u32;
            let top = wave.page.1 + ((area.1 + 2.0) * scale) as u32;
            let ground = luma(line.pixel(x, top));
            let lit = (top..top + (60.0 * scale) as u32)
                .filter(|&y| luma(line.pixel(x, y)) > ground + 150)
                .count();
            assert_eq!(lit as f32, scale.round().max(1.0), "{w}x{h}");
        }
    }

    #[test]
    fn the_waveform_and_the_bar_take_the_same_place() {
        let ui = offscreen_window().unwrap();
        let scene = scene_named("now-waveform-light");
        for (w, h) in squares_and_wide() {
            show_scene(&ui, &scene, w, h).unwrap();
            assert!(ui.get_wave_shown());
            let waveform = render_capture(&ui, w, h).unwrap();
            ui.set_wave_shown(false);
            let bar = render_capture(&ui, w, h).unwrap();
            let wave = Wave::at(w, h);
            let (scale, area) = (wave.scale, wave.area);
            let (left, top, ..) = wave.page;
            let across = |x: u32| {
                let x = (x as f32 - left as f32) / scale;
                (area.0 - 1.0..=area.0 + area.2 + 1.0).contains(&x)
            };
            let down = |y: u32| {
                let y = (y as f32 - top as f32) / scale;
                (area.1 - 1.0..=area.1 + area.3 + 1.0).contains(&y)
            };
            let changed: Vec<_> = (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .filter(|&(x, y)| waveform.pixel(x, y) != bar.pixel(x, y))
                .collect();
            assert!(!changed.is_empty());
            let outside = changed.iter().find(|(x, y)| !across(*x) || !down(*y));
            assert_eq!(outside, None, "{w}x{h}");
        }
    }

    #[test]
    fn a_tap_on_the_waveform_seeks_as_on_the_bar() {
        use melosik_core::{LmsAction, LmsRequest};
        // A tap at `x`, `y` from the corner of the waveform, on it or on the bar.
        let seek = |waveform: bool, x: f32, y: f32| {
            let ui = offscreen_window().unwrap();
            let scene = scene_named("now-waveform-light");
            show_scene(&ui, &scene, 720, 720).unwrap();
            ui.set_wave_shown(waveform);
            render_capture(&ui, 720, 720).unwrap();
            let sink = Rc::new(Sink::default());
            let at = scene.at;
            let model = Rc::new(RefCell::new(scene.model));
            wire_commands(&ui, model, sink.clone(), move || at);
            tap(&ui, WAVE.0 + x, WAVE.1 + y);
            let sent = sink.sent.borrow();
            match &sent[..] {
                [] => None,
                [
                    UiCommand::Lms(LmsRequest {
                        action: LmsAction::Seek(to),
                        ..
                    }),
                ] => Some(*to),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(
            seek(true, 248.0, 32.0),
            Some(Duration::from_millis(122_500))
        );
        // The edges of the area, between two bars, and above what can be touched.
        for (x, y) in [
            (1.0, 1.0),
            (494.0, 62.0),
            (124.0, 2.0),
            (187.0, 61.0),
            (248.0, -20.0),
        ] {
            assert_eq!(seek(true, x, y), seek(false, x, y), "{x} {y}");
            assert_eq!(seek(true, x, y).is_some(), y > 0.0, "{x} {y}");
        }
    }

    #[test]
    fn the_progress_changes_the_waveform_only_when_it_reaches_a_bar() {
        use slint::private_unstable_api::re_exports::PropertyTracker;
        let ui = offscreen_window().unwrap();
        let scene = scene_named("now-waveform-light");
        show_scene(&ui, &scene, 720, 720).unwrap();
        let tracker = Box::pin(PropertyTracker::<false>::default());
        let watch = || {
            tracker
                .as_ref()
                .evaluate(|| {
                    (
                        ui.get_wave_shown(),
                        ui.get_wave_heights(),
                        ui.get_wave_played(),
                    )
                })
                .2
        };
        let show = |s: u64| {
            let at = scene.at + Duration::from_secs(s);
            present(&ui, &scene.model, &scene.wall, at);
            ui.get_time().elapsed.to_string()
        };
        // A bar of this track lasts 4.4 s; the scene is 80 s in, the 19th bar 80.03 s.
        show(1);
        assert_eq!(watch(), 19);
        assert_eq!(show(2), "1:22");
        assert_eq!(show(4), "1:24");
        assert!(!tracker.is_dirty());
        assert_eq!(show(5), "1:25");
        assert!(tracker.is_dirty());
        assert_eq!(watch(), 20);
    }

    /// Thickness of each line across most of the square, brighter than what is just above it.
    fn rules(cap: &render::Capture) -> Vec<u32> {
        let side = cap.width.min(cap.height);
        let (x0, y0) = ((cap.width - side) / 2, (cap.height - side) / 2);
        let most = |same: &dyn Fn(u32) -> bool| {
            (x0..x0 + side).filter(|&x| same(x)).count() > side as usize * 3 / 5
        };
        (y0 + 1..y0 + side)
            .filter(|&y| most(&|x| luma(cap.pixel(x, y)) > luma(cap.pixel(x, y - 1))))
            .map(|y| {
                (y..y0 + side)
                    .take_while(|&below| most(&|x| cap.pixel(x, below) == cap.pixel(x, y)))
                    .count() as u32
            })
            .collect()
    }

    #[test]
    fn row_rules_are_drawn_at_every_size() {
        let ui = offscreen_window().unwrap();
        // The rows in view: the Add button below the alarms has lines of its own.
        let scenes = [
            // The two keys side by side above the rows are one line, as high as they are.
            ("queue", 1, 5),
            ("browse", 0, 3),
            ("browse-albums-list", 0, 6),
            ("alarms", 0, 3),
        ];
        for (name, above, rows) in scenes {
            let scene = scenes::all().into_iter().find(|s| s.name == name).unwrap();
            for (w, h) in squares() {
                show_scene(&ui, &scene, w, h).unwrap();
                let drawn = rules(&render_capture(&ui, w, h).unwrap());
                // One design pixel in whole physical pixels, never none.
                let expected = (w.min(h) as f32 / 720.0).round().max(1.0) as u32;
                assert_eq!(
                    drawn.get(above..above + rows),
                    Some(&vec![expected; rows][..]),
                    "{name} {w}x{h}: {drawn:?}"
                );
            }
        }
    }

    /// The ring screen is opaque: whatever lies beneath, it draws the same pixels, and the
    /// page and the menu are left as they were. Only the volume banner shows above it.
    #[test]
    fn the_ring_screen_covers_every_page_and_the_menu() {
        let ui = offscreen_window().unwrap();
        let mut rung = Vec::new();
        for name in [
            "clock-day",
            "now-playing",
            "menu",
            "menu-volume",
            "now-error-banner",
        ] {
            let below = capture_of(&ui, name);
            let (page, menu) = (ui.get_page(), ui.get_menu_open());
            ui.set_ringing(true);
            let over = render_capture(&ui, 720, 720).unwrap().pixels;
            assert_ne!(below, over, "{name}");
            assert_eq!((ui.get_page(), ui.get_menu_open()), (page, menu), "{name}");
            rung.push(over);
            ui.set_ringing(false);
            let after = render_capture(&ui, 720, 720).unwrap().pixels;
            assert_eq!(below, after, "{name} after the ring");
        }
        // The rows under the banner, which `menu-volume` shows.
        let under = 76 * 720;
        assert!(rung.windows(2).all(|w| w[0][under..] == w[1][under..]));
        assert_ne!(rung[3][..under], rung[2][..under]);
    }

    #[test]
    fn the_ring_screen_swallows_the_touches_of_the_page() {
        assert_eq!(taps_through("ringing-fr"), 0);
    }

    #[test]
    fn snooze_and_stop_reach_the_sink_and_the_alarm_closes_the_screen() {
        let ui = offscreen_window().unwrap();
        let mut model = Model::new(Lang::En, "lms");
        model.apply(
            &melosik_core::UiUpdate::AlarmRinging(Some(melosik_core::Ringing {
                id: "1".into(),
                sound: melosik_core::RingSound::Server,
            })),
            Duration::ZERO,
        );
        let wall = scenes::all()[0].wall;
        present(&ui, &model, &wall, Duration::ZERO);
        render_capture(&ui, 720, 720).unwrap();
        assert!(ui.get_ringing());
        let model = Rc::new(RefCell::new(model));
        let sink = Rc::new(Sink::default());
        wire_commands(&ui, model.clone(), sink.clone(), || Duration::ZERO);
        // Centers of the Snooze and Stop blocks at scale 1.
        tap(&ui, 360.0, 360.0);
        tap(&ui, 360.0, 588.0);
        assert_eq!(
            *sink.sent.borrow(),
            [UiCommand::Snooze, UiCommand::StopAlarm]
        );
        assert_eq!(ui.get_page(), Page::Clock);
        assert!(
            ui.get_ringing(),
            "the alarm, not the tap, closes the screen"
        );

        sink.full.set(true);
        tap(&ui, 360.0, 360.0);
        tap(&ui, 360.0, 588.0);
        assert_eq!(sink.sent.borrow().len(), 2);
        assert!(ui.get_ringing());

        model
            .borrow_mut()
            .apply(&melosik_core::UiUpdate::AlarmRinging(None), Duration::ZERO);
        present(&ui, &model.borrow(), &wall, Duration::ZERO);
        assert!(!ui.get_ringing());
    }

    #[test]
    fn a_key_with_nothing_to_act_on_sends_nothing() {
        let ui = offscreen_window().unwrap();
        let model = Rc::new(RefCell::new(Model::new(Lang::En, "lms")));
        let sink = Rc::new(Sink {
            full: std::cell::Cell::new(true),
            ..Default::default()
        });
        wire_commands(&ui, model.clone(), sink.clone(), || Duration::ZERO);
        ui.invoke_seek(0.5);
        assert_eq!(
            model.borrow().transport_failure(),
            None,
            "no request was refused"
        );
    }
}
