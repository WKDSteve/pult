//! `pult-app --check-start` answers in one line `appkit-check-start/1` and ends: no window, no
//! device, no claim of the one instance (a pult running on this desktop does not change the
//! answer). Settings that do not read are a red check and exit 1; wrong usage is exit 2.

use std::path::PathBuf;
use std::process::Command;

/// A folder of this test only, standing in for `%APPDATA%`, removed again at the end.
struct AppData(PathBuf);

impl AppData {
    fn new(what: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "pult-app-cli-check-start-{what}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pult")).unwrap();
        Self(dir)
    }
}

impl Drop for AppData {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(appdata: &AppData, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_pult-app"))
        .args(args)
        .env("APPDATA", &appdata.0)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn check_start_answers_in_one_line_without_a_window() {
    let appdata = AppData::new("green");
    let (code, stdout, stderr) = run(&appdata, &["--check-start"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 1, "one line: {stdout}");
    let line = lines[0];
    assert!(
        line.contains(r#""schema":"appkit-check-start/1""#),
        "{line}"
    );
    assert!(line.contains(r#""proves":"no window""#), "{line}");
    assert!(line.contains(r#""name":"settings""#), "{line}");
    assert!(line.contains(r#""name":"profile""#), "{line}");
    assert!(line.contains(r#""ok":true"#), "{line}");

    std::fs::write(appdata.0.join("pult").join("settings.toml"), "= = no toml").unwrap();
    let (code, stdout, _) = run(&appdata, &["--check-start"]);
    assert_eq!(code, 1, "settings that do not read: {stdout}");
    assert!(stdout.contains(r#""ok":false"#), "{stdout}");

    let (code, _, stderr) = run(&appdata, &["--check-start", "--demo"]);
    assert_eq!(
        code, 2,
        "the check with something else is wrong usage: {stderr}"
    );
}
