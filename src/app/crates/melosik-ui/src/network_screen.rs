//! Brings back the touches of the network page and sends what it asks.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{CommandSink, Watch};
use slint::ComponentHandle;

use crate::view::Model;
use crate::{AppWindow, NetworkData, kept_rows, keyboard_screen, offer_until_taken};

/// Sends the commands of the network page, all of them owed and in their order.
#[derive(Clone)]
pub(crate) struct NetworkSink {
    ui: slint::Weak<AppWindow>,
    model: Rc<RefCell<Model>>,
    sink: Rc<dyn CommandSink>,
    clock: Rc<dyn Fn() -> Duration>,
    owed: Rc<slint::Timer>,
}

impl NetworkSink {
    pub(crate) fn new(
        ui: &AppWindow,
        model: Rc<RefCell<Model>>,
        sink: Rc<dyn CommandSink>,
        clock: Rc<dyn Fn() -> Duration>,
    ) -> Self {
        Self {
            ui: ui.as_weak(),
            model,
            sink,
            clock,
            owed: Rc::default(),
        }
    }

    /// Must not be called while the model is borrowed.
    pub(crate) fn flush(&self) {
        if !self.model.borrow().network_due() {
            return;
        }
        let (ui, model) = (self.ui.clone(), self.model.clone());
        let (sink, clock) = (self.sink.clone(), self.clock.clone());
        offer_until_taken(&self.owed, move || {
            let mut model = model.borrow_mut();
            while let Some(command) = model.network_next(clock()).cloned() {
                if sink.send(command).is_err() {
                    break;
                }
                model.network_sent();
            }
            let empty = !model.network_due();
            if empty && let Some(ui) = ui.upgrade() {
                // The window sees the next command as a change only from there.
                ui.set_network(NetworkData {
                    due: false,
                    ..ui.get_network()
                });
            }
            empty
        });
    }
}

/// The page left, the first start still has its say.
pub(crate) fn left(shown: NetworkData, model: &Model) -> NetworkData {
    let fresh = model.network_entering();
    NetworkData {
        done: false,
        wanted: fresh.wanted,
        first: fresh.first,
        due: fresh.due,
        ..shown
    }
}

pub(crate) fn show(ui: &AppWindow, model: &Model, at: Duration) {
    let mut data = if ui.get_sliding() {
        model.network_entering()
    } else {
        model.network_view(at)
    };
    data.rows = kept_rows(ui.get_network().rows, data.rows);
    ui.set_network(data);
}

pub(crate) fn wire(ui: &AppWindow, commands: NetworkSink) {
    let weak = ui.as_weak();
    let flush = commands.clone();
    let touch = Rc::new(move |act: &dyn Fn(&mut Model, Duration)| {
        let Some(ui) = weak.upgrade() else { return };
        let at = (commands.clock)();
        {
            let mut model = commands.model.borrow_mut();
            act(&mut model, at);
            keyboard_screen::show(&ui, &model, at);
        }
        commands.flush();
    });
    ui.on_network_flush(move || flush.flush());
    let t = touch.clone();
    ui.on_network_entered(move || t(&|_, _| ()));
    let t = touch.clone();
    ui.on_network_pick(move |index| {
        if let Ok(index) = usize::try_from(index) {
            t(&|model, at| model.network_pick(index, at));
        }
    });
    let t = touch.clone();
    ui.on_network_main(move || t(&Model::network_main));
    let t = touch.clone();
    ui.on_network_other(move || t(&Model::network_other));
    let t = touch.clone();
    ui.on_network_hold(move |on| t(&|model, at| model.network_held(on, at)));
    let t = touch.clone();
    ui.on_watch_networks(move |level| {
        let watch = match level {
            0 => Watch::Nothing,
            1 => Watch::State,
            _ => Watch::Networks,
        };
        t(&|model, _| model.network_watch(watch));
    });
    ui.on_network_back(move || {
        let leaves = std::cell::Cell::new(false);
        touch(&|model, at| leaves.set(model.network_back(at)));
        leaves.get()
    });
}
