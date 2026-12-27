mod bar;
mod kbd;

use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const USAGE: &str = "usage: handtype <file> [options] < content (see handtype --help)";

const HELP: &str = r#"handtype: type a file into Zed with real key presses

USAGE
  handtype <file> [options] <<'END'
  ...full file content...
  END
  handtype --list

OPTIONS
  N is a number or a range like 40-60. One number still varies wpm and breaks.
  --replace       retype a file that already has content
  --edit          stdin is old text, a line with =====, new text; types only what changed
  --window TEXT   use the Zed window with TEXT in its title
  --wpm N         typing speed, changes every line and word (default 35-55)
  --typos N       percent chance of a corrected typo (default 1-3, 0 disables)
  --think N       percent chance of a long pause after a line (default 4-8)
  --save-every S  save the file about every S seconds, between lines (default 0, off)
  --break-every S rest about every S seconds, between lines (default 0, off)
  --break-for S   rest length in seconds, about (default 10-30)
  --browse URL    open URL and switch to the browser each rest (needs --break-every)
  --pee E[:L]     pee rest every E minutes for L minutes (L default 2-5)
  --eat E[:L]     meal rest, same form (L default 20-40)
  --off E[:L]     long time away, same form (L default 45-90)
  --thread ID     ask and message this T3 Code thread mid-run, and on done or error;
                  switches to the browser when done
  --chatty        with --thread, also message on start, rest and return, waiting for the reply
  --stream        ask the thread for the next lines when typed text runs out (needs --thread)
  --trust         press Return once on Zed's trust dialog if the file is not showing
  --try CMD       now and then save and run CMD in Zed's terminal mid-file; it may fail,
                  and it runs half-written code, so keep CMD harmless
  --try-every S   about every S seconds, between lines (default 60-180)
  --check CMD     run CMD after typing, a failure stops --run and --commit
  --run CMD       after typing, type CMD into Zed's terminal
  --commit MSG    after typing, commit only that file with MSG
  --estimate      print the rough typing time and exit
  --list          print the open Zed window titles
  -h, --help      show this help

RULES FOR AGENTS
  Send the whole file for a new file, or --stream to write it chunk by chunk.
  Quote the marker ('END') so the shell leaves the code unchanged.
  Pick a marker that is not a line in the content.
  Run one at a time, with a timeout longer than the typing time
  (--estimate prints it, with the same options and content).
  Switching away pauses typing until the file is focused again. Keep the screen unlocked.
  Rest timers start over on every run.
  If it fails, report the error and stop; fix a failed --check with --edit.

T3 CODE
  Start in the background with your own thread id (t3 thread list),
  then end your turn:
    setsid -f handtype <file> --thread ID <<'END'
  With --thread, handtype waits for the thread's reply to its questions:
  numbers for line speed and rest length, raw next lines for --stream,
  and a short reaction to chatty messages.
  Each message starts a turn: answer as asked, in your own way.
  Start the next file only after "done".

ZED SETTINGS
  Turn off Vim mode, auto-indent, autoclose, completions, edit
  predictions and format on save.

ENVIRONMENT
  HANDTYPE_ZED    Zed launcher (default zed, e.g. zeditor on Arch)
  HANDTYPE_BROWSER  browser for --browse (default xdg-open)
  HANDTYPE_T3       T3 Code CLI for --thread (default t3)"#;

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
fn pause(c: char, base: f64, think: f64) -> u64 {
    let mut ms = base * (0.45 + fastrand::f64() + fastrand::f64().powi(4) * 1.5);
    if c == '\n' {
        ms += 150.0 + fastrand::f64() * 600.0;
        if fastrand::f64() * 100.0 < think {
            ms += 1500.0 + fastrand::f64() * 3000.0;
        }
    } else if " .,;:({".contains(c) {
        ms *= 1.4;
    }
    ms as u64
}

type Range = (f64, f64);

fn pick((lo, hi): Range) -> f64 {
    lo + fastrand::f64() * (hi - lo)
}

fn mid((lo, hi): Range) -> f64 {
    (lo + hi) / 2.0
}

/// "A-B" as is, "N" widened by `spread` of itself on both sides.
fn range(s: &str, spread: f64) -> Result<Range, std::num::ParseFloatError> {
    match s.split_once('-') {
        Some((lo, hi)) if !lo.is_empty() && !lo.ends_with('e') => Ok((lo.parse()?, hi.parse()?)),
        _ => {
            let n: f64 = s.parse()?;
            Ok((n * (1.0 - spread), n * (1.0 + spread)))
        }
    }
}

