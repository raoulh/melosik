//! Brings back the touches of the LMS server page and of the Clock without a server.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{CommandSink, ServerCommand, UiCommand};
use slint::ComponentHandle;

use crate::view::Model;
use crate::{AppWindow, keyboard_screen};

pub(crate) fn wire(
    ui: &AppWindow,
    model: Rc<RefCell<Model>>,
    sink: Rc<dyn CommandSink>,
    clock: Rc<dyn Fn() -> Duration>,
) {
    let weak = ui.as_weak();
    let touch_sink = sink.clone();
    // The borrow ends with the touch: what the page does next reaches the model again.
    let touch = Rc::new(move |act: &dyn Fn(&mut Model) -> Option<UiCommand>| {
        let Some(ui) = weak.upgrade() else { return };
        let mut model = model.borrow_mut();
        if let Some(command) = act(&mut model)
            && touch_sink.send(command).is_err()
        {
            model.server_refused();
        }
        keyboard_screen::show(&ui, &model, clock());
    });
    let t = touch.clone();
    ui.on_server_pick(move |index| {
        if let Ok(index) = usize::try_from(index) {
            t(&|model| model.server_pick(index));
        }
    });
    let t = touch.clone();
    ui.on_server_main(move || t(&Model::server_main));
    let t = touch.clone();
    ui.on_server_other(move || t(&Model::server_other));
    let t = touch.clone();
    ui.on_server_entry(move || {
        t(&|model| {
            model.server_entry();
            None
        });
    });
    ui.on_server_back(move || {
        let leaves = std::cell::Cell::new(false);
        touch(&|model| {
            let (leave, command) = model.server_back();
            leaves.set(leave);
            command
        });
        leaves.get()
    });
    // A refused search leaves the countdown shown, and the tap can be repeated.
    ui.on_search_server(move || {
        let _ = sink.send(UiCommand::Server(ServerCommand::Search));
    });
}
