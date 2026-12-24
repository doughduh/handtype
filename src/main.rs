mod kbd;

use std::{collections::BTreeSet, error::Error, fs, io::Read, path::Path, process::Command, thread, time::Duration};

const USAGE: &str = "usage: handtype <file> [--wpm N] [--typos PERCENT] [--replace] [--window TITLE] < content\n       handtype --list";

fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn neighbor(c: char) -> Option<char> {
    for row in ["qwertyuiop", "asdfghjkl", "zxcvbnm"] {
        if let Some(i) = row.find(c.to_ascii_lowercase()) {
            let j = if i == 0 || (i + 1 < row.len() && fastrand::bool()) { i + 1 } else { i - 1 };
            let n = row.as_bytes()[j] as char;
            return Some(if c.is_ascii_uppercase() { n.to_ascii_uppercase() } else { n });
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

fn type_text(kb: &mut kbd::Keyboard, text: &str, wpm: f64, typos: f64) -> Result<(), Box<dyn Error>> {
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
                println!("{USAGE}");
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
    if text.is_empty() || wpm <= 0.0 {
        return Err(USAGE.into());
    }

    let path = Path::new(&file);
    if fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false) {
        if !replace {
            return Err("file is not empty (pass --replace to retype it)".into());
        }
    } else {
        fs::write(path, "")?;
    }

    let mut chars: BTreeSet<char> = text.chars().collect();
    chars.extend('a'..='z');
    chars.extend('A'..='Z');
    let mut kb = kbd::Keyboard::new(chars, window)?;

    let zed = std::env::var("HANDTYPE_ZED").unwrap_or_else(|_| "zed".into());
    Command::new(zed).arg(path).status()?;
    sleep(1200);
    kb.file = path.file_name().ok_or(USAGE)?.to_string_lossy().into_owned();
    kb.focus()?;

    type_text(&mut kb, &text, wpm, typos)
        .map_err(|e| format!("{e}\nthe tab may hold half-typed, unsaved text: undo or close it without saving"))?;

    let saved = fs::read_to_string(path)?;
    if saved.trim_end() != text.trim_end() {
        return Err("saved file differs from input: check Zed auto-indent/autoclose/completion settings".into());
    }
    println!("typed and verified {file}");
    Ok(())
}
