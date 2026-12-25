//! Channel strips: draws a [`Strip`] of the layout, an input strip or a bus (master) strip.
//!
//! Every strip has the same zones from top to bottom, so faders and meters of all strips line
//! up: name, pan (or device on a bus), bus assignment, filters and polarity, gate and compressor
//! (or the switch of the equalizer on a bus), mute/solo, fader with meter, readout.
//! The elements of a strip say which control goes into which zone and what it is bound to.

use std::fmt::Write as _;

use eframe::egui::{
    Align, Align2, Color32, CornerRadius, Label, Layout, Rect, RichText, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, pos2, vec2,
};

use super::dial::labelled;
use super::fader::fader;
use super::knob::{format_pan, knob};
use super::meter::{MeterState, meter, meter_scale};
use super::scale::format_db;
use super::toggle::{Role, toggle};
use crate::binding::{Binding, BusParam, InputParam, Value, Values};
use crate::layout::{Control, Element, Meters, Owner, Place, Strip, StripStyle, Zone};
use crate::theme::Theme;
use pult_core::view::{
    Action, BusView, GAIN_RANGE_DB, InputView, MixMode, MixerView, Rec, RecordingView, SourceKind,
};

const HEADER_HEIGHT: f32 = 38.0;
const PAN_HEIGHT: f32 = 58.0;
const ASSIGN_ROW_HEIGHT: f32 = 22.0;
const ASSIGN_PER_ROW: usize = 3;
const FILTER_HEIGHT: f32 = 54.0;
const DYNAMICS_HEIGHT: f32 = 64.0;
const DIAL_SIZE: f32 = 26.0;
const MUTE_SOLO_HEIGHT: f32 = 30.0;
const READOUT_HEIGHT: f32 = 42.0;
/// How many lines of members the strip of a VCA has room for.
const MEMBERS_SHOWN: usize = 4;
/// Below this the fader is too short to use. The strip does not scroll up and down: a window too
/// small even for this cuts it off at the bottom.
pub const MIN_FADER_HEIGHT: f32 = 100.0;

/// Zones of one strip, shared by all strips of a console.
#[derive(Clone, Copy, Debug)]
pub struct Zones {
    header: Rect,
    pan: Rect,
    assign: Rect,
    filter: Rect,
    dynamics: Rect,
    mute_solo: Rect,
    fader: Rect,
    readout: Rect,
}

impl Zones {
    /// Cuts a strip `rect` into zones; `buses` sets the rows of the assignment zone.
    #[must_use]
    pub fn new(rect: Rect, buses: usize) -> Self {
        let pad = Theme::current().metrics.strip_pad;
        let inner = rect.shrink(pad);
        let rows = buses.div_ceil(ASSIGN_PER_ROW).max(1);
        #[allow(clippy::cast_precision_loss)]
        let assign_height = rows as f32 * ASSIGN_ROW_HEIGHT + 6.0;
        let fixed = HEADER_HEIGHT
            + PAN_HEIGHT
            + assign_height
            + FILTER_HEIGHT
            + DYNAMICS_HEIGHT
            + MUTE_SOLO_HEIGHT
            + READOUT_HEIGHT;
        let fader_height = (inner.height() - fixed).max(MIN_FADER_HEIGHT);
        let mut y = inner.top();
        let mut take = |height: f32| {
            let zone = Rect::from_x_y_ranges(inner.x_range(), y..=y + height);
            y += height;
            zone
        };
        let header = take(HEADER_HEIGHT);
        let pan = take(PAN_HEIGHT);
        let assign = take(assign_height);
        let filter = take(FILTER_HEIGHT);
        let dynamics = take(DYNAMICS_HEIGHT);
        let mute_solo = take(MUTE_SOLO_HEIGHT);
        let fader = take(fader_height);
        let readout = take(READOUT_HEIGHT);
        Self {
            header,
            pan,
            assign,
            filter,
            dynamics,
            mute_solo,
            fader,
            readout,
        }
    }

