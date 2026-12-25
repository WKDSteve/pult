//! The console as a list of elements, each bound to a parameter address.
//!
//! An element is a control (fader, meter, knob, toggle, a label) with a place and a
//! [`Binding`]; a channel strip is an element made of elements, each in a zone of the strip.
//! The standard console is such a list, built here in code; a layout file can bring another
//! one later. Top-level elements are strips, in the row of inputs or the bus section; free
//! places on the surface come with the layout editor.

use crate::binding::{Binding, BusParam, InputParam, VcaParam};
use crate::widgets::meter::MeterState;
use crate::widgets::toggle::Role;
use pult_core::view::MixerView;

/// Where an element sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// In the row of input strips, which scrolls sideways.
    InputRow,
    /// In the bus section on the right.
    BusSection,
    /// In a zone of the strip around it.
    Zone(Zone),
}

/// The zones of a strip from top to bottom; every strip has them all, so faders and meters of
/// all strips line up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Header,
    Pan,
    /// The bus assignment buttons.
    Assign,
    /// The filters and the polarity of an input, the mono and the record button of a bus.
    Filter,
    /// Gate and compressor of an input, the switches of equalizer and limiter of a bus.
    Dynamics,
    MuteSolo,
    /// Fader, meter and meter numbers.
    Fader,
    Readout,
    /// Pan and assignment as one: where a bus strip names its device.
    Info,
}

/// What a strip belongs to: its header, readout note and device come from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Input(usize),
    Bus(usize),
    Vca(usize),
}

/// The look of a strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripStyle {
    /// On the surface; veiled while its device is gone.
    Input,
    /// Raised, as a master strip.
    Bus,
}

/// A strip: elements in its zones, drawn in order; neighbours in the same zone share it.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub owner: Owner,
    pub style: StripStyle,
    pub parts: Vec<Element>,
}

/// A control of the console.
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// A strip made of elements.
    Strip(Strip),
    /// The owner's name and detail, `missing` while it is gone.
    Header,
    /// A pan knob.
    Knob,
    /// A pan as text.
    PanText,
    /// A small dial with a short `text` over it and its value under it.
    Dial {
        text: String,
    },
    /// A latching button with a short `text`.
    Toggle {
        text: String,
        role: Role,
    },
    Fader,
    Meter,
    /// The numbers beside a meter.
    MeterScale,
    /// A gain as text, with a note on the owner under it.
    Readout,
    /// The output device of a bus.
    Device,
    /// The members of a VCA.
    Members,
    /// Shows only the members of a VCA, or all again; the desk is not asked.
    Spill,
}

/// One element: a control, where it sits and what it is bound to.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub place: Place,
    pub control: Control,
    pub bind: Option<Binding>,
}

impl Element {
    fn part(zone: Zone, control: Control, bind: Option<Binding>) -> Self {
        Self {
            place: Place::Zone(zone),
            control,
            bind,
        }
    }

    fn toggle(zone: Zone, text: &str, role: Role, bind: Binding) -> Self {
        let text = text.to_owned();
        Self::part(zone, Control::Toggle { text, role }, Some(bind))
    }
}

/// The standard console for `view`: a strip per input, per VCA, then per bus.
#[must_use]
pub fn standard(view: &MixerView) -> Vec<Element> {
    let inputs = (0..view.inputs.len()).map(|index| input_strip(index, view));
    let buses = (0..view.buses.len()).map(bus_strip);
    let vcas = (0..view.vcas.len()).map(vca_strip);
    inputs.chain(vcas).chain(buses).collect()
}

/// Whether `owner` is in view while the members of VCA `spill` alone are; a VCA always is.
#[must_use]
pub fn in_view(owner: Owner, spill: Option<usize>, view: &MixerView) -> bool {
    let Some(vca) = spill.and_then(|index| view.vcas.get(index)) else {
        return true;
    };
    match owner {
        Owner::Input(index) => vca.inputs.contains(&index),
        Owner::Bus(index) => vca.buses.contains(&index),
        Owner::Vca(_) => true,
    }
}

