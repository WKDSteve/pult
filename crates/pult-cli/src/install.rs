//! `pult install` (Windows): the program puts the release it lies in in place, in its own process.
//!
//! The counterpart of `pult-app --uninstall`. The work is `appkit-install`'s: the unpacked zip is
//! checked before anything is written, the files go in place all or nothing, then the Start menu
//! entry, the optional desktop shortcut and the entry in Settings > Apps are made, and a step that
//! fails takes the earlier ones back. No script is run, so no execution policy is in the way and no
//! download has to lose its Mark-of-the-Web.
//!
//! Here is what only pult has: the layout of its release, where the places come from (the options,
//! the `PULT_*` variables), the command `pult` of the terminal, the start with Windows that follows
//! the install, and what is said about a pult that runs: Windows lets a running program be renamed,
//! so the sound goes on with the old one until it is closed.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use appkit_hub::winreg;
use appkit_install::{Native, Places, Product, System};
use pult_hub::Env;
use pult_hub::command_entry::{self, SystemPath};

use crate::args::InstallSpec;

/// The programs of a release, beside each other (the hub looks for both in one folder).
const PROGRAMS: [&str; 2] = ["pult.exe", "pult-app.exe"];

/// pult as the release zip holds it (`scripts/package-release.ps1`).
const PRODUCT: Product = Product {
    name: "pult",
    display_name: "pult",
    publisher: "WKDSteve",
    description: "pult: the personal virtual audio mixer",
    link: "pult.lnk",
    program: "pult-app.exe",
    program_dir: "",
    programs: &PROGRAMS,
    top_level: &[
        "pult.exe",
        "pult-app.exe",
        "example-profile.toml",
        "LICENSE",
        "README.md",
        "VERSION",
    ],
    not_installed: &[],
    required: &["example-profile.toml", "LICENSE", "README.md"],
    swept_dirs: &[],
    // The script earlier releases installed; `pult-app --uninstall` does its work.
    legacy: &["uninstall.ps1"],
};

/// The value of the start with Windows; `pult-app` writes it.
const RUN_VALUE: &str = "pult";

/// The folders of the user, where neither an option nor a variable names another.
#[derive(Debug, Default)]
struct Defaults {
    local_app_data: Option<PathBuf>,
    start_menu: Option<PathBuf>,
    desktop: Option<PathBuf>,
}

