//! `pult-app --uninstall`: the program removes the install it is part of, in its own process.
//!
//! This is what the entry in Settings > Apps runs. The work is `appkit-uninstall`'s (the kit's
//! crate that pult, streamtap and the other apps share): it takes away what `pult install`
//! made (`scripts/uninstall.ps1` does the same from a checkout): the start
//! with Windows, the Start menu entry and the desktop shortcut when they lead into this install,
//! the files of a release, and last the entry in Settings > Apps. It asks first, in a window; no
//! shell and no other process is started. The program cannot delete its own file and moves it to
//! the folder for temporary files instead.
//!
//! Here is only what is pult's own: [`PRODUCT`].

use std::process::ExitCode;

pub use appkit_uninstall::Product;
use pult_hub::Env;
use pult_hub::command_entry::{SystemPath, remove_after_uninstall};

/// `--uninstall` for `product`: the kit's removal, then the command `pult` of the terminal (its starter, and with the
/// last starter of the family the folder and its `PATH` entry) when the install is gone (APP-13). A removal the person
/// declined or that was refused leaves `pult.exe` where it is, and then the starter stays too.
pub fn run<I: IntoIterator<Item = String>>(product: &Product, args: I) -> ExitCode {
    let program = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("pult.exe")));
    let was_there = program.as_ref().is_some_and(|p| p.exists());
    let code = appkit_uninstall::run(product, args);
    if let Some(program) = program {
        match remove_after_uninstall(&program, was_there, &Env::from_process(), &SystemPath) {
            Ok(lines) => print!("{lines}"),
            Err(why) => eprintln!("the command `pult` was not removed: {why}"),
        }
    }
    code
}

/// pult: the window, the command line, and the start with Windows.
pub const PRODUCT: Product = Product {
    name: "pult",
    program: "pult-app.exe",
    program_dir: "",
    link: "pult.lnk",
    programs: &["pult.exe", "pult-app.exe"],
    files: &[
        "pult.exe",
        "pult-app.exe",
        // Of a release before `pult install`.
        "uninstall.ps1",
        "example-profile.toml",
        "LICENSE",
        "README.md",
        "VERSION",
    ],
    folders: &[],
    run_value: Some("pult"),
    env: "PULT",
    close: "Quit in the tray menu",
    kept: r"your profiles and %APPDATA%\pult (settings, logs)",
    first: None,
};

#[cfg(test)]
mod tests {
    use super::PRODUCT;

    #[test]
    fn the_product_fits_together() {
        assert_eq!(PRODUCT.check(), Ok(()));
    }
}
