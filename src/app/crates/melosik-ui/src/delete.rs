//! The wiring of the alarm rows moved aside and of the question their Delete key opens.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::ComponentHandle;

use crate::{AppWindow, CommandSink, Model};

pub(crate) fn show(ui: &AppWindow, model: &Model, at: Duration) {
    ui.set_alarm_swipe(model.swipe_view());
    ui.set_confirm(model.delete_view(at));
}

pub(crate) fn wire(
    ui: &AppWindow,
    model: Rc<RefCell<Model>>,
    sink: Rc<dyn CommandSink>,
    clock: Rc<impl Fn() -> Duration + 'static>,
) {
    let weak = ui.as_weak();
    let change = Rc::new(move |edit: &mut dyn FnMut(&mut Model)| {
        let mut model = model.borrow_mut();
        edit(&mut model);
        if let Some(ui) = weak.upgrade() {
            show(&ui, &model, clock());
        }
    });
    let c = change.clone();
    ui.on_alarm_swiped(move |row, dx, dy| {
        if let Ok(row) = usize::try_from(row) {
            c(&mut |m| m.row_moved(row, dx, dy));
        }
    });
    let c = change.clone();
    ui.on_alarm_swipe_released(move || c(&mut Model::row_released));
    let c = change.clone();
    ui.on_alarm_tapped(move |row, dx, dy| {
        let mut taken = false;
        if let Ok(row) = usize::try_from(row) {
            c(&mut |m| taken = m.row_tapped(row, dx, dy));
        }
        taken
    });
    let c = change.clone();
    ui.on_alarm_elsewhere(move || c(&mut Model::row_close));
    let c = change.clone();
    ui.on_alarm_delete(move |row| {
        if let Ok(row) = usize::try_from(row) {
            c(&mut |m| m.delete_ask(row));
        }
    });
    let c = change.clone();
    ui.on_editor_delete(move || c(&mut Model::editor_delete));
    let c = change.clone();
    ui.on_confirm_cancel(move || c(&mut Model::delete_close));
    ui.on_confirm_ok(move || {
        change(&mut |m| {
            if let Some(command) = m.delete_confirm()
                && sink.send(command).is_err()
            {
                m.delete_refused();
            }
        });
    });
}
