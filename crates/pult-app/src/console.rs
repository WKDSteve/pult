//! The whole window: header bar, input strips, bus section, matrix and event views.

use std::time::Duration;

use eframe::egui::{
    self, Align, CornerRadius, Frame, Label, Layout, Margin, Rect, RichText, ScrollArea, Sense,
    Stroke, Ui, pos2, vec2,
};

use crate::binding::Values;
use crate::equalizer;
use crate::layout::{self, Control, Meters, Place, Strip};
use crate::log::{self, Log, Source, format_elapsed};
use crate::matrix;
use crate::theme::Theme;
use crate::widgets::badge::pill;
use crate::widgets::strip::{self, Zones};
use crate::widgets::toggle::{Role, toggle};
use pult_core::view::{Action, Desk, MeterPoint, MixerView};

/// The views of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Console,
    Matrix,
    Equalizer,
    Events,
}

/// What the console keeps between frames.
#[derive(Clone, Debug, Default)]
pub struct ConsoleState {
    pub tab: Tab,
    meters: Meters,
    /// Clipped samples per bus at the previous view, to light the lamp on new ones.
    bus_clipped: Vec<u64>,
    /// What the desk reported and refused, oldest first.
    log: Log,
    /// The name of the VCA whose members alone are shown.
    spill: Option<String>,
    /// "Options" was clicked; the window takes it from here.
    options_asked: bool,
}

impl ConsoleState {
    /// Takes what a view brings that the console must remember: events and new clips. The
    /// window calls it itself while it is hidden and draws nothing.
    pub fn take(&mut self, view: &MixerView) {
        self.meters.fit(view);
        self.bus_clipped.resize(view.buses.len(), 0);
        for ((bus, meter), seen) in view
            .buses
            .iter()
            .zip(self.meters.buses_mut())
            .zip(&mut self.bus_clipped)
        {
            if bus.clipped > *seen {
                meter.mark_clipped();
            }
            *seen = bus.clipped;
        }
        self.log.take(&view.events);
        let there = |name: &String| view.vcas.iter().any(|vca| vca.name == *name);
        self.spill = self.spill.take().filter(there);
    }

    /// Hands `action` to `desk` at `elapsed` and notes the answer: a refusal with its reason,
    /// and what a save or a scene did, so the status line confirms it. Other confirmations stay
    /// out of the log; a fader drag would fill it.
    pub fn act(&mut self, desk: &mut dyn Desk, elapsed: Duration, action: Action) {
        let confirm = matches!(action, Action::SaveProfile { .. } | Action::Scene { .. });
        match desk.act(action) {
            Ok(lines) if confirm => {
                for line in lines {
                    self.log.done(elapsed, &line);
                }
            }
            Ok(_) => {}
            Err(reason) => self.refused(elapsed, &reason),
        }
    }

    /// Notes that the desk refused an action, with its reason, at `elapsed`; the status line and
    /// the events view show it.
    pub fn refused(&mut self, elapsed: Duration, reason: &str) {
        self.log.refused(elapsed, reason);
    }

    /// Notes what a client of the control interface just did to the mixer.
    pub fn remote(&mut self, elapsed: Duration, line: &str) {
        self.log.done(elapsed, &format!("remote: {line}"));
    }

    /// Notes a problem with the settings of the window at `elapsed`, as the status line shows.
    pub fn settings_problem(&mut self, elapsed: Duration, problem: &str) {
        self.log.settings(elapsed, problem);
    }

    /// Whether "Options" was clicked since the last time this was asked; the dialog belongs to
    /// the window, as the start screen has it too.
    pub fn take_options_asked(&mut self) -> bool {
        std::mem::take(&mut self.options_asked)
    }

    /// The name of the VCA whose members alone are shown.
    #[must_use]
    pub fn spill(&self) -> Option<&str> {
        self.spill.as_deref()
    }

    /// Shows the members of the VCA of this name alone, or all strips again.
    pub fn set_spill(&mut self, vca: Option<&str>) {
        self.spill = vca.map(str::to_owned);
    }

    #[must_use]
    pub fn log(&self) -> &Log {
        &self.log
    }
}

