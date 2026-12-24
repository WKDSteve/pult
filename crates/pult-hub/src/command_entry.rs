//! The command `pult` in any new terminal (APP-13): a starter in the family folder and that folder once on the `PATH`
//! of the user.
//!
//! The work is the kit's (`appkit_hub::cli_entry`, the same files and the same `PATH` entry as every app of the
//! family): a starter `pult.cmd` (and `pult` for Git Bash) in `<family>\bin` that starts `pult.exe` with all arguments
//! and hands its exit code back, and that one folder once on the `PATH` of the user (`HKCU\Environment`, the type of the
//! value kept, `WM_SETTINGCHANGE` after). `pult command install` (`pult install` does it too) and `pult command remove`
//! (`scripts/uninstall.ps1`, and `pult-app --uninstall` through [`remove_after_uninstall`]) are the two ends.
//!
//! The `PATH` of the user is only ever written for the real family folder: a run with `APPKIT_FAMILY_DIR` set (the
//! tests) writes its starter there and leaves the registry alone.

use std::path::Path;

use appkit_hub::cli_entry;
pub use appkit_hub::cli_entry::{SystemPath, UserPath};
use appkit_hub::env::Env;

/// The name of the command: the app's, not the program's (`pult-app` is the window).
pub const COMMAND: &str = "pult";

/// The `PATH` store to use: none for the tests of a family folder of their own, for `--no-path`, and where no `PATH`
/// of the user is kept (Linux and macOS: `~/.local/bin` is on it already).
fn path_for<'a>(env: &Env, no_path: bool, store: &'a dyn UserPath) -> Option<&'a dyn UserPath> {
    let own_family = env.get(appkit_core::family::FAMILY_DIR_VAR).is_some();
    (!(no_path || own_family || !cfg!(windows))).then_some(store)
}

/// Write the starter for `program` (the `pult.exe` of the install) and, unless `no_path`, put its folder on the `PATH`
/// through `store`. Returns the lines for the person.
///
/// # Errors
///
/// The starter cannot be written.
pub fn install(
    program: &Path,
    env: &Env,
    store: &dyn UserPath,
    no_path: bool,
) -> Result<String, String> {
    cli_entry::install(COMMAND, program, env, path_for(env, no_path, store))
}

/// Take the starter away, and with the last one of the family the folder and its `PATH` entry. Returns the lines.
///
/// # Errors
///
/// A starter that is there cannot be removed.
pub fn remove(env: &Env, store: &dyn UserPath) -> Result<String, String> {
    cli_entry::uninstall(COMMAND, env, path_for(env, false, store))
}

/// What `pult-app --uninstall` adds after the kit's removal: when `program` (the `pult.exe` of the install) was there
/// before and is gone now, the install is removed and the starter goes too. A removal the person declined or that was
/// refused leaves it where it is, and a folder that was no install never had it: the starter of another install stays.
/// Returns the lines for the person.
///
/// # Errors
///
/// The starter cannot be removed.
pub fn remove_after_uninstall(
    program: &Path,
    was_there: bool,
    env: &Env,
    store: &dyn UserPath,
) -> Result<String, String> {
    if !was_there || program.exists() {
        return Ok(String::new());
    }
    remove(env, store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::PathBuf;

    #[derive(Default)]
    struct Fake {
        value: RefCell<Option<(String, bool)>>,
    }

    impl UserPath for Fake {
        fn read(&self) -> Result<Option<(String, bool)>, String> {
            Ok(self.value.borrow().clone())
        }
        fn write(&self, value: &str, expand: bool) -> Result<(), String> {
            *self.value.borrow_mut() = Some((value.to_owned(), expand));
            Ok(())
        }
    }

    fn scratch(name: &str) -> PathBuf {
        // temp-dir-ok: a folder of this test, removed at its end.
        let dir = std::env::temp_dir().join(format!("pult-cmd-{name}-{}", std::process::id())); // temp-dir-ok
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch folder");
        dir
    }

    #[test]
    fn install_writes_the_starter_and_remove_takes_it_away_without_touching_the_path() {
        let root = scratch("family");
        let env = Env::from_pairs([
            (
                appkit_core::family::FAMILY_DIR_VAR,
                root.as_os_str().to_owned(),
            ),
            ("LOCALAPPDATA", root.as_os_str().to_owned()),
        ]);
        let fake = Fake::default();
        let program = root.join("pult.exe");
        let said = install(&program, &env, &fake, false).expect("install");
        assert!(said.contains("pult"), "{said}");
        let starter = root
            .join("bin")
            .join(if cfg!(windows) { "pult.cmd" } else { "pult" });
        let text = std::fs::read_to_string(&starter).expect("the starter");
        assert!(text.contains("appkit starter"), "{text}");
        assert!(
            fake.value.borrow().is_none(),
            "a test family folder never writes the PATH"
        );
        remove(&env, &fake).expect("remove");
        assert!(!starter.exists());
        assert!(fake.value.borrow().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_starter_goes_with_the_install_only_when_the_install_was_there_and_is_gone() {
        let root = scratch("after");
        let env = Env::from_pairs([
            (
                appkit_core::family::FAMILY_DIR_VAR,
                root.as_os_str().to_owned(),
            ),
            ("LOCALAPPDATA", root.as_os_str().to_owned()),
        ]);
        let fake = Fake::default();
        let program = root.join("pult.exe");
        install(&program, &env, &fake, false).expect("install");
        let starter = root
            .join("bin")
            .join(if cfg!(windows) { "pult.cmd" } else { "pult" });

        // Declined or refused: the program is still there. A folder that was no install: it never was.
        std::fs::write(&program, b"x").expect("program");
        remove_after_uninstall(&program, true, &env, &fake).expect("declined");
        assert!(starter.exists(), "the program is still there");
        std::fs::remove_file(&program).expect("gone");
        remove_after_uninstall(&program, false, &env, &fake).expect("no install");
        assert!(
            starter.exists(),
            "a folder that was no install takes nothing"
        );

        remove_after_uninstall(&program, true, &env, &fake).expect("removed");
        assert!(!starter.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn the_real_family_folder_goes_on_the_path_once_unless_no_path_and_comes_off_again() {
        let local = scratch("local");
        let env = Env::from_pairs([("LOCALAPPDATA", local.as_os_str().to_owned())]);
        let program = local.join("pult").join("bin").join("pult.exe");
        let fake = Fake::default();
        *fake.value.borrow_mut() = Some((r"C:\Tools;%USERPROFILE%\bin".to_owned(), true));

        install(&program, &env, &fake, true).expect("no path");
        assert_eq!(
            fake.value.borrow().as_ref().map(|v| v.0.as_str()),
            Some(r"C:\Tools;%USERPROFILE%\bin")
        );

        install(&program, &env, &fake, false).expect("install");
        install(&program, &env, &fake, false).expect("again");
        let (value, expand) = fake.value.borrow().clone().expect("path");
        assert!(expand, "the type of the value stays");
        assert_eq!(
            value,
            r"C:\Tools;%USERPROFILE%\bin;%LOCALAPPDATA%\appkit-family\bin"
        );

        remove(&env, &fake).expect("remove");
        assert_eq!(
            fake.value.borrow().as_ref().map(|v| v.0.as_str()),
            Some(r"C:\Tools;%USERPROFILE%\bin")
        );
        let _ = std::fs::remove_dir_all(&local);
    }
}