/// The strip of VCA `index`: header, members, spill and recall safe, mute, fader, readout. No
/// sound runs through it, so it has no meter.
#[must_use]
pub fn vca_strip(index: usize) -> Element {
    let at = |param| Binding::Vca(index, param);
    let parts = vec![
        Element::part(Zone::Header, Control::Header, None),
        Element::part(Zone::Info, Control::Members, None),
        Element::part(Zone::Dynamics, Control::Spill, None),
        Element::toggle(Zone::Dynamics, "SAFE", Role::Assign, at(VcaParam::Safe)),
        Element::toggle(Zone::MuteSolo, "MUTE", Role::Mute, at(VcaParam::Mute)),
        Element::part(Zone::Fader, Control::Fader, Some(at(VcaParam::Gain))),
        Element::part(Zone::Readout, Control::Readout, Some(at(VcaParam::Gain))),
    ];
    Element {
        place: Place::BusSection,
        control: Control::Strip(Strip {
            owner: Owner::Vca(index),
            style: StripStyle::Bus,
            parts,
        }),
        bind: None,
    }
}

/// The strip of input `index`: header, pan, a button per bus of `view`, high- and low-pass with
/// the polarity, gate and compressor, mute and solo, fader with meter, readout.
#[must_use]
pub fn input_strip(index: usize, view: &MixerView) -> Element {
    let at = |param| Some(Binding::Input(index, param));
    let mut parts = vec![
        Element::part(Zone::Header, Control::Header, None),
        Element::part(Zone::Pan, Control::Knob, at(InputParam::Pan)),
        Element::part(Zone::Pan, Control::PanText, at(InputParam::Pan)),
    ];
    parts.extend(view.buses.iter().enumerate().map(|(bus, b)| {
        let route = Binding::Route { input: index, bus };
        Element::toggle(Zone::Assign, &b.name, Role::Assign, route)
    }));
    parts.extend([
        Element::part(
            Zone::Filter,
            Control::Dial {
                text: "HPF".to_owned(),
            },
            at(InputParam::Hpf),
        ),
        Element::part(
            Zone::Filter,
            Control::Dial {
                text: "LPF".to_owned(),
            },
            at(InputParam::Lpf),
        ),
        Element::toggle(
            Zone::Filter,
            "\u{d8}",
            Role::Assign,
            Binding::Input(index, InputParam::Polarity),
        ),
        Element::part(
            Zone::Dynamics,
            Control::Dial {
                text: "GATE".to_owned(),
            },
            at(InputParam::Gate),
        ),
        Element::part(
            Zone::Dynamics,
            Control::Dial {
                text: "COMP".to_owned(),
            },
            at(InputParam::Comp),
        ),
        Element::toggle(
            Zone::MuteSolo,
            "M",
            Role::Mute,
            Binding::Input(index, InputParam::Mute),
        ),
        Element::toggle(
            Zone::MuteSolo,
            "S",
            Role::Solo,
            Binding::Input(index, InputParam::Solo),
        ),
    ]);
    // A talkback microphone carries the button that opens it, where the others have the switch of
    // the automixer: it is silent until someone talks, so it has no share to take there.
    parts.push(
        if view.inputs.get(index).is_some_and(|input| input.talkback) {
            Element::toggle(Zone::MuteSolo, "TB", Role::Solo, Binding::Talk)
        } else {
            Element::toggle(
                Zone::MuteSolo,
                "AM",
                Role::Assign,
                Binding::Input(index, InputParam::Automix),
            )
        },
    );
    parts.extend([
        Element::part(Zone::Fader, Control::Fader, at(InputParam::Gain)),
        Element::part(Zone::Fader, Control::Meter, at(InputParam::Meter)),
        Element::part(Zone::Readout, Control::Readout, at(InputParam::Gain)),
    ]);
    Element {
        place: Place::InputRow,
        control: Control::Strip(Strip {
            owner: Owner::Input(index),
            style: StripStyle::Input,
            parts,
        }),
        bind: None,
    }
}

