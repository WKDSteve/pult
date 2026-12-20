//! `pult command install|remove`: the command `pult` in any new terminal (APP-13); the work is
//! `pult_hub::command_entry`'s.

use pult_hub::Env;
use pult_hub::command_entry::{self, SystemPath};

use crate::args::Entry;

/// `pult command ...` on this machine: the process environment and the real `PATH` of the user.
pub fn run_system(entry: &Entry) -> Result<(), String> {
    let env = Env::from_process();
    let out = match entry {
        Entry::Install { no_path } => {
            let program =
                std::env::current_exe().map_err(|e| format!("where is this program? {e}"))?;
            command_entry::install(&program, &env, &SystemPath, *no_path)?
        }
        Entry::Remove => command_entry::remove(&env, &SystemPath)?,
    };
    print!("{out}");
    Ok(())
}
