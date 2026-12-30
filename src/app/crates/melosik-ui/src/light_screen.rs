//! The touches of the Brightness page: the screen follows the finger, the setting its release.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use melosik_core::{CommandSink, UiCommand};
use slint::{ComponentHandle, Timer, TimerMode};

use crate::view::{Model, PREVIEW_GAP, Slider};
use crate::{AppWindow, offer_until_taken};

/// Sends what the page owes, in order. A level or the end of a preview lost on a full queue
/// would leave the screen lit at a level nobody chose.
#[derive(Clone)]
pub(crate) struct LightSink {
    model: Rc<RefCell<Model>>,
    sink: Rc<dyn CommandSink>,
    retry: Rc<Timer>,
}

impl LightSink {
    pub(crate) fn new(model: Rc<RefCell<Model>>, sink: Rc<dyn CommandSink>) -> Self {
        Self {
            model,
            sink,
            retry: Rc::default(),
        }
    }

    pub(crate) fn flush(&self) {
        let (model, sink) = (self.model.clone(), self.sink.clone());
        offer_until_taken(&self.retry, move || {
            loop {
                let next = model.borrow().light_next();
                let Some(next) = next else { return true };
                if sink.send(next).is_err() {
                    return false;
                }
                model.borrow_mut().light_sent();
            }
        });
    }

    /// A preview the queue refuses is not kept: the next one says more.
    fn preview(&self, at: Duration) {
        let due = self.model.borrow().light_preview_due(at);
        if let Some(percent) = due
            && self
                .sink
                .send(UiCommand::PreviewLight(Some(percent)))
                .is_ok()
        {
            self.model.borrow_mut().light_previewed(at, percent);
        }
    }
}

pub(crate) fn wire(ui: &AppWindow, light: LightSink, clock: Rc<dyn Fn() -> Duration>) {
    let (weak, model) = (ui.as_weak(), light.model.clone());
    let touch = Rc::new(move |act: &dyn Fn(&mut Model)| {
        let mut model = model.borrow_mut();
        act(&mut model);
        if let Some(ui) = weak.upgrade() {
            ui.set_brightness(model.brightness_view());
        }
    });
    let follow = Rc::new(Timer::default());
    let (t, l, c) = (touch.clone(), light.clone(), clock.clone());
    ui.on_brightness_press(move |night, at_width| {
        let slider = if night { Slider::Night } else { Slider::Day };
        t(&|model| model.light_press(slider, at_width));
        l.preview(c());
        let (l, c, weak) = (l.clone(), c.clone(), Rc::downgrade(&follow));
        // The last step of a finger that stops comes less than a gap after the one before it.
        follow.start(TimerMode::Repeated, PREVIEW_GAP, move || {
            if l.model.borrow().light_dragged() {
                l.preview(c());
            } else if let Some(timer) = weak.upgrade() {
                timer.stop();
            }
        });
    });
    let (t, l) = (touch.clone(), light.clone());
    ui.on_brightness_step(move |night, by| {
        let slider = if night { Slider::Night } else { Slider::Day };
        t(&|model| model.light_step(slider, by));
        l.flush();
    });
    let (t, l) = (touch.clone(), light.clone());
    ui.on_brightness_move(move |at_width| {
        t(&|model| model.light_move(at_width));
        l.preview(clock());
    });
    let (t, l) = (touch.clone(), light.clone());
    ui.on_brightness_release(move || {
        t(&Model::light_release);
        l.flush();
    });
    let l = light.clone();
    ui.on_brightness_cancel(move || {
        touch(&Model::light_let_go);
        l.flush();
    });
    let l = light.clone();
    ui.on_brightness_flush(move || l.flush());
    // Refused, the switch keeps its side and the tap can be repeated.
    ui.on_brightness_follow(move || {
        let toggle = light.model.borrow().light_toggle_follow();
        if let Some(command) = toggle {
            let _ = light.sink.send(command);
        }
    });
}