/// Draws the window into `ui` at time `now` (seconds); returns what the user changed.
pub fn show(ui: &mut Ui, view: &MixerView, state: &mut ConsoleState, now: f64) -> Vec<Action> {
    let theme = Theme::current();
    let p = &theme.palette;
    state.take(view);
    let mut actions = Vec::new();

    egui::Panel::top("header")
        .exact_size(theme.metrics.header_height)
        .frame(
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, p.line))
                .inner_margin(Margin::symmetric(14, 0)),
        )
        .show(ui, |ui| header_bar(ui, view, state, &mut actions));

    egui::Panel::bottom("status")
        .exact_size(24.0)
        .frame(
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, p.line))
                .inner_margin(Margin::symmetric(14, 0)),
        )
        .show(ui, |ui| status_bar(ui, view, state));

    egui::CentralPanel::default()
        .frame(Frame::new().fill(p.base).inner_margin(Margin::same(10)))
        .show(ui, |ui| match state.tab {
            Tab::Console => console(ui, view, state, now, &mut actions),
            Tab::Matrix => matrix::show(ui, view, &mut actions),
            Tab::Equalizer => equalizer::show(ui, view, &mut actions),
            Tab::Events => log::show(ui, &state.log),
        });
    actions
}

/// The room the header's right side takes, with the scenes, and its word mark on the left.
const HEADER_RIGHT: f32 = 556.0;
const HEADER_MARK: f32 = 75.0;
/// The room of what else may stand on the left.
const HEADER_GLITCHES: f32 = 85.0;
const HEADER_DROPOUTS: f32 = 125.0;
const HEADER_RUNTIME: f32 = 125.0;
const HEADER_RUNNING: f32 = 70.0;
const HEADER_REC: f32 = 60.0;
/// The switch of the events, on the right side of a route that has some.
const HEADER_EVENTS: f32 = 68.0;
/// The shortest and the longest a profile's name gets; all of it shows on hover.
const PROFILE_MIN: f32 = 60.0;
const PROFILE_MAX: f32 = 160.0;

/// What of the header's left side fits beside its right side.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HeaderLeft {
    /// How many of glitches, dropouts, runtime and "running" fit, in that order: what says least
    /// goes first, as "running" is all a desk ever is and the problems matter most.
    stats: u8,
    /// The room for the name of the profile; none when it would not say anything.
    profile: Option<f32>,
}

impl HeaderLeft {
    fn at(width: f32) -> Self {
        let mut room = width - HEADER_RIGHT - HEADER_MARK;
        // The problems come before the name, the name before the rest.
        let mut stats = 0;
        if room >= HEADER_GLITCHES {
            room -= HEADER_GLITCHES;
            stats = 1;
        }
        let profile = (room >= PROFILE_MIN).then(|| room -= PROFILE_MIN).is_some();
        if profile && stats == 1 {
            for need in [HEADER_DROPOUTS, HEADER_RUNTIME, HEADER_RUNNING] {
                if room < need {
                    break;
                }
                room -= need;
                stats += 1;
            }
        }
        Self {
            stats,
            profile: profile.then(|| (PROFILE_MIN + room).min(PROFILE_MAX)),
        }
    }
}

