//! `pult-app --check-start`: would the window start? One line `appkit-check-start/1` (appkit's
//! `appkit_core::check_start`), with no window, no audio device and no claim of the one instance.
//!
//! The checks:
//! - **settings**: `%APPDATA%\pult\settings.toml` reads (none yet is fine, as at a first start); a file that does not
//!   read would make the window start on the defaults and keep nothing.
//! - **profile**: the profile a start without an argument opens again (the one opened last) reads as a profile; none
//!   is fine, the window then shows how to start. Its devices are not opened.
//!
//! A green line proves no render: the window (eframe, its renderer) and the route on the devices only start for real.

use std::path::PathBuf;

use appkit_core::check_start::{Check, Report};

use crate::settings::Stored;
use crate::start::{self, Start};

/// The checks, for the settings file at `settings` (`settings::default_path()` in the program).
#[must_use]
pub fn report(settings: Option<PathBuf>) -> Report {
    let shown = settings
        .as_ref()
        .map_or_else(|| "no APPDATA".to_owned(), |p| p.display().to_string());
    let (stored, note) = Stored::load(settings);
    let settings = match note {
        None => Check::new("settings", true, shown),
        Some(why) => Check::new("settings", false, why),
    };
    let last = stored.settings.last_profile.as_deref();
    let profile = match start::profile_to_open(&Start::Nothing, last) {
        None => Check::new(
            "profile",
            true,
            "none opened yet; the window shows how to start",
        ),
        Some(path) => match pult_engine::profile::load(&path) {
            Ok(_) => Check::new("profile", true, path.display().to_string()),
            Err(e) => Check::new("profile", false, e.to_string()),
        },
    };
    Report::new(env!("CARGO_PKG_VERSION"), vec![settings, profile])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A folder of this test only, removed again at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(what: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "pult-app-check-start-{what}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("pult")).unwrap();
            Self(dir)
        }

        fn settings(&self) -> PathBuf {
            self.0.join("pult").join("settings.toml")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn checks(r: &Report) -> Vec<(&str, bool)> {
        r.checks.iter().map(|c| (c.name.as_str(), c.ok)).collect()
    }

    #[test]
    fn a_first_start_holds_with_no_settings_and_no_profile() {
        let folder = Folder::new("first");
        let r = report(Some(folder.settings()));
        assert_eq!(checks(&r), [("settings", true), ("profile", true)]);
        assert_eq!(r.proves, "no window");
        assert_eq!(r.exit_code(), 0);
    }

    #[test]
    fn settings_that_do_not_read_and_a_profile_that_is_no_profile_are_red() {
        let folder = Folder::new("red");
        fs::write(folder.settings(), "this is = = not toml").unwrap();
        let r = report(Some(folder.settings()));
        assert_eq!(checks(&r), [("settings", false), ("profile", true)]);
        assert_ne!(r.exit_code(), 0);

        let profile = folder.0.join("studio.toml");
        fs::write(&profile, "[[bus]]\nname = 3\n").unwrap();
        let line = format!("last_profile = {:?}\n", profile.display().to_string());
        fs::write(folder.settings(), line).unwrap();
        let r = report(Some(folder.settings()));
        assert_eq!(checks(&r), [("settings", true), ("profile", false)]);
        assert!(
            r.checks[1].detail.contains("studio.toml"),
            "{:?}",
            r.checks[1]
        );
    }

    #[test]
    fn the_profile_opened_last_reads_without_its_devices() {
        let folder = Folder::new("profile");
        let profile = folder.0.join("studio.toml");
        fs::write(
            &profile,
            "[[bus]]\nname = \"A1\"\ndevice = \"No Such Device\"\n\n[[input]]\ndevice = \"Nor This\"\nbuses = [\"A1\"]\n",
        )
        .unwrap();
        let line = format!("last_profile = {:?}\n", profile.display().to_string());
        fs::write(folder.settings(), line).unwrap();
        let r = report(Some(folder.settings()));
        assert_eq!(checks(&r), [("settings", true), ("profile", true)]);
    }

    #[test]
    fn without_appdata_nothing_is_kept_and_that_is_said() {
        let r = report(None);
        assert_eq!(checks(&r), [("settings", false), ("profile", true)]);
    }
}
