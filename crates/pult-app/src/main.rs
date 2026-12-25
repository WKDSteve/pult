//! `pult-app`: the console window over a running route (`pult-app studio.toml`) or the demo
//! desk (`pult-app --demo`). Without an argument it opens the profile opened last again
//! (`settings`); `--tray` does so with the window in the tray, one of the two ways the system can
//! start it on signing in (`options`).
//!
//! A release build is a window program: no console window opens with it. Text for the
//! command line goes to the terminal it was started from; without one (the Start menu, the
//! start with Windows) an error that ends the start is shown in a message box
//! (`appkit_core::console`).
//!
//! `pult-app --uninstall` (Windows) removes the install the program is part of; it is what the
//! entry in Settings > Apps runs (`uninstall`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

#[cfg(windows)]
#[allow(unsafe_code)]
mod ffi;
#[cfg(not(windows))]
#[path = "ffi_elsewhere.rs"]
mod ffi;
#[cfg(windows)]
mod uninstall;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use eframe::egui::{self, CentralPanel, Frame, ViewportCommand};
use pult_app::console::{self, ConsoleState};
use pult_app::newrate;
use pult_app::options;
use pult_app::settings::{self, AutoStart, Settings, Stored};
use pult_app::start::{self, Choice, Opening, Start, USAGE};
use pult_app::theme::Theme;
use pult_app::tray::{self, Answer, Close, Command, Tray};
use pult_core::view::{Action, Desk, FakeDesk, MixerView};
use pult_engine::EngineDesk;

// Debug builds abort on any allocation inside an audio callback, as the command line does
// (see pult-engine).
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// The desk is asked for a view about 30 times a second, as the contract expects; a view also
/// lets the engine look for lost devices.
const FRAME: Duration = Duration::from_millis(33);

/// Whose message it is, on stderr and as the title of a message box.
const TITLE: &str = "pult-app";

struct App {
    /// The profile from the command line, opened again on "Try again".
    profile: Option<PathBuf>,
    desk: Option<Box<dyn Desk>>,
    /// The control interface, once a real route plays; never for the demo.
    hub: Option<(pult_hub::Control, pult_hub::Pump)>,
    /// The MIDI controller, which runs with the hub: one owner per machine.
    midi: Option<pult_midi::Midi>,
    /// The profile while it opens in the background.
    opening: Option<Opening<EngineDesk>>,
    /// Why the profile did not open; shown on the start screen.
    problem: Option<String>,
    state: ConsoleState,
    clock: Instant,
    title: String,
    /// The icon in the notification area; `None` when the shell refused it, then closing quits.
    tray: Option<Tray>,
    /// What the tray and later starts ask for.
    commands: Receiver<Command>,
    window: Window,
    /// The options dialog is up.
    options_open: bool,
    /// Why the last choice in the options did not take; shown there.
    options_problem: Option<String>,
    /// What the window keeps between runs: the profile opened last, the start on signing in,
    /// and whether the user saw the hint on the first close.
    settings: Stored,
    /// Problems with the settings, for the log once a desk is open.
    notes: Vec<String>,
}

/// Where the window stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Window {
    Shown,
    /// The hint on the first close is up.
    Asking,
    /// In the tray: nothing is drawn, the desk is still asked for views.
    Hidden,
    /// Quitting from the tray menu or the hint: the next close is not stopped.
    Quitting,
}

impl App {
    fn new(start: &Start, ctx: &egui::Context, settings: Stored, note: Option<String>) -> Self {
        let (send, commands) = mpsc::channel();
        listen_for_later_starts(ctx, &send);
        let mut app = Self {
            profile: None,
            desk: None,
            hub: None,
            midi: None,
            opening: None,
            problem: None,
            state: ConsoleState::default(),
            clock: Instant::now(),
            title: String::new(),
            tray: None,
            commands,
            window: Window::Shown,
            options_open: false,
            options_problem: None,
            settings,
            notes: note.into_iter().collect(),
        };
        if let Err(problem) = follow_the_system(&mut app.settings, ffi::RUN_KEY, ffi::RUN_VALUE) {
            app.notes.push(problem);
        }
        let autostart = app.settings.settings.autostart;
        app.tray = Tray::new(ctx, "pult", autostart, &send).ok();
        let last = app.settings.settings.last_profile.as_deref();
        if *start == Start::Demo {
            app.use_desk(Box::new(FakeDesk::new()));
        } else if let Some(path) = start::profile_to_open(start, last) {
            // Kept whole, so it opens again from wherever the next start runs.
            app.profile = Some(std::path::absolute(&path).unwrap_or(path));
            app.open_profile(ctx);
        }
        if *start == Start::Tray {
            // The window starts hidden (see `main`); it shows when there is no tray to come
            // back from or nothing to play.
            app.window = Window::Hidden;
            if app.tray.is_none() || app.profile.is_none() {
                app.show(ctx);
            }
        }
        app
    }