    /// Height the console needs for strips over `buses` with the shortest usable fader, with the
    /// gaps above and below them.
    #[must_use]
    pub fn min_height(buses: usize) -> f32 {
        let pad = Theme::current().metrics.strip_pad;
        let gap = Theme::current().metrics.strip_gap;
        let rows = buses.div_ceil(ASSIGN_PER_ROW).max(1);
        #[allow(clippy::cast_precision_loss)]
        let assign = rows as f32 * ASSIGN_ROW_HEIGHT + 6.0;
        2.0 * gap
            + 2.0 * pad
            + HEADER_HEIGHT
            + PAN_HEIGHT
            + assign
            + FILTER_HEIGHT
            + DYNAMICS_HEIGHT
            + MUTE_SOLO_HEIGHT
            + MIN_FADER_HEIGHT
            + READOUT_HEIGHT
    }

    /// The rect of `zone`.
    #[must_use]
    pub fn rect(&self, zone: Zone) -> Rect {
        match zone {
            Zone::Header => self.header,
            Zone::Pan => self.pan,
            Zone::Assign => self.assign,
            Zone::Filter => self.filter,
            Zone::Dynamics => self.dynamics,
            Zone::MuteSolo => self.mute_solo,
            Zone::Fader => self.fader,
            Zone::Readout => self.readout,
            Zone::Info => self.pan.union(self.assign),
        }
    }
}

/// What hovering the kind of a program input tells. pult cannot silence the program itself: muting it in Windows silences
/// what pult takes from it too (measured), so the user gives it an output of its own.
pub const PROGRAM_HINT: &str = "Windows plays this program too, next to pult\n\
    heard twice? give it an output you do not hear:\n\
    1. Windows Settings > System > Sound > Volume mixer\n\
    2. open the program in the list under Apps\n\
    3. Output device: one that nothing is connected to\n\
    do not mute it there: pult would get silence";

/// What the record button says on hover while nothing is recorded.
const RECORD_HINT: &str =
    "records what the bus plays\nright click: every input into a file of its own";

/// What the record button says on hover while its bus is recorded.
fn recorded_into(recording: &RecordingView) -> String {
    let mut text = format!("records into {}", recording.file);
    if recording.missing_s > 0.0 {
        let _ = write!(
            text,
            "\n{:.2} s in it are silence: the disk was too slow",
            recording.missing_s
        );
    }
    text
}

/// The widths of a row of three buttons or more that share `room`: each its text and the same
/// margin. `None` for fewer, which have room enough, and when something else stands in the row.
fn text_widths(ui: &Ui, parts: &[Element], room: f32) -> Option<Vec<f32>> {
    if parts.len() < 3 {
        return None;
    }
    let mut widths = Vec::with_capacity(parts.len());
    for part in parts {
        let Control::Toggle { text, .. } = &part.control else {
            return None;
        };
        let font = Theme::label_font(11.0);
        let text = ui
            .painter()
            .layout_no_wrap(text.clone(), font, Color32::WHITE);
        widths.push(text.size().x);
    }
    #[allow(clippy::cast_precision_loss)]
    let margin = (room - widths.iter().sum::<f32>()) / widths.len().max(1) as f32;
    Some(widths.into_iter().map(|width| width + margin).collect())
}

/// Runs `add` in a child of `ui` confined to `rect`.
fn within<R>(ui: &mut Ui, rect: Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    // A child, not a scope: the strip has its rect already, nothing more is allocated in `ui`.
    add(&mut ui.new_child(UiBuilder::new().max_rect(rect).layout(layout)))
}