fn header_bar(ui: &mut Ui, view: &MixerView, state: &mut ConsoleState, actions: &mut Vec<Action>) {
    let p = &Theme::current().palette;
    // While something is recorded the header says so, whatever else has to go for it.
    let recorded = view.buses.iter().filter(|bus| bus.recording.is_some());
    let recorded = recorded.count();
    let rec_room = if recorded > 0 { HEADER_REC } else { 0.0 };
    let event_room = view.events_on.map_or(0.0, |_| HEADER_EVENTS);
    let left = HeaderLeft::at(ui.available_width() - rec_room - event_room);
    ui.horizontal_centered(|ui| {
        // Word mark: a small lit square and the name.
        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        ui.painter()
            .rect_filled(dot, CornerRadius::same(2), p.accent);
        ui.label(RichText::new("pult").size(17.0).strong().color(p.text));
        let profile = view
            .profile
            .as_ref()
            .and_then(|path| path.file_name())
            .map_or_else(|| "no profile".into(), |name| name.to_string_lossy());
        if let Some(room) = left.profile {
            ui.scope(|ui| {
                ui.set_max_width(room);
                ui.add(Label::new(RichText::new(profile).size(11.5).color(p.text_dim)).truncate());
            });
        }
        ui.add_space(18.0);

        match recorded {
            0 => {}
            1 => pill(ui, "REC", p.mute),
            more => pill(ui, &format!("REC {more}"), p.mute),
        }
        if left.stats >= 3 {
            stat(ui, "RUNTIME", &format_elapsed(view.elapsed), p.text);
        }
        if left.stats >= 2 {
            let dropouts = if view.dropouts_per_hour > 0.0 {
                p.solo
            } else {
                p.text
            };
            stat(
                ui,
                "DROPOUTS/H",
                &format!("{:.1}", view.dropouts_per_hour),
                dropouts,
            );
        }
        if left.stats >= 1 {
            let glitches = if view.glitches > 0 { p.solo } else { p.text };
            stat(ui, "GLITCHES", &view.glitches.to_string(), glitches);
        }
        if left.stats >= 4 {
            pill(ui, "RUNNING", p.ok);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui.button("Options").clicked() {
                state.options_asked = true;
            }
            if ui.button("Save profile").clicked() {
                actions.push(Action::SaveProfile { path: None });
            }
            ui.add_space(8.0);
            let mut post = view.meter_point == MeterPoint::PostFader;
            let label = if post { "POST" } else { "PRE" };
            if toggle(
                ui,
                &mut post,
                label,
                "Meter after fader",
                Role::Assign,
                vec2(46.0, 22.0),
            )
            .changed()
            {
                actions.push(Action::SetMeterPoint(if post {
                    MeterPoint::PostFader
                } else {
                    MeterPoint::PreFader
                }));
            }
            ui.label(RichText::new("METER").size(9.5).color(p.text_faint));
            ui.add_space(8.0);
            solo_point(ui, view, actions);
            event_switch(ui, view, actions);
            scene_menu(ui, view, actions);
            for (tab, name) in [
                (Tab::Events, "Events"),
                (Tab::Equalizer, "EQ"),
                (Tab::Matrix, "Matrix"),
                (Tab::Console, "Console"),
            ] {
                tab_button(ui, &mut state.tab, tab, name);
            }
        });
    });
}

/// Where solo listens (PFL or AFL), once there is a monitor bus to listen on.
fn solo_point(ui: &mut Ui, view: &MixerView, actions: &mut Vec<Action>) {
    if !view.buses.iter().any(|bus| bus.monitor) {
        return;
    }
    let p = &Theme::current().palette;
    let mut pfl = view.pfl;
    let label = if pfl { "PFL" } else { "AFL" };
    let size = vec2(40.0, 22.0);
    if toggle(
        ui,
        &mut pfl,
        label,
        "Solo before the fader",
        Role::Solo,
        size,
    )
    .changed()
    {
        actions.push(Action::Pfl { on: pfl });
    }
    ui.label(RichText::new("SOLO").size(9.5).color(p.text_faint));
    ui.add_space(8.0);
}

/// Whether the events of the profile act, if it has any.
fn event_switch(ui: &mut Ui, view: &MixerView, actions: &mut Vec<Action>) {
    let Some(mut on) = view.events_on else {
        return;
    };
    let size = vec2(52.0, 22.0);
    let hint = "Let the events of the profile act";
    if toggle(ui, &mut on, "AUTO", hint, Role::Assign, size).changed() {
        actions.push(Action::Events { on });
    }
    ui.add_space(8.0);
}

/// Offers the scenes of the route, if it has any.
fn scene_menu(ui: &mut Ui, view: &MixerView, actions: &mut Vec<Action>) {
    if view.scenes.is_empty() {
        return;
    }
    ui.menu_button("Scene", |ui| {
        for name in &view.scenes {
            if ui.button(name).clicked() {
                actions.push(Action::Scene { name: name.clone() });
                ui.close();
            }
        }
    });
    ui.add_space(14.0);
}