    /// Opens the profile in the background; the start screen says so meanwhile.
    fn open_profile(&mut self, ctx: &egui::Context) {
        let Some(path) = self.profile.clone() else {
            return;
        };
        self.problem = None;
        self.opening = Some(Opening::spawn(ctx, move || EngineDesk::open(&path)));
    }

    /// Takes the desk or the problem once the profile is open.
    fn check_opening(&mut self, ctx: &egui::Context) {
        let Some(result) = self.opening.as_ref().and_then(Opening::poll) else {
            return;
        };
        self.opening = None;
        match result {
            Ok(desk) => {
                self.use_desk(Box::new(desk));
                if self.hub.is_none() {
                    match pult_hub::Control::start() {
                        Ok(hub) => {
                            self.hub = Some(hub);
                            self.midi = Some(pult_midi::Midi::start());
                        }
                        Err(why) => self.notes.push(format!("no control interface: {why}")),
                    }
                }
                let profile = self.profile.clone();
                self.change_settings(|s| s.last_profile = profile);
            }
            Err(problem) => {
                self.problem = Some(problem);
                // From the tray, nobody would see why nothing plays.
                if self.window == Window::Hidden {
                    self.show(ctx);
                }
            }
        }
    }

    /// Changes the settings and keeps them; a problem goes to the log.
    fn change_settings(&mut self, edit: impl FnOnce(&mut Settings)) {
        if let Err(problem) = self.settings.change(edit) {
            self.notes.push(problem);
        }
    }

    /// Makes the start on signing in what the user chose; the check in the tray and the options
    /// show what holds afterwards.
    fn choose_start(&mut self, choice: AutoStart) {
        let result = apply_start(
            &mut self.settings,
            ffi::RUN_KEY,
            ffi::RUN_VALUE,
            this_program,
            choice,
        );
        self.options_problem = result.as_ref().err().cloned();
        if let Err(problem) = result {
            self.notes.push(problem);
        }
        if let Some(tray) = &self.tray {
            tray.set_autostart(self.settings.settings.autostart);
        }
    }

    /// Turns the start on signing in over, from the check in the tray; the way it starts stays.
    fn turn_autostart(&mut self) {
        let mut choice = self.settings.settings.auto_start();
        choice.on = !choice.on;
        self.choose_start(choice);
    }

    fn use_desk(&mut self, desk: Box<dyn Desk>) {
        self.desk = Some(desk);
        self.problem = None;
        self.state = ConsoleState::default();
    }

    fn show(&mut self, ctx: &egui::Context) {
        self.window = Window::Shown;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn hide(&mut self, ctx: &egui::Context) {
        self.window = Window::Hidden;
        self.options_open = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }

    fn quit(&mut self, ctx: &egui::Context) {
        self.window = Window::Quitting;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// Ends the program when a client of the control interface asked for that.
    fn quit_if_asked(&mut self, ctx: &egui::Context) {
        let asked = self.hub.as_ref().is_some_and(|(_, pump)| pump.stop_asked());
        if asked && self.window != Window::Quitting {
            self.quit(ctx);
        }
    }

    /// Does what the tray asked for and what closing the window means.
    fn tray_and_close(&mut self, ctx: &egui::Context) {
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Show => self.show(ctx),
                Command::Quit => self.quit(ctx),
                Command::Autostart => self.turn_autostart(),
            }
        }
        if !ctx.input(|i| i.viewport().close_requested()) || self.window == Window::Quitting {
            return;
        }
        let told = self.settings.settings.told_about_tray;
        match tray::on_close(self.tray.is_some(), self.desk.is_some(), told) {
            Close::Quit => {}
            Close::Hide => {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.hide(ctx);
            }
            Close::Ask => {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.window = Window::Asking;
            }
        }
    }

