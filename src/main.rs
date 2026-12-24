mod kbd;

use std::{
    collections::BTreeSet, error::Error, fs, io::Read, path::Path, process::Command, thread,
    time::Duration,
};

const USAGE: &str = "usage: handtype <file> [options] < content (see handtype --help)";

const HELP: &str = r#"handtype: type a file into Zed with real key presses

USAGE
  handtype <file> [options] <<'END'
  ...full file content...
  END
  handtype --list

OPTIONS
  --replace       retype a file that already has content
  --window TEXT   use the Zed window with TEXT in its title
  --wpm N         typing speed (default 70)
  --typos N       percent chance of a corrected typo (default 2, 0 disables)
  --list          print the open Zed window titles
  -h, --help      show this help

RULES FOR AGENTS
  Send the whole file, not a diff or a part of it.
  Quote the marker ('END') so the shell leaves the code unchanged.
  Pick a marker that is not a line in the content.
  Run one at a time, with a timeout longer than the typing time
  (at 70 wpm, about 6 characters per second, plus pauses).
  If it fails, report the error and stop.

ZED SETTINGS
  Turn off Vim mode, auto-indent, autoclose, completions, edit
  predictions and format on save. The README has the exact keys.

ENVIRONMENT
  HANDTYPE_ZED    Zed launcher (default zed, e.g. zeditor on Arch)"#;

fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn neighbor(c: char) -> Option<char> {
    for row in ["qwertyuiop", "asdfghjkl", "zxcvbnm"] {
        if let Some(i) = row.find(c.to_ascii_lowercase()) {
            let j = if i == 0 || (i + 1 < row.len() && fastrand::bool()) {
                i + 1
            } else {
                i - 1
            };
            let n = row.as_bytes()[j] as char;
            return Some(if c.is_ascii_uppercase() {
                n.to_ascii_uppercase()
            } else {
                n
            });
        }
    }
    None
}

/// Delay after typing `c`: jittered base speed plus pauses where people think.
fn pause(c: char, base: f64) -> u64 {
    let mut ms = base * (0.45 + fastrand::f64() + fastrand::f64().powi(4) * 1.5);
    if c == '\n' {
        ms += 150.0 + fastrand::f64() * 600.0;
        if fastrand::u8(..100) < 6 {
            ms += 1500.0 + fastrand::f64() * 3000.0;
        }
    } else if " .,;:({".contains(c) {
        ms *= 1.4;
    }
    ms as u64
}

fn validate_settings(wpm: f64, typos: f64) -> Result<(), &'static str> {
    if !wpm.is_finite() || wpm <= 0.0 || !(12000.0 / wpm).is_finite() {
        return Err("WPM must be a finite, usable number greater than zero");
    }
    if !typos.is_finite() || !(0.0..=100.0).contains(&typos) {
        return Err("typos must be a finite percentage between 0 and 100");
    }
    Ok(())
}

fn type_text(
    kb: &mut kbd::Keyboard,
    text: &str,
    wpm: f64,
    typos: f64,
) -> Result<(), Box<dyn Error>> {
    kb.ctrl('a')?;
    kb.tap('\u{8}')?;

    let base = 12000.0 / wpm; // ms per char at 5 chars per word
    for c in text.chars() {
        if fastrand::f64() * 100.0 < typos {
            if let Some(n) = neighbor(c) {
                kb.tap(n)?;
                sleep(pause(n, base) + 180);
                kb.tap('\u{8}')?;
                sleep(pause(' ', base));
            }
        }
        kb.tap(c)?;
        sleep(pause(c, base));
    }
    sleep(300);
    kb.ctrl('s')?;
    sleep(700);
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let (mut file, mut wpm, mut typos, mut replace) = (None, 70.0_f64, 2.0_f64, false);
    let mut window = String::new();
    let mut list = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--wpm" => wpm = args.next().ok_or(USAGE)?.parse()?,
            "--typos" => typos = args.next().ok_or(USAGE)?.parse()?,
            "--replace" => replace = true,
            "--window" => window = args.next().ok_or(USAGE)?,
            "--list" => list = true,
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            _ if a.starts_with('-') => return Err(format!("unknown option {a}\n{USAGE}").into()),
            _ if file.is_some() => return Err(format!("unexpected argument {a}\n{USAGE}").into()),
            _ => file = Some(a),
        }
    }
    if list {
        for title in kbd::Keyboard::new(BTreeSet::new(), window)?.windows() {
            println!("{title}");
        }
        return Ok(());
    }
    let file = file.ok_or(USAGE)?;
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    let text = text.replace("\r\n", "\n");
    if text.is_empty() {
        return Err(USAGE.into());
    }
    validate_settings(wpm, typos)?;

    let path = Path::new(&file);
    let create_file = match fs::metadata(path) {
        Ok(metadata) if !metadata.is_file() => {
            return Err("target is not a regular file".into());
        }
        Ok(metadata) if metadata.len() > 0 && !replace => {
            return Err("file is not empty (pass --replace to retype it)".into());
        }
        Ok(_) => false,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => return Err(error.into()),
    };

    let mut chars: BTreeSet<char> = text.chars().collect();
    chars.extend('a'..='z');
    chars.extend('A'..='Z');
    let mut kb = kbd::Keyboard::new(chars, window)?;
    if create_file {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
    }

    let zed = std::env::var("HANDTYPE_ZED").unwrap_or_else(|_| "zed".into());
    Command::new(zed).arg(path).status()?;
    sleep(1200);
    kb.file = path
        .file_name()
        .ok_or(USAGE)?
        .to_string_lossy()
        .into_owned();
    kb.focus()?;

    type_text(&mut kb, &text, wpm, typos).map_err(|e| {
        format!("{e}\nthe tab may hold half-typed, unsaved text: undo or close it without saving")
    })?;

    let saved = fs::read_to_string(path)?;
    if saved.trim_end() != text.trim_end() {
        return Err(
            "saved file differs from input: check Zed auto-indent/autoclose/completion settings"
                .into(),
        );
    }
    println!("typed and verified {file}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_settings;

    #[test]
    fn accepts_valid_settings() {
        assert!(validate_settings(70.0, 2.0).is_ok());
        assert!(validate_settings(1.0, 0.0).is_ok());
        assert!(validate_settings(300.0, 100.0).is_ok());
    }

    #[test]
    fn rejects_invalid_wpm() {
        for wpm in [
            0.0,
            -1.0,
            f64::MIN_POSITIVE,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert!(validate_settings(wpm, 2.0).is_err(), "accepted WPM {wpm}");
        }
    }

    #[test]
    fn rejects_invalid_typo_percentages() {
        for typos in [-0.1, 100.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(
                validate_settings(70.0, typos).is_err(),
                "accepted typos {typos}"
            );
        }
    }
}
