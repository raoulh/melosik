//! Brings back the touches of the date and time pages and sends what they ask.

use std::cell::RefCell;
use std::rc::Rc;

use melosik_core::{ClockField, CommandSink, TimeFormat};
use slint::ComponentHandle;

use crate::editor::{REPEAT_TICK, Repeat};
use crate::view::Model;
use crate::{AppWindow, DateTimeData, TimeField, ZonesData, kept_rows, offer_until_taken, written};

/// Gives the list of cities the local time of a zone, or nothing for one that has no rules.
/// `at` must not touch the model: the window asks while it lays a page out.
pub fn wire_zone_times(ui: &AppWindow, at: impl Fn(&str) -> Option<(u8, u8)> + 'static) {
    ui.on_zone_time(move |zone, _, twelve| {
        let format = if twelve {
            TimeFormat::H12
        } else {
            TimeFormat::H24
        };
        at(&zone)
            .map(|(hour, minute)| written::clock_time(format, hour, minute).to_string())
            .unwrap_or_default()
            .into()
    });
}

pub(crate) fn show(ui: &AppWindow, model: &Model) {
    ui.set_date_time(model.date_time_view());
    let zones = model.zones_view();
    ui.set_zones(ZonesData {
        regions: kept_rows(ui.get_zones().regions, zones.regions),
        ..zones
    });
}

fn field(field: TimeField) -> ClockField {
    match field {
        TimeField::Hour => ClockField::Hour,
        TimeField::Minute => ClockField::Minute,
        TimeField::Day => ClockField::Day,
        TimeField::Month => ClockField::Month,
        TimeField::Year => ClockField::Year,
    }
}

pub(crate) fn wire(ui: &AppWindow, model: Rc<RefCell<Model>>, sink: Rc<dyn CommandSink>) {
    let weak = ui.as_weak();
    let shared = model.clone();
    let change = move |edit: &dyn Fn(&mut Model) -> bool| {
        let mut model = shared.borrow_mut();
        if edit(&mut model)
            && let Some(ui) = weak.upgrade()
        {
            show(&ui, &model);
        }
    };
    let c = change.clone();
    ui.on_watch_clock(move |on| {
        c(&|m| {
            m.clock_watch(on);
            true
        });
    });
    let c = change.clone();
    ui.on_toggle_network_time(move || c(&Model::network_time_toggle));
    let c = change.clone();
    ui.on_choose_utc(move || c(&Model::utc_choose));
    let c = change.clone();
    ui.on_choose_city(move |row| {
        c(&|m| usize::try_from(row).is_ok_and(|row| m.city_choose(row)));
    });
    let (weak, shared) = (ui.as_weak(), model.clone());
    ui.on_open_region(move |row| {
        let mut model = shared.borrow_mut();
        let opened = usize::try_from(row).is_ok_and(|row| model.region_open(row));
        if let (true, Some(ui)) = (opened, weak.upgrade()) {
            show(&ui, &model);
            ui.set_cities(model.cities_view());
        }
    });
    wire_flush(ui, model.clone(), sink.clone());
    wire_keys(ui, model, sink);
}

/// All the commands but the steps are owed, in their order.
fn wire_flush(ui: &AppWindow, model: Rc<RefCell<Model>>, sink: Rc<dyn CommandSink>) {
    let weak = ui.as_weak();
    let owed = Rc::default();
    ui.on_clock_flush(move || {
        let (weak, model, sink) = (weak.clone(), model.clone(), sink.clone());
        offer_until_taken(&owed, move || {
            let mut model = model.borrow_mut();
            while let Some(command) = model.clock_next() {
                if sink.send(command).is_err() {
                    return false;
                }
                model.clock_sent();
            }
            if let Some(ui) = weak.upgrade() {
                // The window sees the next command as a change only from there.
                ui.set_date_time(DateTimeData {
                    due: false,
                    ..ui.get_date_time()
                });
            }
            true
        });
    });
}

/// A step the queue refuses is dropped: the clock shown has not moved, and the next one comes.
fn wire_keys(ui: &AppWindow, model: Rc<RefCell<Model>>, sink: Rc<dyn CommandSink>) {
    let weak = ui.as_weak();
    // Whether the key still acts.
    let step = Rc::new(move |field: ClockField, up: bool, times: u32| {
        let shown = weak.upgrade().is_some_and(|ui| ui.get_clock_keys());
        let Some(command) = model.borrow().clock_step(field, up).filter(|_| shown) else {
            return false;
        };
        for _ in 0..times {
            let _ = sink.send(command.clone());
        }
        true
    });
    let timer = Rc::new(slint::Timer::default());
    let release = timer.clone();
    ui.on_clock_release(move || release.stop());
    ui.on_clock_press(move |key, up| {
        let field = field(key);
        timer.stop();
        if !step(field, up, 1) {
            return;
        }
        let mut repeat = Repeat::default();
        let (step, held) = (step.clone(), Rc::downgrade(&timer));
        timer.start(slint::TimerMode::Repeated, REPEAT_TICK, move || {
            if !step(field, up, repeat.tick())
                && let Some(timer) = held.upgrade()
            {
                timer.stop();
            }
        });
    });
}