fn strip_frame(ui: &Ui, rect: Rect, fill: Color32, zones: &Zones) {
    let theme = Theme::current();
    let p = &theme.palette;
    let painter = ui.painter();
    let radius = CornerRadius::same(theme.metrics.radius);
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, p.line), StrokeKind::Inside);
    // Hairlines between the zones above the fader.
    for y in [zones.header.bottom(), zones.mute_solo.bottom()] {
        let y = y.round() + 0.5;
        painter.line_segment(
            [pos2(rect.left() + 1.0, y), pos2(rect.right() - 1.0, y)],
            (1.0, p.line),
        );
    }
}

/// The owner's `name` over its detail; hovering it tells the `full` name behind a label, hovering the detail the `hint`.
fn header(
    ui: &mut Ui,
    zone: Rect,
    name: &str,
    full: &str,
    detail: &str,
    missing: bool,
    hint: Option<&str>,
) {
    let p = &Theme::current().palette;
    within(ui, zone, Layout::top_down(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let shown =
            ui.add(Label::new(RichText::new(name).size(12.5).color(p.text).strong()).truncate());
        if name != full {
            shown.on_hover_text(full);
        }
        let (text, color) = if missing {
            ("missing", p.mute)
        } else {
            (detail, p.text_dim)
        };
        let shown = ui.add(Label::new(RichText::new(text).size(9.5).color(color)).truncate());
        if let Some(hint) = hint {
            shown.on_hover_text(hint);
        }
    });
}

fn readout(ui: &Ui, zone: Rect, gain_db: f32, note: Option<(String, Color32)>) {
    let theme = Theme::current();
    let p = &theme.palette;
    let painter = ui.painter();
    let field = Rect::from_min_size(zone.min + vec2(0.0, 6.0), vec2(zone.width(), 18.0));
    painter.rect_filled(
        field,
        CornerRadius::same(theme.metrics.radius_small),
        p.well,
    );
    painter.text(
        field.center(),
        Align2::CENTER_CENTER,
        format!("{} dB", format_db(gain_db)),
        Theme::value_font(11.0),
        p.text,
    );
    if let Some((text, color)) = note {
        painter.text(
            pos2(field.center().x, field.bottom() + 9.0),
            Align2::CENTER_CENTER,
            text,
            Theme::value_font(9.0),
            color,
        );
    }
}

/// The line under the readout that names who mutes a strip; cut off, it says all of it on hover.
/// Its place is made even with nothing to say: a line that comes and goes would change the ids of
/// everything drawn after it, and take a fader out of the hand.
fn muted_line(ui: &mut Ui, zone: Rect, by: Option<&str>) {
    let line = Rect::from_min_size(zone.min + vec2(0.0, 26.0), vec2(zone.width(), 14.0));
    within(ui, line, Layout::top_down(Align::Center), |ui| {
        if let Some(by) = by {
            let text = RichText::new(by).font(Theme::value_font(9.0));
            let color = Theme::current().palette.mute;
            ui.add(Label::new(text.color(color)).truncate());
        }
    });
}

/// Whether the device or program behind `owner` is there; an owner the view lacks is not.
fn present(view: &MixerView, owner: Owner) -> bool {
    match owner {
        Owner::Input(index) => view.inputs.get(index).is_some_and(|i| i.present),
        Owner::Bus(index) => view.buses.get(index).is_some_and(|b| b.present),
        Owner::Vca(index) => index < view.vcas.len(),
    }
}

/// Draws `strip` into `rect` with the values of this frame; returns what the user changed.
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    strip: &Strip,
    values: &mut Values<'_>,
    meters: &mut Meters,
    now: f64,
) -> Vec<Action> {
    let theme = Theme::current();
    let (p, m) = (&theme.palette, &theme.metrics);
    let view = values.view();
    let zones = Zones::new(rect, view.buses.len());
    let fill = match strip.style {
        StripStyle::Input => p.surface,
        StripStyle::Bus => p.raised.gamma_multiply(theme.shades.bus_body),
    };
    strip_frame(ui, rect, fill, &zones);

    let mut draw = Draw {
        values,
        meters,
        now,
        owner: strip.owner,
        actions: Vec::new(),
    };
    // Neighbours in one zone share its layout, as the buttons of a row do.
    for parts in strip.parts.chunk_by(|a, b| a.place == b.place) {
        if let Place::Zone(zone) = parts[0].place {
            draw.zone(ui, zones.rect(zone), zone, parts);
        }
    }

    if strip.style == StripStyle::Input && !present(view, strip.owner) {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(m.radius),
            p.base.gamma_multiply(theme.shades.veil),
        );
    }
    draw.actions
}