    /// Draws the options while they are up; a dialog over whatever the window shows.
    fn options(&mut self, ui: &mut egui::Ui, view: Option<&MixerView>) {
        if !self.options_open || self.window != Window::Shown {
            return;
        }
        let start = self.settings.settings.auto_start();
        let answer = options::show(ui, start, self.options_problem.as_deref(), view);
        if let (Some(action), Some(desk), Some(view)) = (answer.action, &mut self.desk, view) {
            self.state.act(desk.as_mut(), view.elapsed, action);
        }
        if let Some(choice) = answer.choice {
            self.choose_start(choice);
        }
        if answer.close {
            self.options_open = false;
            self.options_problem = None;
        }
    }

    /// Asks about a device that is back at another rate, one after the other; the other dialogs go
    /// first.
    fn ask_about_rates(&mut self, ui: &mut egui::Ui, view: &MixerView) {
        if self.options_open || self.window != Window::Shown {
            return;
        }
        let waiting = view.rate_questions.iter().find(|asked| !asked.declined);
        let (Some(asked), Some(desk)) = (waiting, &mut self.desk) else {
            return;
        };
        if let Some(accept) = newrate::ask(ui, asked) {
            let action = Action::TakeRate {
                target: asked.target,
                rate: Some(asked.now.rate),
                accept,
            };
            self.state.act(desk.as_mut(), view.elapsed, action);
        }
    }

    /// The window title: the profile's file name, or what is shown instead.
    fn wanted_title(&self) -> String {
        let name = match (&self.desk, &self.profile) {
            (Some(_), Some(path)) => path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into(),
            ),
            (Some(_), _) => "demo".to_owned(),
            (None, _) => return "pult".to_owned(),
        };
        format!("pult · {name}")
    }
}

impl eframe::App for App {
    /// What happens whether or not the window shows: eframe calls only this while the window
    /// is hidden, so the tray, later starts and the opening profile are handled here.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let title = self.wanted_title();
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            if let Some(tray) = &self.tray {
                tray.set_tooltip(&title);
            }
            self.title = title;
        }
        self.tray_and_close(ctx);
        self.check_opening(ctx);
        if self.window == Window::Hidden {
            // Still asked for views: the engine looks for lost devices then, and the events
            // view keeps what happened meanwhile.
            if let Some(desk) = &mut self.desk {
                let mut view = desk.view();
                self.state.take(&view);
                if let (Some((_, pump)), Some(midi)) = (&mut self.hub, &mut self.midi) {
                    for line in pult_midi::serve(pump, midi, desk.as_mut(), &mut view) {
                        self.state.remote(view.elapsed, &line);
                    }
                }
                for note in self.notes.drain(..) {
                    self.state.settings_problem(view.elapsed, &note);
                }
            }
            self.quit_if_asked(ctx);
            ctx.request_repaint_after(FRAME);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.window == Window::Hidden {
            // The last pass before the window goes; `logic` takes over.
            return;
        }
        if let Some(desk) = &mut self.desk {
            let now = self.clock.elapsed().as_secs_f64();
            let mut view = desk.view();
            for note in self.notes.drain(..) {
                self.state.settings_problem(view.elapsed, &note);
            }
            if let (Some((_, pump)), Some(midi)) = (&mut self.hub, &mut self.midi) {
                for line in pult_midi::serve(pump, midi, desk.as_mut(), &mut view) {
                    self.state.remote(view.elapsed, &line);
                }
            }
            for action in console::show(ui, &view, &mut self.state, now) {
                self.state.act(desk.as_mut(), view.elapsed, action);
            }
            if self.state.take_options_asked() {
                self.options_open = true;
            }
            self.options(ui, Some(&view));
            self.ask_about_rates(ui, &view);
            if self.window == Window::Asking {
                match tray::hint(ui) {
                    Some(Answer::ToTray) => {
                        self.change_settings(|s| s.told_about_tray = true);
                        self.hide(&ctx);
                    }
                    Some(Answer::Quit) => self.quit(&ctx),
                    Some(Answer::Cancel) => self.window = Window::Shown,
                    None => {}
                }
            }
            self.quit_if_asked(&ctx);
            ctx.request_repaint_after(FRAME);
            return;
        }
        let base = Theme::current().palette.base;
        let opening = self.opening.is_some();
        let choice = CentralPanel::default()
            .frame(Frame::new().fill(base))
            .show(ui, |ui| {
                if opening {
                    start::starting(ui, self.profile.as_deref());
                    None
                } else {
                    start::screen(ui, self.profile.as_deref(), self.problem.as_deref())
                }
            })
            .inner;
        match choice {
            Some(Choice::Options) => self.options_open = true,
            Some(Choice::Retry) => self.open_profile(ui.ctx()),
            Some(Choice::Demo) => {
                self.profile = None;
                self.use_desk(Box::new(FakeDesk::new()));
            }
            None => {}
        }
        self.options(ui, None);
    }
}

