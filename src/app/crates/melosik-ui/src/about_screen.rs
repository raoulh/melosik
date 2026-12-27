//! Shows About and the pages under it, and opens the text of a licence.

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::view::Model;
use crate::{AboutData, AppWindow, InfoData, LicencesData, kept_rows};

pub(crate) fn wire(ui: &AppWindow, model: Rc<RefCell<Model>>) {
    let weak = ui.as_weak();
    ui.on_open_licence(move |row| {
        let row = usize::try_from(row).ok();
        let text = row.and_then(|row| model.borrow().licence_text(row));
        if let (Some(ui), Some(text)) = (weak.upgrade(), text) {
            ui.set_licence(text);
        }
    });
}

pub(crate) fn show(ui: &AppWindow, model: &Model) {
    let about = model.about_view();
    ui.set_about(AboutData {
        lines: kept_rows(ui.get_about().lines, about.lines),
        ..about
    });
    let info = model.info_view();
    ui.set_network_info(InfoData {
        pairs: kept_rows(ui.get_network_info().pairs, info.pairs),
        ..info
    });
    let licences = model.licences_view();
    ui.set_licences(LicencesData {
        rows: kept_rows(ui.get_licences().rows, licences.rows),
        ..licences
    });
}