/// What drawing the elements of one strip needs.
struct Draw<'a, 'v> {
    values: &'a mut Values<'v>,
    meters: &'a mut Meters,
    now: f64,
    owner: Owner,
    actions: Vec<Action>,
}

impl<'v> Draw<'_, 'v> {
    fn view(&self) -> &'v MixerView {
        self.values.view()
    }

    fn write(&mut self, binding: Binding, value: Value) {
        self.actions.extend(self.values.write(binding, value));
    }

    /// Draws `parts`, all in `zone` at `rect`.
    fn zone(&mut self, ui: &mut Ui, rect: Rect, zone: Zone, parts: &[Element]) {
        let m = &Theme::current().metrics;
        match zone {
            Zone::Header => self.header(ui, rect),
            Zone::Pan => within(ui, rect, Layout::top_down(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(4.0);
                for part in parts {
                    self.pan(ui, part);
                }
            }),
            Zone::Assign => within(
                ui,
                rect.shrink2(vec2(0.0, 3.0)),
                Layout::left_to_right(Align::Min),
                |ui| {
                    let gap = 3.0;
                    #[allow(clippy::cast_precision_loss)]
                    let per_row = ASSIGN_PER_ROW as f32;
                    let width = (rect.width() - gap * (per_row - 1.0)) / per_row;
                    ui.spacing_mut().item_spacing = vec2(gap, 4.0);
                    ui.horizontal_wrapped(|ui| {
                        for part in parts {
                            self.toggle(ui, part, vec2(width, ASSIGN_ROW_HEIGHT - 4.0));
                        }
                    });
                },
            ),
            Zone::Filter | Zone::Dynamics => within(
                ui,
                rect.shrink2(vec2(0.0, 2.0)),
                Layout::left_to_right(Align::Center),
                |ui| {
                    // Dials stand apart by their own width; buttons need a gap.
                    let buttons = parts.iter().any(|part| {
                        matches!(part.control, Control::Toggle { .. } | Control::Spill)
                    });
                    let gap = if buttons { 4.0 } else { 0.0 };
                    ui.spacing_mut().item_spacing.x = gap;
                    #[allow(clippy::cast_precision_loss)]
                    let count = parts.len() as f32;
                    let room = rect.width() - gap * (count - 1.0);
                    let widths = text_widths(ui, parts, room);
                    for (at, part) in parts.iter().enumerate() {
                        let width = widths.as_ref().map_or(room / count, |widths| widths[at]);
                        match (&part.control, part.bind) {
                            (Control::Dial { text }, Some(binding)) => {
                                let action =
                                    labelled(ui, self.values, binding, text, DIAL_SIZE, width);
                                self.actions.extend(action);
                            }
                            (Control::Spill, _) => {
                                self.spill(ui, vec2(width, m.button_height + 2.0));
                            }
                            _ => self.toggle(ui, part, vec2(width, m.button_height + 2.0)),
                        }
                    }
                },
            ),
            Zone::MuteSolo => within(
                ui,
                rect.shrink2(vec2(0.0, 4.0)),
                Layout::left_to_right(Align::Center),
                |ui| {
                    // The buttons of the row share its width.
                    let gap = 4.0;
                    ui.spacing_mut().item_spacing.x = gap;
                    #[allow(clippy::cast_precision_loss)]
                    let count = parts.len() as f32;
                    let width = (rect.width() - gap * (count - 1.0)) / count;
                    for part in parts {
                        self.toggle(ui, part, vec2(width, m.button_height + 2.0));
                    }
                },
            ),
            Zone::Fader => self.fader_zone(ui, rect.shrink2(vec2(0.0, 6.0)), parts),
            Zone::Readout => {
                for part in parts {
                    self.readout(ui, rect, part);
                }
            }
            Zone::Info => {
                let rect = rect.shrink2(vec2(0.0, 6.0));
                if parts.iter().any(|part| part.control == Control::Members) {
                    self.members(ui, rect);
                } else {
                    self.device(ui, rect);
                }
            }
        }
    }

    fn header(&self, ui: &mut Ui, rect: Rect) {
        let view = self.view();
        match self.owner {
            Owner::Input(index) => {
                let Some(input) = view.inputs.get(index) else {
                    return;
                };
                let (kind, hint) = match input.kind {
                    SourceKind::Device => ("DEV", None),
                    SourceKind::Program => ("APP", Some(PROGRAM_HINT)),
                };
                let rate = format_rate(input.sample_rate);
                let detail = with_safe(format!("{kind} · {rate}"), input.recall_safe);
                header(
                    ui,
                    rect,
                    input.shown_name(),
                    &input.name,
                    &detail,
                    !input.present,
                    hint,
                );
            }
            Owner::Bus(index) => {
                let Some(bus) = view.buses.get(index) else {
                    return;
                };
                header(
                    ui,
                    rect,
                    bus.shown_name(),
                    &bus.name,
                    &with_safe(format_rate(bus.sample_rate), bus.recall_safe),
                    !bus.present,
                    None,
                );
            }
            Owner::Vca(index) => {
                let Some(vca) = view.vcas.get(index) else {
                    return;
                };
                header(ui, rect, &vca.name, &vca.name, "VCA", false, None);
            }
        }
    }

    /// A bus has no pan and no assignment; its device takes that room.
    fn device(&self, ui: &mut Ui, rect: Rect) {
        let p = &Theme::current().palette;
        let Owner::Bus(index) = self.owner else {
            return;
        };
        let Some(bus) = self.view().buses.get(index) else {
            return;
        };
        within(ui, rect, Layout::top_down(Align::Center), |ui| {
            // Said for as long as it lasts, and in words: the event of the change scrolls away.
            let (caption, color) = match bus.backup_for {
                Some(_) => ("ON BACKUP", p.text),
                None => ("OUTPUT", p.text_faint),
            };
            ui.label(RichText::new(caption).size(9.0).color(color));
            let device =
                ui.add(Label::new(RichText::new(&bus.device).size(11.0).color(p.text_dim)).wrap());
            if let Some(own) = &bus.backup_for {
                device.on_hover_text(format!("plays here until {own} is back"));
            }
        });
    }

    /// The members of a VCA, by the names their strips show.
    fn members(&self, ui: &mut Ui, rect: Rect) {
        let p = &Theme::current().palette;
        let view = self.view();
        let Owner::Vca(index) = self.owner else {
            return;
        };
        let Some(vca) = view.vcas.get(index) else {
            return;
        };
        let inputs = vca.inputs.iter().filter_map(|&i| view.inputs.get(i));
        let buses = vca.buses.iter().filter_map(|&b| view.buses.get(b));
        let names: Vec<&str> = (inputs.map(InputView::shown_name))
            .chain(buses.map(BusView::shown_name))
            .collect();
        within(ui, rect, Layout::top_down(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new("MEMBERS").size(9.0).color(p.text_faint));
            // What does not fit is counted; the hover text has them all.
            let shown = if names.len() > MEMBERS_SHOWN {
                MEMBERS_SHOWN - 1
            } else {
                names.len()
            };
            let mut lines: Vec<String> = names[..shown].iter().map(|&n| n.to_owned()).collect();
            if shown < names.len() {
                lines.push(format!("+{} more", names.len() - shown));
            }
            for line in lines {
                let line = RichText::new(line).size(10.5).color(p.text_dim);
                ui.add(Label::new(line).truncate())
                    .on_hover_text(names.join("\n"));
            }
        });
    }

    /// The button that leaves only the members of a VCA in view.
    fn spill(&mut self, ui: &mut Ui, size: Vec2) {
        let Owner::Vca(index) = self.owner else {
            return;
        };
        let Some(vca) = self.view().vcas.get(index) else {
            return;
        };
        let mut on = self.values.spill == Some(index);
        let label = format!("{} spill", vca.name);
        if toggle(ui, &mut on, "SPILL", &label, Role::Assign, size).changed() {
            self.values.spill = on.then_some(index);
        }
    }

    /// Who mutes the owner of this strip beside its own button: `VCA Drums`.
    fn muted_by(&self) -> Option<String> {
        let by = match self.owner {
            Owner::Input(index) => self.view().input_muted_by(index),
            Owner::Bus(index) => self.view().bus_muted_by(index),
            Owner::Vca(_) => Vec::new(),
        };
        (!by.is_empty()).then(|| format!("VCA {}", by.join(", ")))
    }

    /// A pan knob, or the pan as text under it.
    fn pan(&mut self, ui: &mut Ui, part: &Element) {
        let theme = Theme::current();
        let Some(binding) = part.bind else {
            return;
        };
        let Some(Value::Pan(mut pan)) = self.values.read(binding) else {
            return;
        };
        match part.control {
            Control::Knob => {
                let label = binding.title(self.view());
                if knob(ui, &mut pan, theme.metrics.knob_size, &label).changed() {
                    self.write(binding, Value::Pan(pan));
                }
            }
            Control::PanText => {
                ui.label(
                    RichText::new(format_pan(pan))
                        .font(Theme::value_font(9.5))
                        .color(theme.palette.text_dim),
                );
            }
            _ => {}
        }
    }

    fn toggle(&mut self, ui: &mut Ui, part: &Element, size: Vec2) {
        let (Control::Toggle { text, role }, Some(binding)) = (&part.control, part.bind) else {
            return;
        };
        let value = self.values.read(binding);
        let title = binding.title(self.view());
        // The mix of a bus is a word; its button is mono or back to stereo.
        let (mut on, label) = match value {
            Some(Value::Switch(on)) => (on, title),
            Some(Value::Mix(mode)) => (mode == MixMode::Mono, format!("{title} mono")),
            _ => return,
        };
        let recording = match binding {
            Binding::Bus(bus, BusParam::Record) => self.view().buses[bus].recording.as_ref(),
            _ => None,
        };
        let length = recording.map(RecordingView::length);
        let text = length.as_deref().unwrap_or(text);
        let mut button = toggle(ui, &mut on, text, &label, *role, size);
        if let Some(recording) = recording {
            button = button.on_hover_text(recorded_into(recording));
        } else if let Binding::Bus(bus, BusParam::Record) = binding {
            button = button.on_hover_text(RECORD_HINT);
            if button.secondary_clicked() {
                let rec = Rec::Tracks;
                self.actions.push(Action::BusRecord { bus, rec });
            }
        } else if matches!(
            binding,
            Binding::Input(_, InputParam::Mute) | Binding::Bus(_, BusParam::Mute)
        ) && let Some(by) = self.muted_by()
        {
            button = button.on_hover_text(format!("muted by {by}"));
        }
        if button.changed() {
            let value = match value {
                Some(Value::Mix(_)) if on => Value::Mix(MixMode::Mono),
                Some(Value::Mix(_)) => Value::Mix(MixMode::Stereo),
                _ => Value::Switch(on),
            };
            self.write(binding, value);
        }
    }

    /// The fader zone: fader on the left, meter on the right, and the meter numbers beside it
    /// when the zone has them.
    fn fader_zone(&mut self, ui: &mut Ui, zone: Rect, parts: &[Element]) {
        let m = &Theme::current().metrics;
        let with_numbers = parts.iter().any(|part| part.control == Control::MeterScale);
        let numbers = if with_numbers { 12.0 } else { 0.0 };
        let meter_x = zone.right() - numbers - m.meter_width;
        let fader_rect = Rect::from_x_y_ranges(zone.left()..=meter_x - 4.0, zone.y_range());
        let meter_rect = Rect::from_x_y_ranges(meter_x..=meter_x + m.meter_width, zone.y_range());
        let scale_rect =
            Rect::from_x_y_ranges(meter_rect.right() + 3.0..=zone.right(), zone.y_range());
        for part in parts {
            match (&part.control, part.bind) {
                (Control::Fader, Some(binding)) => {
                    let Some(Value::Gain(mut gain)) = self.values.read(binding) else {
                        continue;
                    };
                    let label = binding.title(self.view());
                    let changed = within(ui, fader_rect, Layout::top_down(Align::Min), |ui| {
                        fader(ui, &mut gain, fader_rect.size(), &label).changed()
                    });
                    if changed {
                        self.write(binding, Value::Gain(gain));
                    }
                }
                (Control::Meter, Some(binding)) => {
                    let Some(Value::Peak(level)) = self.values.read(binding) else {
                        continue;
                    };
                    let now = self.now;
                    let Some(state) = self.meters.get_mut(binding) else {
                        continue;
                    };
                    within(ui, meter_rect, Layout::top_down(Align::Min), |ui| {
                        meter(ui, state, level, now, meter_rect.size());
                    });
                }
                (Control::MeterScale, _) => {
                    within(ui, scale_rect, Layout::top_down(Align::Min), |ui| {
                        meter_scale(ui, scale_rect.size());
                    });
                }
                _ => {}
            }
        }
    }

    /// The gain as text, with a note on the owner under it: the VCA that mutes it, dropouts or drift
    /// of an input, the clip lamp or the limiter of a bus.
    fn readout(&mut self, ui: &mut Ui, zone: Rect, part: &Element) {
        let p = &Theme::current().palette;
        let (Control::Readout, Some(binding)) = (&part.control, part.bind) else {
            return;
        };
        let Some(Value::Gain(gain)) = self.values.read(binding) else {
            return;
        };
        let note = match self.owner {
            Owner::Input(index) => self.view().inputs.get(index).and_then(|input| {
                if input.dropouts > 0 {
                    Some((format!("{} drops", input.dropouts), p.solo))
                } else if input.drift_ppm.abs() >= 1.0 {
                    Some((format!("{:+.0} ppm", input.drift_ppm), p.text_faint))
                } else {
                    None
                }
            }),
            Owner::Bus(index) => {
                let limited_db = self
                    .view()
                    .buses
                    .get(index)
                    .map_or(0.0, |bus| bus.limited_db);
                let now = self.now;
                let short_term = self
                    .view()
                    .buses
                    .get(index)
                    .and_then(|bus| bus.loudness.short_term_lufs);
                self.meters.buses_mut().get_mut(index).and_then(|meter| {
                    let limit = meter.held_limit(limited_db, now);
                    clip_note(meter)
                        .map(|text| (text, p.meter_high))
                        .or_else(|| limit_note(limit).map(|text| (text, p.text_faint)))
                        .or_else(|| loudness_note(short_term).map(|text| (text, p.text_faint)))
                })
            }
            Owner::Vca(_) => None,
        };
        // Silent while its own mute button is dark: nothing else explains that.
        let by = self.muted_by();
        let note = note.filter(|_| by.is_none());
        readout(ui, zone, shown_gain(gain), note);
        muted_line(ui, zone, by.as_deref());
    }
}

