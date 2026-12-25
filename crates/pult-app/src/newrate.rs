//! What the window says of a device that comes back in another format: the setting in the options,
//! and the question while pult is set to ask.

use eframe::egui::{Align, Button, Id, Layout, Modal, RichText, Ui, vec2};
use pult_core::newrate::{OnNewRate, RateQuestion};

use crate::theme::Theme;

/// Above the choices of the setting.
pub const SETTING_LABEL: &str = "When a device comes back at another sample rate";
/// The button that lets the device stay away.
pub const DECLINE_LABEL: &str = "Leave it away";

/// The words of a choice, which a screen reader and a test sheet go by.
#[must_use]
pub const fn label(on: OnNewRate) -> &'static str {
    match on {
        OnNewRate::Rebuild => "Let it play on",
        OnNewRate::Ask => "Ask me",
        OnNewRate::Refuse => "Wait until it is set back",
    }
}

/// The words of the yes to `asked`.
#[must_use]
pub fn accept_label(asked: &RateQuestion) -> String {
    format!("Use it at {} Hz", asked.now.rate)
}

/// The yes to a question that got a no before, in the options.
#[must_use]
pub fn retake_label(asked: &RateQuestion) -> String {
    format!("Use {} at {} Hz after all", asked.label, asked.now.rate)
}

/// Draws the choice; returns a new one.
pub fn setting(ui: &mut Ui, on: OnNewRate) -> Option<OnNewRate> {
    let p = &Theme::current().palette;
    ui.label(RichText::new(SETTING_LABEL).color(p.text));
    let mut chosen = None;
    for one in OnNewRate::ALL {
        if ui.radio(one == on, label(one)).clicked() && one != on {
            chosen = Some(one);
        }
    }
    let note = "Belongs to the profile: save it to keep the choice.";
    ui.label(RichText::new(note).size(12.5).color(p.text_dim));
    chosen
}

/// Asks whether to take the device of `asked` as it is now. `None` while nobody answered; Escape
/// or a click beside the dialog leaves the device away.
pub fn ask(ui: &mut Ui, asked: &RateQuestion) -> Option<bool> {
    let p = &Theme::current().palette;
    let mut answer = None;
    let modal = Modal::new(Id::unique("new-rate")).show(ui.ctx(), |ui| {
        ui.set_width(420.0);
        ui.spacing_mut().item_spacing.y = 10.0;
        let title = format!("{} is back at another rate", asked.label);
        ui.label(RichText::new(title).size(16.0).color(p.text));
        let words = format!("It runs at {}. {}", asked.difference(), asked.consequence());
        ui.label(RichText::new(words).size(12.5).color(p.text_dim));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let size = vec2(110.0, 28.0);
            let accept = Button::new(RichText::new(accept_label(asked)).color(p.text));
            if ui.add(accept.min_size(size)).clicked() {
                answer = Some(true);
            }
            let decline = Button::new(RichText::new(DECLINE_LABEL).color(p.text_dim));
            if ui.add(decline.min_size(size)).clicked() {
                answer = Some(false);
            }
        });
    });
    if answer.is_none() && modal.should_close() {
        answer = Some(false);
    }
    answer
}