/// Mean typing time in seconds, typos left out.
fn estimate(text: &str, o: &Opts) -> f64 {
    let chars = text.chars().count() as f64;
    let lines = text.matches('\n').count() as f64;
    let typing = (chars * (12000.0 / mid(o.wpm) * 1.3 + 30.0)
        + lines * (450.0 + mid(o.think) / 100.0 * 3000.0))
        / 1000.0;
    let rests: f64 = [(o.break_every, o.break_for)]
        .iter()
        .chain(&o.away)
        .filter(|&&(e, _)| mid(e) > 0.0)
        .map(|&(e, l)| typing / mid(e) * mid(l))
        .sum();
    typing + rests
}

struct Opts {
    wpm: Range,
    typos: Range,
    think: Range,
    break_every: Range,
    break_for: Range,
    save_every: Range,
    browse: Option<String>,
    thread: Option<String>,
    chatty: bool,
    commit: Option<String>,
    trust: bool,
    run: Option<String>,
    check: Option<String>,
    try_cmd: Option<String>,
    try_every: Range,
    stream: bool,
    /// pee, eat, off: (every, length) in seconds
    away: [(Range, Range); 3],
}

/// "E" or "E:L" in minutes to seconds.
fn away(s: &str, length: Range) -> Result<(Range, Range), std::num::ParseFloatError> {
    let (every, length) = match s.split_once(':') {
        Some((e, l)) => (e, range(l, 0.5)?),
        None => (s, length),
    };
    let secs = |(lo, hi): Range| (lo * 60.0, hi * 60.0);
    Ok((secs(range(every, 0.5)?), secs(length)))
}

/// Swaps the one match of the text above `=====` for the text below it.
fn apply(file: &str, edit: &str) -> Result<String, Box<dyn Error>> {
    let (old, new) = edit
        .split_once("\n=====\n")
        .ok_or("--edit needs old text, a ===== line, new text")?;
    let found = file.matches(old).count();
    if old.is_empty() || found != 1 {
        return Err(format!("old text must match once, matched {found} times").into());
    }
    Ok(file.replacen(old, new.strip_suffix('\n').unwrap_or(new), 1))
}

/// First changed line (1-based), how many old lines go, and the text to type there
fn changed(old: &str, new: &str) -> (usize, usize, String) {
    let old: Vec<_> = old.split_inclusive('\n').collect();
    let new: Vec<_> = new.split_inclusive('\n').collect();
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let text = new[head..new.len() - tail].concat();
    (head + 1, old.len() - head - tail, text)
}

fn validate_settings(o: &Opts) -> Result<(), &'static str> {
    let within = |(lo, hi): Range, max: f64| 0.0 <= lo && lo <= hi && hi <= max;
    let (slow, fast) = o.wpm;
    if !(slow > 0.0 && slow <= fast && fast.is_finite() && (12000.0 / slow).is_finite()) {
        return Err("WPM must be greater than zero, low to high");
    }
    if !within(o.typos, 100.0) || !within(o.think, 100.0) {
        return Err("typos and think must be percentages between 0 and 100, low to high");
    }
    if o.browse.is_some() && o.break_every.1 == 0.0 {
        return Err("--browse needs --break-every");
    }
    if !within(o.break_every, 86400.0) || !within(o.break_for, 86400.0) {
        return Err("break times must be between 0 and 86400 seconds, low to high");
    }
    if !within(o.save_every, 86400.0) {
        return Err("save times must be between 0 and 86400 seconds, low to high");
    }
    if !o
        .away
        .iter()
        .all(|&(e, l)| within(e, 86400.0) && within(l, 86400.0))
    {
        return Err("pee, eat and off times must be between 0 and 1440 minutes, low to high");
    }
    if !within(o.try_every, 86400.0) {
        return Err("try times must be between 0 and 86400 seconds, low to high");
    }
    if o.stream && o.thread.is_none() {
        return Err("--stream needs --thread");
    }
    Ok(())
}