/// The note under a bus fader: `CLIP` while its clip lamp is lit. The lamp, not the desk's
/// counter, which only grows, so a click on the meter clears both.
#[must_use]
pub fn clip_note(meter: &MeterState) -> Option<String> {
    meter.clipped().then(|| "CLIP".to_owned())
}

/// The note under a bus fader with nothing more urgent to say: its short-term loudness,
/// `-14.1 LUFS`, once it is measured.
#[must_use]
pub fn loudness_note(short_term_lufs: Option<f32>) -> Option<String> {
    short_term_lufs.map(|lufs| format!("{lufs:.1} LUFS"))
}

/// The note under a bus fader while its limiter turns down: `LIM -3.2`.
#[must_use]
pub fn limit_note(limited_db: f32) -> Option<String> {
    (limited_db >= 0.05).then(|| format!("LIM {:.1}", -limited_db))
}

/// The gain a readout shows: the desk's lowest gain, where an off fader lands, is off.
#[must_use]
pub fn shown_gain(db: f32) -> f32 {
    if db <= GAIN_RANGE_DB.0 {
        f32::NEG_INFINITY
    } else {
        db
    }
}

/// The detail of a strip, marked when scenes leave it alone.
fn with_safe(detail: String, recall_safe: bool) -> String {
    if recall_safe {
        detail + " · SAFE"
    } else {
        detail
    }
}