fn stat(ui: &mut Ui, label: &str, value: &str, color: egui::Color32) {
    let p = &Theme::current().palette;
    ui.label(RichText::new(label).size(9.5).color(p.text_faint));
    ui.label(
        RichText::new(value)
            .font(Theme::value_font(12.5))
            .color(color),
    );
    ui.add_space(10.0);
}

fn tab_button(ui: &mut Ui, current: &mut Tab, tab: Tab, name: &str) {
    let p = &Theme::current().palette;
    let selected = *current == tab;
    let color = if selected { p.text } else { p.text_dim };
    let response = ui.add(
        egui::Button::new(RichText::new(name).size(12.0).color(color))
            .fill(if selected {
                p.raised
            } else {
                egui::Color32::TRANSPARENT
            })
            .stroke(Stroke::new(
                1.0,
                if selected {
                    p.line_strong
                } else {
                    egui::Color32::TRANSPARENT
                },
            ))
            .min_size(vec2(52.0, 24.0)),
    );
    if selected {
        let r = response.rect;
        ui.painter().line_segment(
            [
                pos2(r.left() + 10.0, r.bottom() + 6.0),
                pos2(r.right() - 10.0, r.bottom() + 6.0),
            ],
            (2.0, p.accent),
        );
    }
    if response.clicked() {
        *current = tab;
    }
}

fn status_bar(ui: &mut Ui, view: &MixerView, state: &ConsoleState) {
    let p = &Theme::current().palette;
    ui.horizontal_centered(|ui| {
        if let Some(entry) = state.log.last() {
            ui.label(
                RichText::new(format_elapsed(entry.elapsed))
                    .font(Theme::value_font(10.5))
                    .color(p.text_faint),
            );
            let color = match entry.source {
                Source::Refused | Source::Settings => {
                    let (tag, color) = entry.source.tag();
                    ui.label(RichText::new(tag).size(9.5).color(color));
                    p.mute
                }
                Source::Done => {
                    ui.label(RichText::new("DONE").size(9.5).color(p.ok));
                    p.text_dim
                }
                Source::Desk(_) => p.text_dim,
            };
            ui.label(RichText::new(&entry.text).size(11.0).color(color));
        } else {
            ui.label(RichText::new("no events").size(11.0).color(p.text_faint));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let solo = view.inputs.iter().filter(|i| i.solo).count();
            if solo > 0 {
                ui.label(
                    RichText::new(format!("SOLO {solo}"))
                        .size(10.0)
                        .color(p.solo),
                );
            }
            if let Some(vca) = &state.spill {
                let text = format!("ONLY {}", vca.to_uppercase());
                ui.label(RichText::new(text).size(10.0).color(p.accent));
            }
            let text = format!("{} inputs · {} buses", view.inputs.len(), view.buses.len());
            ui.label(RichText::new(text).size(10.5).color(p.text_faint));
        });
    });
}