/// The master strip of bus `index`: header, device, mono, the switches of equalizer, limiter and
/// monitor, mute and dim, fader with meter and numbers, readout.
#[must_use]
pub fn bus_strip(index: usize) -> Element {
    let at = |param| Some(Binding::Bus(index, param));
    let parts = vec![
        Element::part(Zone::Header, Control::Header, None),
        Element::part(Zone::Info, Control::Device, None),
        // Mono or back to stereo; the other modes are in the equalizer view.
        Element::toggle(
            Zone::Filter,
            "MONO",
            Role::Assign,
            Binding::Bus(index, BusParam::Mix),
        ),
        // Its text is the length of the recording while there is one.
        Element::toggle(
            Zone::Filter,
            "REC",
            Role::Mute,
            Binding::Bus(index, BusParam::Record),
        ),
        Element::toggle(
            Zone::Dynamics,
            "EQ",
            Role::Assign,
            Binding::Bus(index, BusParam::Eq),
        ),
        Element::toggle(
            Zone::Dynamics,
            "LIM",
            Role::Assign,
            Binding::Bus(index, BusParam::Limit),
        ),
        Element::toggle(
            Zone::Dynamics,
            "MON",
            Role::Assign,
            Binding::Bus(index, BusParam::Monitor),
        ),
        Element::toggle(
            Zone::MuteSolo,
            "MUTE",
            Role::Mute,
            Binding::Bus(index, BusParam::Mute),
        ),
        Element::toggle(
            Zone::MuteSolo,
            "DIM",
            Role::Solo,
            Binding::Bus(index, BusParam::Dim),
        ),
        Element::part(Zone::Fader, Control::Fader, at(BusParam::Gain)),
        Element::part(Zone::Fader, Control::Meter, at(BusParam::Meter)),
        Element::part(Zone::Fader, Control::MeterScale, None),
        Element::part(Zone::Readout, Control::Readout, at(BusParam::Gain)),
    ];
    Element {
        place: Place::BusSection,
        control: Control::Strip(Strip {
            owner: Owner::Bus(index),
            style: StripStyle::Bus,
            parts,
        }),
        bind: None,
    }
}

/// What the meters keep between frames (peak hold, clip lamp), by the meter they show.
#[derive(Clone, Debug, Default)]
pub struct Meters {
    inputs: Vec<MeterState>,
    buses: Vec<MeterState>,
}

impl Meters {
    /// Keeps one state per input and bus of `view`.
    pub fn fit(&mut self, view: &MixerView) {
        self.inputs
            .resize_with(view.inputs.len(), MeterState::default);
        self.buses
            .resize_with(view.buses.len(), MeterState::default);
    }

    /// The state of the meter `binding` names; `None` for anything else.
    pub fn get_mut(&mut self, binding: Binding) -> Option<&mut MeterState> {
        match binding {
            Binding::Input(index, InputParam::Meter) => self.inputs.get_mut(index),
            Binding::Bus(index, BusParam::Meter) => self.buses.get_mut(index),
            _ => None,
        }
    }

    /// The meter states of the buses, in route order.
    pub fn buses_mut(&mut self) -> &mut [MeterState] {
        &mut self.buses
    }