/// A failed message is only a warning, typing goes on.
/// stages only this file, skips when nothing changed
fn commit(path: &Path, msg: &str) -> Result<(), Box<dyn Error>> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path.file_name().ok_or(USAGE)?;
    let git =
        |args: &[&std::ffi::OsStr]| Command::new("git").arg("-C").arg(dir).args(args).output();
    let os = |s: &'static str| std::ffi::OsStr::new(s);
    if !git(&[os("add"), os("--"), name])?.status.success() {
        return Err("git add failed".into());
    }
    if git(&[os("diff"), os("--cached"), os("--quiet"), os("--"), name])?
        .status
        .success()
    {
        return Ok(());
    }
    let out = git(&[
        os("commit"),
        os("-q"),
        os("-m"),
        msg.as_ref(),
        os("--"),
        name,
    ])?;
    if !out.status.success() {
        return Err(format!(
            "git commit failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(())
}

fn tell(o: &Opts, message: &str) {
    let Some(thread) = &o.thread else { return };
    let t3 = std::env::var("HANDTYPE_T3").unwrap_or_else(|_| "t3".into());
    let sent = Command::new(t3)
        .args(["thread", "send", thread, &format!("handtype: {message}")])
        .stdout(Stdio::null())
        .status();
    if !sent.is_ok_and(|s| s.success()) {
        eprintln!("warning: could not message the T3 thread");
    }
}

/// Ask the thread and wait for its reply; None when there is no thread or it fails.
fn ask(o: &Opts, message: &str) -> Option<String> {
    let thread = o.thread.as_ref()?;
    let t3 = std::env::var("HANDTYPE_T3").unwrap_or_else(|_| "t3".into());
    let out = Command::new(t3)
        .args([
            "thread",
            "send",
            "--wait",
            "--json",
            thread,
            &format!("handtype: {message}"),
        ])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let reply = json.get("reply")?.as_str()?.to_string();
    (!reply.trim().is_empty()).then_some(reply)
}

/// Send a chatty message and wait for the reaction before going on.
fn say(o: &Opts, message: &str) {
    if o.thread.is_none() {
        return;
    }
    if ask(o, message).is_none() {
        eprintln!("warning: could not message the T3 thread");
    }
}

fn number(reply: &str, (lo, hi): Range) -> Option<f64> {
    let n: f64 = reply.split_whitespace().next()?.parse().ok()?;
    n.is_finite().then(|| n.clamp(lo, hi))
}

fn choose(o: &Opts, what: &str, range: Range) -> Option<f64> {
    let (lo, hi) = range;
    let reply = ask(
        o,
        &format!("{what} ({lo:.0}-{hi:.0}): reply with only a number"),
    )?;
    number(&reply, range)
}

fn type_text(kb: &mut kbd::Keyboard, text: &mut String, o: &Opts) -> Result<(), Box<dyn Error>> {
    let file = kb.file.clone();

    // ms per char at 5 chars per word
    let roll = || {
        let wpm = choose(
            o,
            "typing speed in words per minute for the next line",
            o.wpm,
        )
        .unwrap_or_else(|| pick(o.wpm));
        (12000.0 / wpm, pick(o.typos), pick(o.think))
    };
    let (mut base, mut typos, mut think) = roll();
    let [pee, eat, off] = o.away;
    let rests = [(o.break_every, o.break_for), pee, eat, off];
    let mut timers = rests.map(|(every, _)| (Instant::now(), pick(every)));
    let mut save_timer = (Instant::now(), pick(o.save_every));
    let mut try_timer = (Instant::now(), pick(o.try_every));
    let mut typed = 0;
    loop {
        for c in text[typed..].chars() {
            if fastrand::f64() * 100.0 < typos {
                if let Some(n) = neighbor(c) {
                    kb.tap(n)?;
                    sleep(pause(n, base, think) + 180);
                    kb.tap('\u{8}')?;
                    sleep(pause(' ', base, think));
                }
            }
            kb.tap(c)?;
            sleep(pause(c, base, think));
            if c == '\n'
                && o.save_every.1 > 0.0
                && save_timer.0.elapsed().as_secs_f64() >= save_timer.1
            {
                kb.ctrl('s')?;
                sleep(200);
                save_timer = (Instant::now(), pick(o.save_every));
            }
            if let Some(cmd) = &o.try_cmd {
                if c == '\n' && try_timer.0.elapsed().as_secs_f64() >= try_timer.1 {
                    kb.ctrl('s')?;
                    sleep(500);
                    kb.status(&format!("trying: {cmd}"));
                    terminal(kb, cmd)?;
                    sleep(pick((3000.0, 8000.0)) as u64);
                    // stops anything still running before going back to the file
                    kb.ctrl('c')?;
                    sleep(500);
                    toggle_terminal(kb)?;
                    sleep(700);
                    kb.status(&format!("typing {file}"));
                    try_timer = (Instant::now(), pick(o.try_every));
                }
            }
            for (i, (&(every, length), timer)) in rests.iter().zip(&mut timers).enumerate() {
                if c != '\n' || every.1 == 0.0 || timer.0.elapsed().as_secs_f64() < timer.1 {
                    continue;
                }
                // only the plain break browses
                let url = o.browse.as_ref().filter(|_| i == 0);
                if let Some(url) = url {
                    let browser =
                        std::env::var("HANDTYPE_BROWSER").unwrap_or_else(|_| "xdg-open".into());
                    Command::new(browser)
                        .arg(url)
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()?;
                    sleep(1500);
                    kb.browser()?;
                }
                let kind = ["break", "pee", "eat", "off"][i];
                let secs = choose(o, &format!("{kind} rest length in seconds"), length)
                    .unwrap_or_else(|| pick(length));
                if o.chatty {
                    say(o, &format!("{kind} rest, back in about {secs:.0}s"));
                }
                kb.status(&format!("{kind} rest, about {secs:.0}s"));
                kb.idle(secs)?;
                // only take the window back if handtype switched away itself
                if url.is_some() {
                    kb.focus()?;
                }
                kb.status(&format!("typing {file}"));
                if o.chatty {
                    say(o, "back, typing again");
                }
                *timer = (Instant::now(), pick(every));
            }
            if c == ' ' {
                base = (base + 12000.0 / pick(o.wpm)) / 2.0;
            }
            if c == '\n' {
                (base, typos, think) = roll();
            }
            typed += c.len_utf8();
        }
        if !o.stream {
            break;
        }
        let skip = text.chars().count().saturating_sub(600);
        let tail: String = text.chars().skip(skip).collect();
        let prompt = if tail.is_empty() {
            format!("next chunk for {file}: reply with only the next raw lines, with newlines, no code fence, or done if the file is complete")
        } else {
            format!("next chunk for {file} after:\n{tail}\nreply with only the next raw lines, with newlines, no code fence, or done if the file is complete")
        };
        let reply = ask(o, &prompt).ok_or("could not ask the thread for the next chunk")?;
        if reply.trim().eq_ignore_ascii_case("done") {
            break;
        }
        if !text.is_empty() && !text.ends_with('\n') && !reply.starts_with('\n') {
            text.push('\n');
        }
        text.push_str(&reply);
    }
    sleep(300);
    kb.ctrl('s')?;
    sleep(700);
    Ok(())
}

fn toggle_terminal(kb: &mut kbd::Keyboard) -> Result<(), Box<dyn Error>> {
    kb.tap('\u{f704}')?;
    sleep(700);
    for c in "terminal panel: toggle focus\n".chars() {
        kb.tap(c)?;
        sleep(pause(c, 80.0, 0.0));
    }
    Ok(())
}

fn terminal(kb: &mut kbd::Keyboard, cmd: &str) -> Result<(), Box<dyn Error>> {
    // the palette focuses the terminal whether or not it is already open, a toggle key would not
    toggle_terminal(kb)?;
    sleep(3000);
    for c in cmd.chars().chain(['\n']) {
        kb.tap(c)?;
        sleep(pause(c, 200.0, 0.0));
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let (mut file, mut replace, mut dry, mut edit) = (None, false, false, false);
    let mut o = Opts {
        wpm: (35.0, 55.0),
        typos: (1.0, 3.0),
        think: (4.0, 8.0),
        break_every: (0.0, 0.0),
        break_for: (10.0, 30.0),
        save_every: (0.0, 0.0),
        browse: None,
        thread: None,
        chatty: false,
        commit: None,
        trust: false,
        run: None,
        check: None,
        try_cmd: None,
        try_every: (60.0, 180.0),
        stream: false,
        away: [((0.0, 0.0), (0.0, 0.0)); 3],
    };
    let mut window = String::new();
    let mut list = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--wpm" => o.wpm = range(&args.next().ok_or(USAGE)?, 0.2)?,
            "--typos" => o.typos = range(&args.next().ok_or(USAGE)?, 0.0)?,
            "--think" => o.think = range(&args.next().ok_or(USAGE)?, 0.0)?,
            "--break-every" => o.break_every = range(&args.next().ok_or(USAGE)?, 0.5)?,
            "--break-for" => o.break_for = range(&args.next().ok_or(USAGE)?, 0.5)?,
            "--save-every" => o.save_every = range(&args.next().ok_or(USAGE)?, 0.5)?,
            "--browse" => o.browse = Some(args.next().ok_or(USAGE)?),
            "--pee" => o.away[0] = away(&args.next().ok_or(USAGE)?, (2.0, 5.0))?,
            "--eat" => o.away[1] = away(&args.next().ok_or(USAGE)?, (20.0, 40.0))?,
            "--off" => o.away[2] = away(&args.next().ok_or(USAGE)?, (45.0, 90.0))?,
            "--thread" => o.thread = Some(args.next().ok_or(USAGE)?),
            "--estimate" => dry = true,
            "--replace" => replace = true,
            "--edit" => edit = true,
            "--chatty" => o.chatty = true,
            "--trust" => o.trust = true,
            "--try" => o.try_cmd = Some(args.next().ok_or(USAGE)?),
            "--try-every" => o.try_every = range(&args.next().ok_or(USAGE)?, 0.5)?,
            "--check" => o.check = Some(args.next().ok_or(USAGE)?),
            "--run" => o.run = Some(args.next().ok_or(USAGE)?),
            "--commit" => o.commit = Some(args.next().ok_or(USAGE)?),
            "--stream" => o.stream = true,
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
    let mut text = text.replace("\r\n", "\n");
    validate_settings(&o)?;
    if text.is_empty() && !o.stream {
        return Err(USAGE.into());
    }
    let mut before = None;
    if edit {
        if o.stream {
            return Err("--stream cannot be used with --edit".into());
        }
        (before, text) = fs::read_to_string(&file)
            .map_err(Into::into)
            .and_then(|old| {
                let old = old.replace("\r\n", "\n");
                let new = apply(&old, &text)?;
                // without a final newline the whole file is retyped
                Ok::<_, Box<dyn Error>>((Some(old).filter(|o| o.ends_with('\n')), new))
            })
            .inspect_err(|e| tell(&o, &format!("failed on {file}: {e}")))?;
        replace = true;
    }
    if dry {
        let typing = before
            .as_ref()
            .map_or_else(|| text.clone(), |old| changed(old, &text).2);
        println!("about {:.0}s", estimate(&typing, &o));
        return Ok(());
    }

    session(&file, &mut text, before, window, replace, &o)
        .inspect_err(|e| tell(&o, &format!("failed on {file}: {e}")))
}

fn session(
    file: &str,
    text: &mut String,
    before: Option<String>,
    window: String,
    replace: bool,
    o: &Opts,
) -> Result<(), Box<dyn Error>> {
    let path = Path::new(file);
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
    chars.extend('0'..='9');
    chars.insert('\n');
    chars.extend(['\u{1b}', '\u{f704}']);
    if o.stream {
        chars.extend(' '..='~');
        chars.extend(['\n', '\t']);
    }
    if let Some(cmd) = &o.try_cmd {
        chars.extend(cmd.chars().chain("terminal panel: toggle focus\n".chars()));
    }
    if let Some(cmd) = &o.run {
        chars.extend(cmd.chars().chain("terminal panel: toggle focus\n".chars()));
    }
    let mut kb = kbd::Keyboard::new(chars, window)?;
    if create_file {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
    }

    let zed = std::env::var("HANDTYPE_ZED").unwrap_or_else(|_| "zed".into());
    if !Command::new(zed).arg(path).status()?.success() {
        return Err("zed failed to open the file".into());
    }
    sleep(1200);
    kb.file = path
        .file_name()
        .ok_or(USAGE)?
        .to_string_lossy()
        .into_owned();
    kb.focus()?;
    if o.trust && !kb.showing()? {
        kb.dismiss()?;
        sleep(1500);
        kb.focus()?;
    }

    kb.status(&format!("typing {}", kb.file.clone()));

    // closes completions, palette or search left open
    kb.tap('\u{1b}')?;

    if o.chatty {
        say(o, &format!("typing {file}"));
    }
    let typed = match &before {
        Some(old) => {
            let (line, gone, mut new) = changed(old, text);
            kb.ctrl('g')?;
            sleep(400);
            for c in format!("{line}\n").chars() {
                kb.tap(c)?;
                sleep(120);
            }
            for _ in 0..gone {
                kb.ctrl_shift('k')?;
                sleep(150);
            }
            type_text(&mut kb, &mut new, o)
        }
        None => {
            kb.ctrl('a')?;
            kb.tap('\u{8}')?;
            type_text(&mut kb, text, o)
        }
    };
    typed.map_err(|e| {
        format!("{e}\nthe tab may hold half-typed, unsaved text: undo or close it without saving")
    })?;

    println!("typed {file}");
    if let Some(cmd) = &o.check {
        kb.status(&format!("checking: {cmd}"));
        if !Command::new("sh").args(["-c", cmd]).status()?.success() {
            return Err(format!("check failed: {cmd}").into());
        }
    }
    if let Some(cmd) = &o.run {
        kb.status(&format!("running: {cmd}"));
        terminal(&mut kb, cmd)?;
    }
    if let Some(msg) = &o.commit {
        kb.status("committing");
        commit(path, msg)?;
    }
    tell(o, &format!("done, typed {file}"));
    kb.status(&format!("done {file}"));
    sleep(2000);
    // T3 Code is read in the browser
    if o.thread.is_some() {
        kb.browser()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{apply, away, changed, number, range, validate_settings, Opts};

    #[test]
    fn changed_lines() {
        assert_eq!(
            changed("a\nb\nc\n", "a\nx\ny\nc\n"),
            (2, 1, "x\ny\n".into())
        );
        assert_eq!(changed("a\nb\nc\n", "a\nc\n"), (2, 1, "".into()));
        assert_eq!(changed("a\nb\n", "a\nb\nc\n"), (3, 0, "c\n".into()));
        assert_eq!(changed("a\nb\n", "a\nx\n"), (2, 1, "x\n".into()));
    }

    #[test]
    fn applies_one_edit() {
        assert_eq!(apply("a\nb\nc\n", "b\n=====\nx\n").unwrap(), "a\nx\nc\n");
        assert!(apply("b b", "b\n=====\nx").is_err());
        assert!(apply("a", "z\n=====\nx").is_err());
    }

    #[test]
    fn parses_away_minutes() {
        assert_eq!(
            away("40-60:2", (9.0, 9.0)),
            Ok(((2400.0, 3600.0), (60.0, 180.0)))
        );
        assert_eq!(
            away("10-20", (2.0, 5.0)),
            Ok(((600.0, 1200.0), (120.0, 300.0)))
        );
    }

    #[test]
    fn parses_ranges() {
        assert_eq!(range("40-60", 0.2), Ok((40.0, 60.0)));
        assert_eq!(range("50", 0.5), Ok((25.0, 75.0)));
        assert!(range("-1", 0.0).is_ok_and(|r| r.0 < 0.0));
        assert!(range("a-b", 0.0).is_err());
    }

    fn check(wpm: f64, typos: f64) -> Result<(), &'static str> {
        validate_settings(&Opts {
            wpm: (wpm, wpm),
            typos: (typos, typos),
            think: (6.0, 6.0),
            break_every: (0.0, 0.0),
            break_for: (20.0, 20.0),
            save_every: (0.0, 0.0),
            browse: None,
            thread: None,
            chatty: false,
            commit: None,
            trust: false,
            run: None,
            check: None,
            try_cmd: None,
            try_every: (60.0, 180.0),
            stream: false,
            away: [((0.0, 0.0), (0.0, 0.0)); 3],
        })
    }

    #[test]
    fn parses_choice_numbers() {
        assert_eq!(number("42\n", (10.0, 60.0)), Some(42.0));
        assert_eq!(number(" 99 wpm", (10.0, 60.0)), Some(60.0));
        assert_eq!(number("nope", (10.0, 60.0)), None);
        assert_eq!(number("NaN", (10.0, 60.0)), None);
    }

    #[test]
    fn accepts_valid_settings() {
        assert!(check(70.0, 2.0).is_ok());
        assert!(check(1.0, 0.0).is_ok());
        assert!(check(300.0, 100.0).is_ok());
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
            assert!(check(wpm, 2.0).is_err(), "accepted WPM {wpm}");
        }
    }

    #[test]
    fn rejects_invalid_typo_percentages() {
        for typos in [-0.1, 100.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(check(70.0, typos).is_err(), "accepted typos {typos}");
        }
    }
}