/// The path of this program, as the system can be told it.
fn this_program() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("where is pult-app? {e}"))?;
    exe.to_str()
        .map(str::to_owned)
        .ok_or_else(|| "the path of pult-app cannot be written down: it is not Unicode".to_owned())
}

/// Makes the start on signing in at `key`, `name` what `choice` says: the system first, then the
/// settings, so these never claim what the system did not take.
fn apply_start(
    stored: &mut Stored,
    key: &str,
    name: &str,
    program: impl FnOnce() -> Result<String, String>,
    choice: AutoStart,
) -> Result<(), String> {
    let exe = if choice.on { Some(program()?) } else { None };
    ffi::set_run(key, name, exe.as_deref().map(|exe| (exe, choice.mode)))
        .map_err(|e| format!("could not change the start on signing in: {e}"))?;
    stored.change(|s| s.set_auto_start(choice))
}

/// Takes the start on signing in from the system at `key`, `name`: what it will do counts, not
/// what was noted here. An uninstall takes the value away and leaves the settings, and an install
/// after it must not show a check that holds nothing; the way it starts is kept for next time.
fn follow_the_system(stored: &mut Stored, key: &str, name: &str) -> Result<(), String> {
    let system = ffi::run_start(key, name);
    let kept = stored.settings.start_mode;
    stored.change(|s| {
        s.set_auto_start(AutoStart {
            on: system.is_some(),
            mode: system.unwrap_or(kept),
        });
    })
}

/// Shows the window when another start of pult-app asks for it (see `main`).
fn listen_for_later_starts(ctx: &egui::Context, commands: &Sender<Command>) {
    let (send, ctx) = (commands.clone(), ctx.clone());
    ffi::listen_for_show(ffi::SHOW, move || {
        let _ = send.send(Command::Show);
        ctx.request_repaint();
    });
}

/// Whether a start that finds pult-app running brings its window up: all but the start in the
/// background (`--tray`), which then has nothing to do and leaves the window where it is.
fn brings_up_the_window(start: &Start) -> bool {
    *start != Start::Tray
}

/// What a start says and how it ends when another pult-app runs already, which `shown` its
/// window or did not answer. Quiet when it only meant to bring the window up.
fn later_start(start: &Start, shown: bool) -> (Option<&'static str>, ExitCode) {
    match (shown, start) {
        (true, Start::Nothing) => (None, ExitCode::SUCCESS),
        (true, _) => (
            Some("already running; showed its window and left this start out"),
            ExitCode::SUCCESS,
        ),
        (false, _) => (
            Some("already running, but its window did not answer"),
            ExitCode::FAILURE,
        ),
    }
}

/// Shows a panic of the calling thread (the one of the window) in a message box when nobody reads
/// stderr. Every other thread keeps the usual hook: the box blocks the thread that panicked until
/// somebody closes it, and the engine waits for its threads when a route ends.
fn report_panics_of_this_thread() {
    let usual = std::panic::take_hook();
    appkit_core::console::report_panics(TITLE);
    let shown = std::panic::take_hook();
    let window = std::thread::current().id();
    std::panic::set_hook(Box::new(move |info| {
        by_thread(window, &*shown, &*usual)(info);
    }));
}

/// `on` when the calling thread is `thread`, else `off`.
fn by_thread<'a, F: ?Sized>(thread: ThreadId, on: &'a F, off: &'a F) -> &'a F {
    if std::thread::current().id() == thread {
        on
    } else {
        off
    }
}