/// A sample rate as a strip prints it: `48k`, `44.1k`.
#[must_use]
pub fn format_rate(rate: u32) -> String {
    if rate.is_multiple_of(1000) {
        format!("{}k", rate / 1000)
    } else {
        format!("{:.1}k", f64::from(rate) / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_note_follows_the_lamp() {
        let mut meter = MeterState::default();
        assert_eq!(clip_note(&meter), None);
        meter.mark_clipped();
        assert_eq!(clip_note(&meter).as_deref(), Some("CLIP"));
        meter.reset_clip();
        assert_eq!(clip_note(&meter), None);
    }

    #[test]
    fn a_limit_note_only_while_it_turns_down() {
        assert_eq!(limit_note(0.0), None);
        assert_eq!(limit_note(0.01), None);
        assert_eq!(limit_note(3.24).as_deref(), Some("LIM -3.2"));
    }

    #[test]
    fn the_lowest_gain_reads_as_off() {
        assert_eq!(shown_gain(GAIN_RANGE_DB.0), f32::NEG_INFINITY);
        assert_eq!(shown_gain(f32::NEG_INFINITY), f32::NEG_INFINITY);
        assert_eq!(shown_gain(-70.0), -70.0);
    }

    #[test]
    fn rates() {
        assert_eq!(format_rate(48_000), "48k");
        assert_eq!(format_rate(44_100), "44.1k");
        assert_eq!(format_rate(96_000), "96k");
    }

    #[test]
    fn zones_stack_and_keep_a_usable_fader() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(88.0, 600.0));
        let zones = Zones::new(rect, 3);
        assert!(zones.header.bottom() <= zones.pan.top());
        assert!(zones.mute_solo.bottom() <= zones.fader.top());
        assert!(
            (zones.readout.bottom() - (600.0 - Theme::current().metrics.strip_pad)).abs() < 1e-3
        );
        let short = Zones::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(88.0, 100.0)), 3);
        assert!(short.fader.height() >= MIN_FADER_HEIGHT);
        assert!(Zones::min_height(4) > Zones::min_height(3));
        // A strip of the height the console gives it holds all its zones.
        let gap = Theme::current().metrics.strip_gap;
        let height = Zones::min_height(4) - 2.0 * gap;
        let least = Rect::from_min_size(pos2(0.0, 0.0), vec2(88.0, height));
        let zones = Zones::new(least, 4);
        assert!((zones.fader.height() - MIN_FADER_HEIGHT).abs() < 1e-3);
        assert!(zones.readout.bottom() <= least.bottom());
        assert_eq!(zones.rect(Zone::Info), zones.pan.union(zones.assign));
    }
}
