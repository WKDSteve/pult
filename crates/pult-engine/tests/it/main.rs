//! The integration tests of pult-engine as one test program: every file directly in `tests/` would be a program of
//! its own that links the whole library again, and cargo runs the programs one after the other, so the long renders
//! (clicks, drift) waited for each other. Run one module with `cargo test -p pult-engine --test it <module>::`.
//!
//! `clicks_sabotage.rs` stays a program of its own: it switches the smoothing of all ramps off for its whole process
//! (`pult_core::ramp::sabotage_smoothing`), which would make the tests here click.

#[path = "../sequence/mod.rs"]
mod sequence;

mod automix;
mod backup_device;
mod bus_comp;
mod bus_delay;
mod bus_mix;
mod channel_strip;
mod clicks;
mod deess;
mod dim_talkback;
mod drift_ideal;
mod ducking;
mod dynamic_eq;
mod input_eq;
mod input_latency;
mod input_stage;
mod loudness;
mod mix_minus;
mod monitor_bus;
mod multiband;
mod new_rate;
mod own_values;
mod route_end;
mod sends;
mod sidechain;
mod vca;