fn system_defaults() -> Defaults {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    // Where the shell has them now: the desktop of many accounts lies in OneDrive.
    let shell = |name: &str| {
        winreg::get(
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders",
            name,
        )
        .ok()
        .flatten()
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
    };
    Defaults {
        local_app_data: var("LOCALAPPDATA"),
        start_menu: shell("Programs")
            .or_else(|| var("APPDATA").map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs"))),
        desktop: shell("Desktop").or_else(|| var("USERPROFILE").map(|d| d.join("Desktop"))),
    }
}

/// An absolute folder that is not a drive root, without a trailing separator.
fn place(dir: &str) -> Result<PathBuf, String> {
    let path = Path::new(dir);
    if dir.contains('"') || !path.is_absolute() {
        return Err(format!("not an absolute path: '{dir}'"));
    }
    let whole = std::path::absolute(path).map_err(|e| format!("not a path: '{dir}': {e}"))?;
    if whole.parent().is_none() {
        return Err(format!("a drive root is no place for this: '{dir}'"));
    }
    Ok(whole.components().collect())
}

/// The key below `HKEY_CURRENT_USER` that `root` names (`HKCU:\Software`, as PowerShell writes it).
fn registry_root(root: &str) -> Result<String, String> {
    let root = root.trim_end_matches('\\');
    [r"HKCU:\", r"Registry::HKEY_CURRENT_USER\"]
        .iter()
        .find_map(|hive| {
            let head = root.get(..hive.len())?;
            head.eq_ignore_ascii_case(hive).then(|| &root[hive.len()..])
        })
        .filter(|key| !key.is_empty() && !key.contains('"'))
        .map(str::to_owned)
        .ok_or_else(|| format!("not a key below HKCU: '{root}'"))
}

fn same(a: &Path, b: &Path) -> bool {
    let fold = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    fold(a) == fold(b)
}

/// Where the install goes: the option, else the `PULT_*` variable, else the folder of the user.
fn places(
    spec: &InstallSpec,
    env: &dyn Fn(&str) -> Option<OsString>,
    defaults: &Defaults,
) -> Result<Places, String> {
    let setting = |given: &Option<String>, name: &str| {
        given.clone().or_else(|| {
            env(name)
                .filter(|v| !v.is_empty())
                .map(|v| v.to_string_lossy().into_owned())
        })
    };
    let folder = |given: &Option<String>, name: &str, default: Option<PathBuf>| {
        let dir = setting(given, name)
            .or_else(|| default.map(|d| d.to_string_lossy().into_owned()))
            .ok_or_else(|| format!("no folder for {name}: name one"))?;
        place(&dir)
    };
    let install = folder(
        &spec.install_dir,
        "PULT_INSTALL_DIR",
        defaults
            .local_app_data
            .as_ref()
            .map(|d| d.join(r"pult\bin")),
    )?;
    let start_menu = folder(
        &spec.start_menu_dir,
        "PULT_START_MENU_DIR",
        defaults.start_menu.clone(),
    )?;
    let desktop = if spec.desktop_shortcut {
        Some(folder(
            &spec.desktop_dir,
            "PULT_DESKTOP_DIR",
            defaults.desktop.clone(),
        )?)
    } else {
        None
    };
    let software = match setting(&spec.registry_root, "PULT_REGISTRY_ROOT") {
        Some(root) => registry_root(&root)?,
        None => "Software".to_owned(),
    };
    let own = |dir: &Path, default: Option<&PathBuf>| default.is_some_and(|d| same(dir, d));
    Ok(Places {
        own_start_menu: own(&start_menu, defaults.start_menu.as_ref()),
        own_desktop: desktop
            .as_deref()
            .is_some_and(|d| own(d, defaults.desktop.as_ref())),
        install,
        start_menu,
        desktop,
        software,
    })
}

/// Whether `dir` holds a pult install: a program of ours (also a `.new`/`.old` left by a cut short
/// install), or the `VERSION` of a release with a file only pult's has.
fn is_installation(dir: &Path) -> bool {
    let program = PROGRAMS.iter().any(|name| {
        ["", ".new", ".old"]
            .iter()
            .any(|suffix| dir.join(format!("{name}{suffix}")).is_file())
    });
    let release = ["example-profile.toml", "uninstall.ps1"]
        .iter()
        .any(|name| dir.join(name).is_file());
    program || (release && dir.join("VERSION").is_file())
}

/// `appkit-install` takes a lone `VERSION` for an install; a folder that holds something else than
/// pult is refused here, its `README.md` would be replaced.
fn check_target(dir: &Path) -> Result<(), String> {
    let holds_something = || fs::read_dir(dir).map_or(true, |mut items| items.next().is_some());
    if dir.is_dir() && !is_installation(dir) && holds_something() {
        return Err(format!(
            "{} holds files but no pult install: nothing was installed; use an empty folder (--install-dir) or none",
            dir.display()
        ));
    }
    Ok(())
}

/// The programs in `dir`, with `suffix` after their names, that Windows holds open: a program that
/// runs cannot be opened for writing (a sharing violation). Nothing is written.
fn in_use(dir: &Path, suffix: &str) -> Vec<&'static str> {
    /// `ERROR_SHARING_VIOLATION`.
    const SHARING_VIOLATION: i32 = 32;
    PROGRAMS
        .into_iter()
        .filter(|name| {
            fs::OpenOptions::new()
                .write(true)
                .open(dir.join(format!("{name}{suffix}")))
                .is_err_and(|e| e.raw_os_error() == Some(SHARING_VIOLATION))
        })
        .collect()
}

/// Installs the release in `payload_dir` into `places`, all or nothing. Returns the lines for the
/// person.
fn install_files(
    payload_dir: &Path,
    places: &Places,
    system: &mut dyn System,
) -> Result<Vec<String>, String> {
    if same(payload_dir, &places.install) {
        return Err(format!(
            "this is the pult that is installed in {}: run `pult.exe install` from the unpacked release zip",
            places.install.display()
        ));
    }
    let payload = appkit_install::read_payload(&PRODUCT, payload_dir)?;
    check_target(&places.install)?;
    // The new files take the place of the old ones, which are moved to `.old`: one an earlier
    // install left there and that still runs is in the way.
    let held = in_use(&places.install, ".old");
    if !held.is_empty() {
        return Err(format!(
            "pult runs from a program an earlier install left ({}.old): close it and run this again; nothing was changed",
            held.join(".old, ")
        ));
    }
    let running = in_use(&places.install, "");
    let mut lines = appkit_install::install(&PRODUCT, &payload, places, system)?.said;
    lines.push(format!(
        "installed pult {} to {}",
        payload.version,
        places.install.display()
    ));
    lines.push(r"your profiles and %APPDATA%\pult were not touched".to_owned());
    if !running.is_empty() {
        lines.push(format!(
            "still running with the old program until closed: {}",
            running.join(", ")
        ));
    }
    Ok(lines)
}

/// The command that starts `app` as `now` does, when `now` is one pult wrote (the quoted window
/// program, with or without `--tray`).
fn run_command(now: &str, app: &Path) -> Option<String> {
    let (program, tail) = now.strip_prefix('"')?.split_once('"')?;
    let name = Path::new(program).file_name()?;
    let ours = name.eq_ignore_ascii_case(PRODUCT.program) && matches!(tail, "" | " --tray");
    ours.then(|| format!("\"{}\"{tail}", app.display()))
}

/// The start with Windows stays what the user chose, in the tray or with the window open. When it is
/// on, it starts this install from now on (it may name a folder that moved, or a build in a
/// checkout). It is never turned on here, and a value in any other form is not ours.
fn follow_with_the_start(places: &Places) -> Option<String> {
    let key = format!(
        r"HKCU\{}\Microsoft\Windows\CurrentVersion\Run",
        places.software
    );
    let now = winreg::get(&key, RUN_VALUE).ok().flatten()?;
    let app = places.program(&PRODUCT);
    Some(match run_command(&now, &app) {
        None => {
            format!("left the Run value '{RUN_VALUE}' alone, it is not one pult wrote: {now}")
        }
        Some(wanted) if wanted == now => "pult starts with Windows: unchanged".to_owned(),
        Some(wanted) => match winreg::set(&key, RUN_VALUE, &wanted) {
            Ok(()) => format!(
                "pult starts with Windows: now from {} (it was {now})",
                app.display()
            ),
            Err(why) => format!("the start with Windows still names {now}: {why}"),
        },
    })
}

/// `pult install`. The payload is the unpacked release this program lies in.
pub fn run(spec: &InstallSpec) -> Result<(), String> {
    if let Some(why) = appkit_install::session_problem() {
        return Err(why);
    }
    if !spec.allow_elevated && pult_engine::elevated() {
        return Err(
            "do not run this elevated: it installs for one user (--allow-elevated for a build machine)"
                .to_owned(),
        );
    }
    let payload = match &spec.payload {
        Some(dir) => PathBuf::from(dir),
        None => std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .ok_or("where is this program? name the unpacked release with --payload")?,
    };
    let places = places(spec, &|name| std::env::var_os(name), &system_defaults())?;
    let lines = install_files(&payload, &places, &mut Native)?;
    for line in lines {
        println!("{line}");
    }
    if let Some(line) = follow_with_the_start(&places) {
        println!("{line}");
    }
    // pult works with its whole path without the command: a failure is said, the install stands.
    match command_entry::install(
        &places.install.join("pult.exe"),
        &Env::from_process(),
        &SystemPath,
        spec.no_path,
    ) {
        Ok(lines) => print!("{lines}"),
        Err(why) => eprintln!(
            "note: no command `pult` in the terminal (the program works with its whole path): {why}"
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use appkit_install::{Entry, Shortcut};
    use std::collections::HashMap;
    use std::io;

    /// A folder of one test, removed with it.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            // temp-dir-ok: a folder of this test, removed at its end.
            let dir =
                std::env::temp_dir().join(format!("pult-install-{tag}-{}", std::process::id())); // temp-dir-ok
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        /// A release folder with `version`, each program holding `body`.
        fn release(&self, name: &str, version: &str, body: &str) -> PathBuf {
            let dir = self.0.join(name);
            fs::create_dir_all(&dir).unwrap();
            for file in PRODUCT.top_level {
                fs::write(dir.join(file), body).unwrap();
            }
            fs::write(dir.join("VERSION"), format!("{version}\n")).unwrap();
            dir
        }

        fn places(&self) -> Places {
            Places {
                install: self.0.join("install"),
                start_menu: self.0.join("start"),
                desktop: None,
                software: "Software".to_owned(),
                own_start_menu: true,
                own_desktop: true,
            }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The files are real, the shell and the registry are not.
    #[derive(Default)]
    struct Fake {
        entries: HashMap<String, Entry>,
        entry_fails: bool,
    }

    impl System for Fake {
        fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
            fs::rename(from, to)
        }
        fn write_shortcut(&mut self, link: &Path, shortcut: &Shortcut) -> Result<(), String> {
            fs::write(link, shortcut.target.display().to_string()).map_err(|e| e.to_string())
        }
        fn read_entry(&mut self, key: &str) -> Option<Entry> {
            self.entries.get(key).cloned()
        }
        fn write_entry(&mut self, key: &str, entry: &Entry) -> Result<(), String> {
            if self.entry_fails {
                return Err("no right".to_owned());
            }
            self.entries.insert(key.to_owned(), entry.clone());
            Ok(())
        }
        fn remove_entry(&mut self, key: &str) -> Result<(), String> {
            self.entries.remove(key);
            Ok(())
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_product_fits_together() {
        assert_eq!(PRODUCT.check(), Ok(()));
    }

    #[test]
    fn a_release_is_installed_and_the_script_of_an_earlier_one_goes() {
        let scratch = Scratch::new("whole");
        let release = scratch.release("zip", "1.2.3+abcdef0", "new");
        let places = scratch.places();
        fs::create_dir_all(&places.install).unwrap();
        fs::write(places.install.join("pult.exe"), "old").unwrap();
        fs::write(places.install.join("uninstall.ps1"), "old").unwrap();
        let mut system = Fake::default();

        let lines = install_files(&release, &places, &mut system).unwrap();

        let said = lines.join("\n");
        assert!(said.contains("installed pult 1.2.3+abcdef0 to"), "{said}");
        assert_eq!(names(&places.install), names(&release), "{said}");
        let program = fs::read_to_string(places.install.join("pult.exe")).unwrap();
        assert_eq!(program, "new");
        let entry = &system.entries[&places.entry_key(&PRODUCT)];
        let command = format!(
            "\"{}\" --uninstall",
            places.install.join("pult-app.exe").display()
        );
        assert!(
            entry
                .texts
                .contains(&("UninstallString".to_owned(), command))
        );
        let link = fs::read_to_string(places.start_menu.join("pult.lnk")).unwrap();
        assert_eq!(Path::new(&link), places.install.join("pult-app.exe"));
    }

    #[test]
    fn a_step_that_fails_leaves_the_old_install() {
        let scratch = Scratch::new("back");
        let release = scratch.release("zip", "1.2.3", "new");
        let places = scratch.places();
        fs::create_dir_all(&places.install).unwrap();
        fs::write(places.install.join("pult.exe"), "old").unwrap();
        fs::write(places.install.join("uninstall.ps1"), "old").unwrap();
        let mut system = Fake {
            entry_fails: true,
            ..Fake::default()
        };
        assert!(install_files(&release, &places, &mut system).is_err());
        assert_eq!(names(&places.install), ["pult.exe", "uninstall.ps1"]);
        let program = fs::read_to_string(places.install.join("pult.exe")).unwrap();
        assert_eq!(program, "old");
    }

    #[test]
    fn a_folder_of_somebody_else_and_the_install_itself_are_refused() {
        let scratch = Scratch::new("refused");
        let release = scratch.release("zip", "1.2.3", "new");
        let mut places = scratch.places();
        fs::create_dir_all(&places.install).unwrap();
        // `VERSION` alone does not make it ours.
        for name in ["README.md", "VERSION"] {
            fs::write(places.install.join(name), "mine").unwrap();
        }
        let why = install_files(&release, &places, &mut Fake::default()).unwrap_err();
        assert!(why.contains("no pult install"), "{why}");
        let readme = fs::read_to_string(places.install.join("README.md")).unwrap();
        assert_eq!(readme, "mine");

        places.install = PathBuf::from(release.display().to_string().to_uppercase());
        let why = install_files(&release, &places, &mut Fake::default()).unwrap_err();
        assert!(why.contains("from the unpacked release zip"), "{why}");
    }

    #[test]
    fn a_program_an_earlier_install_left_running_is_in_the_way_before_anything_is_written() {
        use std::os::windows::fs::OpenOptionsExt;
        let scratch = Scratch::new("held");
        let release = scratch.release("zip", "1.2.3", "new");
        let places = scratch.places();
        fs::create_dir_all(&places.install).unwrap();
        fs::write(places.install.join("pult.exe"), "old").unwrap();
        let left = places.install.join("pult.exe.old");
        fs::write(&left, "older").unwrap();
        // Shared for reading only, as Windows holds a program that runs.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&left)
            .unwrap();
        let why = install_files(&release, &places, &mut Fake::default()).unwrap_err();
        assert!(why.contains("close it and run this again"), "{why}");
        assert_eq!(names(&places.install), ["pult.exe", "pult.exe.old"]);
        drop(held);
        install_files(&release, &places, &mut Fake::default()).unwrap();
        assert_eq!(names(&places.install), names(&release));
    }

    #[test]
    fn the_places_come_from_the_option_then_the_variable_then_the_user() {
        let defaults = Defaults {
            local_app_data: Some(PathBuf::from(r"C:\u\Local")),
            start_menu: Some(PathBuf::from(r"C:\u\Start")),
            desktop: Some(PathBuf::from(r"C:\u\Desk")),
        };
        let none = |_: &str| None;
        let own = places(&InstallSpec::default(), &none, &defaults).unwrap();
        assert_eq!(own.install, Path::new(r"C:\u\Local\pult\bin"));
        assert!(own.own_start_menu && own.desktop.is_none());
        assert_eq!(own.software, "Software");

        let env = |name: &str| {
            Some(OsString::from(match name {
                "PULT_REGISTRY_ROOT" => r"HKCU:\Software\x",
                "PULT_INSTALL_DIR" => r"D:\env\install\",
                _ => r"D:\env",
            }))
        };
        let spec = InstallSpec {
            start_menu_dir: Some(r"D:\given".to_owned()),
            desktop_shortcut: true,
            ..InstallSpec::default()
        };
        let set = places(&spec, &env, &defaults).unwrap();
        assert_eq!(set.install, Path::new(r"D:\env\install"));
        assert_eq!(set.start_menu, Path::new(r"D:\given"));
        assert_eq!(set.desktop.as_deref(), Some(Path::new(r"D:\env")));
        assert_eq!(set.software, r"Software\x");
        assert!(!set.own_start_menu && !set.own_desktop);
    }

    #[test]
    fn a_place_is_an_absolute_folder_and_a_registry_root_a_key_of_the_user() {
        for bad in ["", r"a\b", r"C:\", "C:\\a\"b"] {
            assert!(place(bad).is_err(), "{bad}");
        }
        for bad in ["HKCU:", r"HKCU:\", r"HKLM:\Software\x", r"C:\x"] {
            assert!(registry_root(bad).is_err(), "{bad}");
        }
        assert_eq!(
            registry_root(r"Registry::HKEY_CURRENT_USER\Software\x\").as_deref(),
            Ok(r"Software\x")
        );
    }

    #[test]
    fn the_start_with_windows_follows_only_when_pult_wrote_it() {
        let app = Path::new(r"C:\new\pult-app.exe");
        for (now, wanted) in [
            (
                r#""C:\old\pult-app.exe" --tray"#,
                Some(r#""C:\new\pult-app.exe" --tray"#),
            ),
            (r#""C:\old\pult-app.exe""#, Some(r#""C:\new\pult-app.exe""#)),
            (r#""C:\old\pult-app.exe" --other"#, None),
            (r#""C:\old\other.exe""#, None),
            (r"C:\old\pult-app.exe", None),
            ("cmd /c something-of-yours", None),
        ] {
            assert_eq!(run_command(now, app).as_deref(), wanted, "{now}");
        }
    }

    #[test]
    fn the_run_value_is_changed_but_never_made() {
        let scratch = Scratch::new("run");
        let software = format!(r"Software\pult-install-test-{}", std::process::id());
        let places = Places {
            software: software.clone(),
            ..scratch.places()
        };
        let key = format!(r"HKCU\{software}\Microsoft\Windows\CurrentVersion\Run");
        let made_none =
            follow_with_the_start(&places).is_none() && winreg::get(&key, RUN_VALUE) == Ok(None);
        winreg::set(&key, RUN_VALUE, r#""C:\old\pult-app.exe" --tray"#).unwrap();
        let said = follow_with_the_start(&places);
        let now = winreg::get(&key, RUN_VALUE);
        // Before the checks: a failed one must not leave the key.
        winreg::delete_key(&format!(r"HKCU\{software}")).unwrap();
        assert!(made_none);
        assert!(said.is_some_and(|line| line.contains("now from")));
        let wanted = format!(
            "\"{}\" --tray",
            places.install.join("pult-app.exe").display()
        );
        assert_eq!(now, Ok(Some(wanted)));
    }
}