    #[must_use]
    pub fn bus(&self, index: usize) -> Option<&MeterState> {
        self.buses.get(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pult_core::view::{Desk, FakeDesk};

    fn strip(element: &Element) -> &Strip {
        match &element.control {
            Control::Strip(strip) => strip,
            other => panic!("not a strip: {other:?}"),
        }
    }

    #[test]
    fn the_standard_console_is_a_strip_per_input_then_per_vca_then_per_bus() {
        let view = FakeDesk::new().view();
        let elements = standard(&view);
        let (inputs, rest) = elements.split_at(view.inputs.len());
        let (vcas, buses) = rest.split_at(view.vcas.len());
        assert_eq!(buses.len(), view.buses.len());
        for (index, element) in vcas.iter().enumerate() {
            assert_eq!(strip(element).owner, Owner::Vca(index));
        }
        for (index, element) in inputs.iter().enumerate() {
            assert_eq!(element.place, Place::InputRow);
            assert_eq!(strip(element).owner, Owner::Input(index));
        }
        for (index, element) in buses.iter().enumerate() {
            assert_eq!(element.place, Place::BusSection);
            assert_eq!(strip(element).owner, Owner::Bus(index));
        }
    }

    #[test]
    fn an_input_strip_binds_every_parameter_of_its_input() {
        let view = FakeDesk::new().view();
        let element = input_strip(1, &view);
        let addresses: Vec<String> = strip(&element)
            .parts
            .iter()
            .filter_map(|part| part.bind?.address(&view))
            .collect();
        let mut expected = vec!["input/2/pan".to_owned(), "input/2/pan".to_owned()];
        expected.extend(view.buses.iter().map(|b| format!("matrix/2/{}", b.name)));
        expected.extend(
            [
                "hpf", "lpf", "polarity", "gate", "comp", "mute", "solo", "automix", "gain",
                "meter", "gain",
            ]
            .map(|param| format!("input/2/{param}")),
        );
        assert_eq!(addresses, expected);
        assert!(
            strip(&element)
                .parts
                .iter()
                .all(|part| matches!(part.place, Place::Zone(_)))
        );
    }

    #[test]
    fn a_talkback_microphone_carries_the_talk_button() {
        let mut view = FakeDesk::new().view();
        let talk = |view: &MixerView| {
            strip(&input_strip(1, view))
                .parts
                .iter()
                .any(|part| part.bind == Some(Binding::Talk))
        };
        assert!(!talk(&view));
        view.inputs[1].talkback = true;
        assert!(talk(&view));
    }

    #[test]
    fn a_vca_strip_binds_its_vca_and_has_no_meter() {
        let view = FakeDesk::new().view();
        let element = vca_strip(0);
        let addresses: Vec<String> = strip(&element)
            .parts
            .iter()
            .filter_map(|part| part.bind?.address(&view))
            .collect();
        let params = ["safe", "mute", "gain", "gain"];
        assert_eq!(addresses, params.map(|param| format!("vca/Musik/{param}")));
    }

    #[test]
    fn a_spilled_vca_leaves_its_members_and_the_vcas() {
        let mut view = FakeDesk::new().view();
        view.vcas[0].buses = vec![1];
        let shown = |owner, spill| in_view(owner, spill, &view);
        assert!(shown(Owner::Input(1), None) && shown(Owner::Bus(0), None));
        assert!(shown(Owner::Input(0), Some(0)) && !shown(Owner::Input(1), Some(0)));
        assert!(shown(Owner::Bus(1), Some(0)) && !shown(Owner::Bus(0), Some(0)));
        assert!(shown(Owner::Vca(0), Some(0)));
        // A VCA that is gone hides nothing.
        assert!(shown(Owner::Input(1), Some(9)));
    }

    #[test]
    fn a_bus_strip_binds_its_bus() {
        let view = FakeDesk::new().view();
        let element = bus_strip(0);
        let addresses: Vec<String> = strip(&element)
            .parts
            .iter()
            .filter_map(|part| part.bind?.address(&view))
            .collect();
        assert_eq!(
            addresses,
            [
                "bus/A1/mix",
                "bus/A1/rec",
                "bus/A1/eq",
                "bus/A1/limit",
                "bus/A1/monitor",
                "bus/A1/mute",
                "bus/A1/dim",
                "bus/A1/gain",
                "bus/A1/meter",
                "bus/A1/gain"
            ]
        );
    }

    #[test]
    fn meters_are_kept_by_their_binding() {
        let view = FakeDesk::new().view();
        let mut meters = Meters::default();
        meters.fit(&view);
        let input = Binding::Input(0, InputParam::Meter);
        meters.get_mut(input).unwrap().mark_clipped();
        assert!(meters.get_mut(input).unwrap().clipped());
        assert!(
            !meters
                .get_mut(Binding::Bus(0, BusParam::Meter))
                .unwrap()
                .clipped()
        );
        assert!(
            meters
                .get_mut(Binding::Input(0, InputParam::Gain))
                .is_none()
        );
        assert!(
            meters
                .get_mut(Binding::Input(99, InputParam::Meter))
                .is_none()
        );
    }
}
