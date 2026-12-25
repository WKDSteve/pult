//! The calls into the C library behind the recorder on Linux and macOS: the free space of a disk
//! and the local time. Beside `ffi` (Windows) the only module of pult-engine with `unsafe` code;
//! every block names the condition it relies on.

use std::ffi::CString;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::recorder::LocalTime;

/// The space free for the user on the disk of `dir`, in bytes.
pub(crate) fn free_space(dir: &Path) -> Result<u64, String> {
    let path = CString::new(dir.as_os_str().as_bytes()).map_err(|err| err.to_string())?;
    let mut stat = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` ends in a NUL and lives across the call; `stat` has room for one statvfs.
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    // SAFETY: statvfs returned 0, so it filled the whole of `stat`.
    let stat = unsafe { stat.assume_init() };
    // What a plain user may still use, not what root may. The fields are 32 bits wide on macOS.
    #[allow(clippy::useless_conversion, clippy::unnecessary_cast)]
    let (blocks, size) = (stat.f_bavail as u64, stat.f_frsize as u64);
    Ok(blocks.saturating_mul(size))
}

/// Date and time where the user is.
pub(crate) fn local_time() -> LocalTime {
    let mut now = MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: `time` takes a null pointer; `localtime_r` reads the time given and writes one tm
    // into `now`. All zeroes is a valid tm, so what is read is initialised even if it fails.
    let now = unsafe {
        let seconds = libc::time(std::ptr::null_mut());
        libc::localtime_r(&raw const seconds, now.as_mut_ptr());
        now.assume_init()
    };
    let part = |value: libc::c_int| u32::try_from(value).unwrap_or(0);
    LocalTime {
        year: now.tm_year + 1900,
        month: part(now.tm_mon + 1),
        day: part(now.tm_mday),
        hour: part(now.tm_hour),
        minute: part(now.tm_min),
        second: part(now.tm_sec),
    }
}

/// The user's folder for music: what the desktop says (`XDG_MUSIC_DIR` in `user-dirs.dirs`), else
/// `Music` in the home folder. It has to be there.
pub(crate) fn music_folder() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .ok_or("there is no HOME")?;
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|config| config.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let named = std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|dirs| music_in(&dirs, &home));
    let music = named.unwrap_or_else(|| home.join("Music"));
    if music.is_dir() {
        Ok(music)
    } else {
        Err(format!("{} is not there", music.display()))
    }
}

/// `XDG_MUSIC_DIR` of a `user-dirs.dirs`: a full path or one that starts with `$HOME/`.
fn music_in(dirs: &str, home: &Path) -> Option<PathBuf> {
    let value = dirs
        .lines()
        .find_map(|line| line.trim().strip_prefix("XDG_MUSIC_DIR="))?
        .trim_matches('"');
    let path = match value.strip_prefix("$HOME/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(value),
    };
    path.is_absolute().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_music_folder_is_read_from_the_desktop_settings() {
        let home = Path::new("/home/me");
        let music = |dirs: &str| music_in(dirs, home);
        assert_eq!(
            music("# comment\nXDG_MUSIC_DIR=\"$HOME/Musik\"\n"),
            Some("/home/me/Musik".into())
        );
        assert_eq!(music("XDG_MUSIC_DIR=\"/data/m\""), Some("/data/m".into()));
        assert_eq!(music("XDG_MUSIC_DIR=\"relative\""), None);
        assert_eq!(music("XDG_VIDEOS_DIR=\"$HOME/Videos\""), None);
    }
}