fn main() -> ExitCode {
    // The entry in Settings > Apps: the program removes its own install and never opens the
    // console window (see `uninstall`).
    #[cfg(windows)]
    if std::env::args().skip(1).any(|arg| arg == "--uninstall") {
        appkit_core::console::attach_parent();
        return uninstall::run(&uninstall::PRODUCT, std::env::args().skip(1));
    }
    // `--check-start`: would the window start? One line, no window, no device, no claim of the
    // instance (`pult_app::check_start`).
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(asked) = appkit_core::check_start::requested(&args) {
        let code = match asked {
            Ok(()) => appkit_core::check_start::answer(&pult_app::check_start::report(
                settings::default_path(),
            )),
            Err(why) => appkit_core::check_start::usage(&format!("pult-app: {why}")),
        };
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    let start = start::parse(std::env::args().skip(1));
    if !matches!(
        start,
        Ok(Start::Profile(_) | Start::Demo | Start::Nothing | Start::Tray)
    ) {
        appkit_core::console::attach_parent();
    }
    let start = match start {
        Ok(Start::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Start::Version) => {
            println!("pult-app {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(start) => start,
        Err(err) => {
            appkit_core::console::report(TITLE, &format!("{err}\n\n{USAGE}"));
            return ExitCode::from(2);
        }
    };
    // One instance per session: a second start shows the running window and ends, instead of
    // a second route on the same devices.
    let Some(_instance) = ffi::claim(ffi::INSTANCE) else {
        if !brings_up_the_window(&start) {
            return ExitCode::SUCCESS;
        }
        let shown = ffi::ask_to_show(ffi::SHOW, Duration::from_secs(3));
        let (note, code) = later_start(&start, shown);
        if let Some(note) = note {
            appkit_core::console::attach_parent();
            if code == ExitCode::SUCCESS {
                eprintln!("{TITLE}: {note}");
            } else {
                appkit_core::console::report(TITLE, note);
            }
        }
        return code;
    };
    report_panics_of_this_thread();
    let (settings, note) = Stored::load(settings::default_path());
    let viewport = egui::ViewportBuilder::default()
        .with_title("pult")
        // eframe shows the window after its first painted frame, and paints none while it
        // is hidden: from the tray, nothing flashes up.
        .with_visible(start != Start::Tray)
        .with_inner_size([1280.0, 760.0])
        .with_min_inner_size([640.0, 560.0]);
    let options = eframe::NativeOptions {
        // Without its icon the window still opens, with the default of the system.
        viewport: match tray::window_icon() {
            Ok(icon) => viewport.with_icon(icon),
            Err(_) => viewport,
        },
        ..Default::default()
    };
    let result = eframe::run_native(
        "pult",
        options,
        Box::new(|cc| {
            Theme::current().apply(&cc.egui_ctx);
            Ok(Box::new(App::new(&start, &cc.egui_ctx, settings, note)))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            appkit_core::console::attach_parent();
            appkit_core::console::report(TITLE, &format!("the window did not open: {err}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pult_app::settings::StartMode;

    #[test]
    fn a_later_start_says_what_happened() {
        assert_eq!(
            later_start(&Start::Nothing, true),
            (None, ExitCode::SUCCESS)
        );
        let (note, code) = later_start(&Start::Demo, true);
        assert!(note.unwrap().contains("showed its window"));
        assert_eq!(code, ExitCode::SUCCESS);
        let (note, code) = later_start(&Start::Nothing, false);
        assert!(note.unwrap().contains("did not answer"));
        assert_eq!(code, ExitCode::FAILURE);
    }

    #[test]
    fn only_the_thread_of_the_window_stops_for_a_message_box() {
        let window = std::thread::current().id();
        assert_eq!(by_thread(window, "box", "stderr"), "box");
        let engine = std::thread::spawn(move || by_thread(window, "box", "stderr"));
        assert_eq!(engine.join().unwrap(), "stderr");
    }

    #[test]
    fn only_the_start_in_the_background_leaves_a_running_window_alone() {
        assert!(!brings_up_the_window(&Start::Tray));
        assert!(brings_up_the_window(&Start::Nothing));
        assert!(brings_up_the_window(&Start::Demo));
        assert!(brings_up_the_window(&Start::Profile(PathBuf::from(
            "a.toml"
        ))));
    }

    const EXE: &str = "/opt/my apps/pult-app";

    /// A settings file of one test; `place` keeps the start of that test apart from the system's.
    struct Place {
        place: ffi::TestPlace,
        file: PathBuf,
    }

    impl Place {
        fn new(what: &str) -> Self {
            let file = std::env::temp_dir()
                .join(format!("pult-app-main-{what}-{}", std::process::id()))
                .join("settings.toml");
            let _ = std::fs::remove_dir_all(file.parent().unwrap());
            Self {
                place: ffi::TestPlace::new(what),
                file,
            }
        }

        /// The settings as the next start of pult finds them: read again, then the system asked.
        fn restarted(&self) -> Stored {
            let (mut stored, note) = Stored::load(Some(self.file.clone()));
            assert_eq!(note, None);
            follow_the_system(&mut stored, self.place.key(), "pult").unwrap();
            stored
        }

        fn choose(&self, stored: &mut Stored, choice: AutoStart) {
            apply_start(
                stored,
                self.place.key(),
                "pult",
                || Ok(EXE.to_owned()),
                choice,
            )
            .unwrap();
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.file.parent().unwrap());
        }
    }

    #[test]
    fn a_choice_reaches_the_system_and_survives_a_restart() {
        let place = Place::new("choice");
        let key = place.place.key();
        let mut stored = place.restarted();
        assert_eq!(stored.settings.auto_start(), AutoStart::default(), "off");
        assert_eq!(ffi::run_start(key, "pult"), None);

        let tray = AutoStart {
            on: true,
            mode: StartMode::Tray,
        };
        place.choose(&mut stored, tray);
        assert_eq!(ffi::run_start(key, "pult"), Some(StartMode::Tray));
        assert_eq!(place.restarted().settings.auto_start(), tray);

        let window = AutoStart {
            on: true,
            mode: StartMode::Window,
        };
        place.choose(&mut stored, window);
        assert_eq!(ffi::run_start(key, "pult"), Some(StartMode::Window));
        assert_eq!(place.restarted().settings.auto_start(), window);
    }

    #[test]
    fn turning_it_off_takes_the_start_away_and_keeps_the_way_it_starts() {
        let place = Place::new("off");
        let key = place.place.key();
        let mut stored = place.restarted();
        let window = AutoStart {
            on: true,
            mode: StartMode::Window,
        };
        place.choose(&mut stored, window);
        let off = AutoStart {
            on: false,
            mode: StartMode::Window,
        };
        place.choose(&mut stored, off);
        assert_eq!(ffi::run_start(key, "pult"), None);
        let mut again = place.restarted();
        assert_eq!(again.settings.auto_start(), off);
        place.choose(&mut again, AutoStart { on: true, ..off });
        assert_eq!(ffi::run_start(key, "pult"), Some(StartMode::Window));
    }

    #[test]
    fn what_the_system_has_counts_over_what_was_noted() {
        let place = Place::new("system");
        let key = place.place.key();
        let mut stored = place.restarted();
        place.choose(
            &mut stored,
            AutoStart {
                on: true,
                mode: StartMode::Window,
            },
        );
        // An uninstall takes the value away and leaves the settings.
        ffi::set_run(key, "pult", None).unwrap();
        let stored = place.restarted();
        assert_eq!(
            stored.settings.auto_start(),
            AutoStart {
                on: false,
                mode: StartMode::Window
            },
            "no check that holds nothing, the way it starts stays for next time"
        );
        // Another copy of pult set it the other way.
        ffi::set_run(key, "pult", Some((EXE, StartMode::Tray))).unwrap();
        assert_eq!(
            place.restarted().settings.auto_start(),
            AutoStart {
                on: true,
                mode: StartMode::Tray
            }
        );
    }

    #[test]
    fn a_choice_the_system_did_not_take_is_not_claimed() {
        let place = Place::new("refused");
        let key = place.place.key();
        let mut stored = place.restarted();
        let refused = apply_start(
            &mut stored,
            key,
            "pult",
            || Err("no path".to_owned()),
            AutoStart {
                on: true,
                mode: StartMode::Window,
            },
        );
        assert!(refused.is_err());
        assert_eq!(stored.settings.auto_start(), AutoStart::default());
        assert_eq!(ffi::run_start(key, "pult"), None);
    }

    #[test]
    fn turning_it_off_does_not_need_the_path_of_the_program() {
        let place = Place::new("nopath");
        let mut stored = place.restarted();
        let off = AutoStart::default();
        let result = apply_start(
            &mut stored,
            place.place.key(),
            "pult",
            || Err("no path".to_owned()),
            off,
        );
        assert_eq!(result, Ok(()));
    }
}
