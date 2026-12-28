//! The touches of the Night page and of its time sheet, whose held keys repeat with those of
//! the alarm editor.

use std::cell::RefCell;
use std::rc::Rc;

use melosik_core::CommandSink;
use slint::ComponentHandle;

use crate::AppWindow;
use crate::view::Model;

pub(crate) fn wire(ui: &AppWindow, model: Rc<RefCell<Model>>, sink: Rc<dyn CommandSink>) {
    // Refused, the mode in force stays shown and the tap can be repeated.
    let (m, s) = (model.clone(), sink.clone());
    ui.on_choose_night_mode(move |choice| {
        if let Some(command) = m.borrow().night_choose(choice) {
            let _ = s.send(command);
        }
    });
    let weak = ui.as_weak();
    let touch = Rc::new(move |act: &dyn Fn(&mut Model)| {
        let mut model = model.borrow_mut();
        act(&mut model);
        if let Some(ui) = weak.upgrade() {
            ui.set_night_page(model.night_page_view());
        }
    });
    let t = touch.clone();
    ui.on_night_sheet_open(move |end| t(&|model| model.night_sheet_open(end)));
    let t = touch.clone();
    ui.on_night_sheet_close(move || t(&Model::night_sheet_close));
    // Refused, the sheet stays with its time.
    ui.on_night_sheet_done(move || {
        touch(&|model| {
            if model
                .night_sheet_change()
                .is_none_or(|command| sink.send(command).is_ok())
            {
                model.night_sheet_close();
            }
        });
    });
}