fn console(
    ui: &mut Ui,
    view: &MixerView,
    state: &mut ConsoleState,
    now: f64,
    actions: &mut Vec<Action>,
) {
    let theme = Theme::current();
    let (p, m) = (&theme.palette, &theme.metrics);
    let elements = layout::standard(view);
    let mut values = Values::new(view);
    values.spill = view
        .vcas
        .iter()
        .position(|vca| Some(&vca.name) == state.spill.as_ref());
    let spill = values.spill;
    let strips = |place| {
        elements
            .iter()
            .filter_map(move |element| match &element.control {
                Control::Strip(strip) if element.place == place => Some(strip),
                _ => None,
            })
            .filter(move |strip| layout::in_view(strip.owner, spill, view))
    };
    let mut fixed: Vec<&Strip> = strips(Place::BusSection).collect();
    let mut row: Vec<&Strip> = strips(Place::InputRow).collect();
    // Many VCAs would leave the inputs no room: then they stand before them and scroll along.
    // What spill hides counts too, or its button would move away under the pointer.
    #[allow(clippy::cast_precision_loss)]
    let section =
        |strips: usize| strips as f32 * (m.bus_strip_width + m.strip_gap) + 2.0 * m.strip_gap + 1.0;
    let room = INPUTS_IN_VIEW * (m.strip_width + m.strip_gap);
    let all = view.vcas.len() + view.buses.len();
    if ui.available_width() - section(all) < room {
        let vcas = fixed.iter().filter(|strip| is_vca(strip)).copied();
        row.splice(0..0, vcas.collect::<Vec<_>>());
        fixed.retain(|strip| !is_vca(strip));
    }
    let section_width = section(fixed.len());
    let height = ui
        .available_height()
        .max(Zones::min_height(view.buses.len()));

    // Bus section on the right, set off by its own background.
    let full = ui.available_rect_before_wrap();
    let section = Rect::from_min_max(pos2(full.right() - section_width, full.top()), full.max);
    ui.painter()
        .rect_filled(section, CornerRadius::same(m.radius + 2), p.surface_alt);
    let mut x = section.left() + m.strip_gap;
    for bus_strip in fixed {
        let rect = Rect::from_min_size(
            pos2(x, section.top() + m.strip_gap),
            vec2(m.bus_strip_width, height - 2.0 * m.strip_gap),
        );
        actions.extend(strip::show(
            ui,
            rect,
            bus_strip,
            &mut values,
            &mut state.meters,
            now,
        ));
        x += m.bus_strip_width + m.strip_gap;
    }

    // Input strips, scrolling sideways when they do not fit.
    let inputs_rect = Rect::from_min_max(
        full.min + vec2(0.0, m.strip_gap),
        pos2(section.left() - m.strip_gap * 2.0, full.bottom()),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(inputs_rect), |ui| {
        ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = m.strip_gap;
                for input_strip in row {
                    let width = if is_vca(input_strip) {
                        m.bus_strip_width
                    } else {
                        m.strip_width
                    };
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(width, height - 2.0 * m.strip_gap),
                        Sense::hover(),
                    );
                    actions.extend(strip::show(
                        ui,
                        rect,
                        input_strip,
                        &mut values,
                        &mut state.meters,
                        now,
                    ));
                }
            });
        });
    });
    if values.spill != spill {
        state.spill = values.spill.map(|index| view.vcas[index].name.clone());
    }
}

/// How many input strips the VCAs beside the buses leave in view at least.
const INPUTS_IN_VIEW: f32 = 4.0;

fn is_vca(strip: &Strip) -> bool {
    matches!(strip.owner, layout::Owner::Vca(_))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pult_core::view::{Desk, EventKind, EventView};

    fn view_with(events: &[&str], clipped: u64) -> MixerView {
        let mut view = pult_core::view::FakeDesk::new().view();
        view.events = events
            .iter()
            .map(|text| EventView {
                elapsed: Duration::ZERO,
                kind: EventKind::Lost,
                text: (*text).to_owned(),
            })
            .collect();
        view.buses[0].clipped = clipped;
        view
    }

    #[test]
    fn view_events_and_refusals_reach_the_log() {
        let mut state = ConsoleState::default();
        state.take(&view_with(&["a", "b"], 0));
        state.take(&view_with(&[], 0));
        state.refused(Duration::from_secs(1), "no");
        state.take(&view_with(&["c"], 0));
        let lines: Vec<(&str, Source)> = state
            .log()
            .entries()
            .iter()
            .map(|e| (e.text.as_str(), e.source))
            .collect();
        assert_eq!(
            lines,
            [
                ("a", Source::Desk(EventKind::Lost)),
                ("b", Source::Desk(EventKind::Lost)),
                ("no", Source::Refused),
                ("c", Source::Desk(EventKind::Lost)),
            ]
        );
    }

    #[test]
    fn a_new_bus_clip_lights_the_lamp_once() {
        let mut state = ConsoleState::default();
        state.take(&view_with(&[], 0));
        assert!(!state.meters.buses_mut()[0].clipped());
        state.take(&view_with(&[], 5));
        assert!(state.meters.buses_mut()[0].clipped());
        state.meters.buses_mut()[0].reset_clip();
        state.take(&view_with(&[], 5));
        assert!(!state.meters.buses_mut()[0].clipped());
    }
}
