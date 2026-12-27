mod bar;
mod kbd;

use std::{
    cell::Cell,
    collections::{hash_map::DefaultHasher, BTreeSet},
    error::Error,
    fs,
    hash::{Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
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
  handtype <file> --resume
  handtype <file> <file>... --stream --thread ID < /dev/null
  handtype --list

OPTIONS
  N is a number or a range like 40-60. One number still varies wpm and breaks.
  --replace       retype a file that already has content
  --edit          stdin is old text, a line with =====, new text; types only what changed
  --resume        continue a stopped or killed run; without stdin, reuses its saved text and options
  --verify        compare the saved file with what was sent, a difference stops --run and --commit
  --verify-lines  save and compare after every line, a difference stops the run (not with --edit)
  --app-id TEXT   part of the editor's Wayland app_id (default zed); keys stay Zed's
  --seed N        repeat the same random choices
  --ask-speed W   with --thread, ask the line speed once (default), never, each-line or every W lines
  --max-breaks N  rest at most N times
  --skip-breaks   no rests of any kind
  --stream-tail N characters echoed in each --stream question (default 600, 0 none)
  --window TEXT   use the Zed window with TEXT in its title
  --wpm N         typing speed, changes every line and word (default 35-55)
  --typos N       percent chance of a corrected typo (default 1-3, 0 disables)
  --think N       percent chance of a long pause after a line (default 4-8)
  --save-every S  save the file about every S seconds, between lines (default 0, off)
  --break-every S rest about every S seconds, between lines (default 0, off)
  --break-for S   rest length in seconds, about (default 10-30)
  --browse URL    open URL once and switch to the browser each rest (needs --break-every)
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

PROJECT DEFAULTS
  A .handtype file beside the target or above it, one option per line, such as
  "--wpm 40-50". Only typing, save, break and question options are allowed.

THREAD REPLIES
  Any question can be answered with pause, resume, stop, skip break or wpm N.
  Replies are only read when handtype asks.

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
  numbers for line speed and rest length, fenced next lines for --stream,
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
    resume: bool,
    verify: bool,
    verify_lines: bool,
    app: String,
    /// lines between speed questions: 0 never, u32::MAX once
    ask_every: u32,
    max_breaks: u32,
    stream_tail: usize,
    stop: Cell<bool>,
    skip: Cell<bool>,
    wpm_reply: Cell<Option<f64>>,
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

/// Send to the thread and wait for its reply; None when there is no thread or it fails.
fn send(o: &Opts, message: &str) -> Option<String> {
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

#[derive(Debug, PartialEq)]
enum Control {
    Pause,
    Resume,
    Stop,
    Skip,
    Wpm(f64),
}

fn control(reply: &str) -> Option<Control> {
    let reply = reply.trim().to_lowercase();
    match reply.as_str() {
        "pause" => Some(Control::Pause),
        "resume" => Some(Control::Resume),
        "stop" => Some(Control::Stop),
        "skip break" => Some(Control::Skip),
        _ => {
            let n: f64 = reply.strip_prefix("wpm ")?.trim().parse().ok()?;
            (n.is_finite() && n >= 1.0).then_some(Control::Wpm(n))
        }
    }
}

/// `send` with the control replies handled here, the question is repeated after them
fn ask(o: &Opts, message: &str) -> Option<String> {
    let mut paused = false;
    loop {
        let question = if paused {
            "paused: reply resume or stop"
        } else {
            message
        };
        let reply = send(o, question)?;
        match control(&reply) {
            Some(Control::Stop) => {
                o.stop.set(true);
                return None;
            }
            Some(Control::Pause) => paused = true,
            Some(Control::Resume) => paused = false,
            Some(Control::Skip) => {
                o.skip.set(true);
                if message.contains("rest length") {
                    return None;
                }
            }
            Some(Control::Wpm(n)) => o.wpm_reply.set(Some(n)),
            None if paused => {}
            None => return Some(reply),
        }
    }
}

/// The lines inside a fenced reply; None for ordinary chat
fn unfence(reply: &str) -> Option<&str> {
    let (_, body) = reply.trim().strip_prefix("```")?.split_once('\n')?;
    body.strip_suffix("```")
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

const STOPPED: &str = "stopped by the thread, --resume continues";

fn type_text(
    kb: &mut kbd::Keyboard,
    text: &mut String,
    mut typed: usize,
    state: Option<&Path>,
    path: &Path,
    o: &Opts,
) -> Result<(), Box<dyn Error>> {
    let file = kb.file.clone();

    let mut lines = 0;
    let mut speed = None;
    // ms per char at 5 chars per word
    let mut roll = || {
        let due = o.ask_every > 0 && lines % o.ask_every == 0;
        lines += 1;
        if due && o.wpm_reply.get().is_none() {
            speed = choose(
                o,
                "typing speed in words per minute for the next line",
                o.wpm,
            );
        }
        // a speed asked once or every N lines holds until the next question
        let wpm = o
            .wpm_reply
            .get()
            .or(speed.map(|s| s * (0.9 + fastrand::f64() * 0.2)))
            .unwrap_or_else(|| pick(o.wpm));
        (12000.0 / wpm, pick(o.typos), pick(o.think))
    };
    let (mut base, mut typos, mut think) = roll();
    let [pee, eat, off] = o.away;
    let rests = [(o.break_every, o.break_for), pee, eat, off];
    let mut timers = rests.map(|(every, _)| (Instant::now(), pick(every)));
    let mut save_timer = (Instant::now(), pick(o.save_every));
    let mut try_timer = (Instant::now(), pick(o.try_every));
    let mut rested = 0;
    let mut opened = false;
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
                if o.skip.replace(false) || rested >= o.max_breaks {
                    *timer = (Instant::now(), pick(every));
                    continue;
                }
                // only the plain break browses
                let url = o.browse.as_ref().filter(|_| i == 0);
                if let Some(url) = url {
                    // a second open would add another tab
                    if !opened {
                        let browser =
                            std::env::var("HANDTYPE_BROWSER").unwrap_or_else(|_| "xdg-open".into());
                        Command::new(browser)
                            .arg(url)
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()?;
                        opened = true;
                    }
                    sleep(1500);
                    kb.browser()?;
                }
                let kind = ["break", "pee", "eat", "off"][i];
                let mut secs = choose(o, &format!("{kind} rest length in seconds"), length)
                    .unwrap_or_else(|| pick(length));
                if o.skip.replace(false) || o.stop.get() {
                    secs = 0.0;
                }
                rested += 1;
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
                let wpm = o.wpm_reply.get().unwrap_or_else(|| pick(o.wpm));
                base = (base + 12000.0 / wpm) / 2.0;
            }
            if c == '\n' {
                (base, typos, think) = roll();
            }
            typed += c.len_utf8();
            if c == '\n' && o.verify_lines {
                kb.ctrl('s')?;
                sleep(500);
                // saving trims trailing spaces
                let trim = |s: &str| s.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
                if let Some(diff) =
                    differs(&trim(&text[..typed]), &trim(&fs::read_to_string(path)?))
                {
                    return Err(
                        format!("verify failed, {diff}; fix the file, then --resume").into(),
                    );
                }
            }
            if o.stop.get() {
                kb.ctrl('s')?;
                return Err(STOPPED.into());
            }
        }
        if !o.stream {
            break;
        }
        let skip = text.chars().count().saturating_sub(o.stream_tail);
        let tail: String = text.chars().skip(skip).collect();
        let after = if tail.is_empty() {
            String::new()
        } else {
            format!(" after:\n{tail}\n")
        };
        let prompt = format!("next chunk for {file}{after}: reply with only the next raw lines inside one ``` fence, or done if the file is complete");
        let chunk = loop {
            let Some(reply) = ask(o, &prompt) else {
                if o.stop.get() {
                    kb.ctrl('s')?;
                    return Err(STOPPED.into());
                }
                return Err("could not ask the thread for the next chunk".into());
            };
            if reply.trim().eq_ignore_ascii_case("done") {
                break None;
            }
            if let Some(chunk) = unfence(&reply) {
                break Some(chunk.replace("\r\n", "\n"));
            }
        };
        let Some(chunk) = chunk else { break };
        if !text.is_empty() && !text.ends_with('\n') && !chunk.starts_with('\n') {
            text.push('\n');
        }
        text.push_str(&chunk);
        if let Some(state) = state {
            save_text(state, text)?;
        }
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

struct Cli {
    files: Vec<String>,
    replace: bool,
    edit: bool,
    dry: bool,
    list: bool,
    help: bool,
    window: String,
    seed: Option<u64>,
    o: Opts,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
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
            resume: false,
            verify: false,
            verify_lines: false,
            app: "zed".into(),
            ask_every: u32::MAX,
            max_breaks: u32::MAX,
            stream_tail: 600,
            stop: Cell::new(false),
            skip: Cell::new(false),
            wpm_reply: Cell::new(None),
            away: [((0.0, 0.0), (0.0, 0.0)); 3],
        }
    }
}

fn parse(args: &[String]) -> Result<Cli, Box<dyn Error>> {
    let mut c = Cli {
        files: Vec::new(),
        replace: false,
        edit: false,
        dry: false,
        list: false,
        help: false,
        window: String::new(),
        seed: None,
        o: Opts::default(),
    };
    let o = &mut c.o;
    let mut args = args.iter().cloned();
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match a.as_str() {
            "--wpm" => o.wpm = range(&value()?, 0.2)?,
            "--typos" => o.typos = range(&value()?, 0.0)?,
            "--think" => o.think = range(&value()?, 0.0)?,
            "--break-every" => o.break_every = range(&value()?, 0.5)?,
            "--break-for" => o.break_for = range(&value()?, 0.5)?,
            "--save-every" => o.save_every = range(&value()?, 0.5)?,
            "--browse" => o.browse = Some(value()?),
            "--pee" => o.away[0] = away(&value()?, (2.0, 5.0))?,
            "--eat" => o.away[1] = away(&value()?, (20.0, 40.0))?,
            "--off" => o.away[2] = away(&value()?, (45.0, 90.0))?,
            "--thread" => o.thread = Some(value()?),
            "--try" => o.try_cmd = Some(value()?),
            "--try-every" => o.try_every = range(&value()?, 0.5)?,
            "--check" => o.check = Some(value()?),
            "--run" => o.run = Some(value()?),
            "--commit" => o.commit = Some(value()?),
            "--app-id" => o.app = value()?,
            "--ask-speed" => {
                o.ask_every = match value()?.as_str() {
                    "once" => u32::MAX,
                    "never" => 0,
                    "each-line" => 1,
                    n => n.parse()?,
                }
            }
            "--max-breaks" => o.max_breaks = value()?.parse()?,
            "--skip-breaks" => o.max_breaks = 0,
            "--stream-tail" => o.stream_tail = value()?.parse()?,
            "--window" => c.window = value()?,
            "--seed" => c.seed = Some(value()?.parse()?),
            "--estimate" => c.dry = true,
            "--replace" => c.replace = true,
            "--edit" => c.edit = true,
            "--chatty" => o.chatty = true,
            "--trust" => o.trust = true,
            "--stream" => o.stream = true,
            "--resume" => o.resume = true,
            "--verify" => o.verify = true,
            "--verify-lines" => o.verify_lines = true,
            "--list" => c.list = true,
            "-h" | "--help" => c.help = true,
            _ if a.starts_with('-') => return Err(format!("unknown option {a}\n{USAGE}").into()),
            _ => c.files.push(a),
        }
    }
    Ok(c)
}

/// options a project file may set, none of them runs or opens anything
const PROJECT: [&str; 12] = [
    "--wpm",
    "--typos",
    "--think",
    "--save-every",
    "--break-every",
    "--break-for",
    "--max-breaks",
    "--skip-breaks",
    "--ask-speed",
    "--stream-tail",
    "--verify",
    "--verify-lines",
];

fn project_args(text: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (flag, value) = line.split_once(' ').unwrap_or((line, ""));
        if !PROJECT.contains(&flag) {
            return Err(format!(".handtype cannot set {flag}"));
        }
        args.push(flag.into());
        if !value.is_empty() {
            args.push(value.trim().into());
        }
    }
    Ok(args)
}

/// where the lock and resume state of a target live, without extension
fn state_path(file: &str) -> Result<PathBuf, Box<dyn Error>> {
    let base = match std::env::var_os("XDG_STATE_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var("HOME")?).join(".local/state"),
    }
    .join("handtype");
    fs::create_dir_all(&base)?;
    let full = std::path::absolute(file)?;
    let full = full.canonicalize().unwrap_or(full);
    let mut hash = DefaultHasher::new();
    full.hash(&mut hash);
    Ok(base.join(format!("{:016x}", hash.finish())))
}

fn save(state: &Path, args: &[String], text: &str) -> Result<(), Box<dyn Error>> {
    let tmp = state.with_extension("tmp");
    fs::write(
        &tmp,
        serde_json::json!({ "args": args, "text": text }).to_string(),
    )?;
    fs::rename(tmp, state.with_extension("json"))?;
    Ok(())
}

fn load(state: &Path) -> Option<(Vec<String>, String)> {
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(state.with_extension("json")).ok()?).ok()?;
    let args = serde_json::from_value(json.get("args")?.clone()).ok()?;
    Some((args, json.get("text")?.as_str()?.into()))
}

fn save_text(state: &Path, text: &str) -> Result<(), Box<dyn Error>> {
    let args = load(state).map(|s| s.0).unwrap_or_default();
    save(state, &args, text)
}

/// Where to go on typing: bytes of `text` already saved, and whether to delete
/// the final newline the editor added on save
fn resume_at(text: &str, saved: &str) -> Option<(usize, bool)> {
    if text.starts_with(saved) {
        return Some((saved.len(), false));
    }
    let cut = saved.strip_suffix('\n')?;
    text.starts_with(cut).then_some((cut.len(), true))
}

/// The first line that differs, final newlines aside
fn differs(sent: &str, saved: &str) -> Option<String> {
    let sent: Vec<_> = sent.trim_end_matches('\n').split('\n').collect();
    let saved = saved.replace("\r\n", "\n");
    let saved: Vec<_> = saved.trim_end_matches('\n').split('\n').collect();
    let at = (0..sent.len().max(saved.len())).find(|&i| sent.get(i) != saved.get(i))?;
    Some(format!(
        "line {}: sent {:?}, saved {:?}",
        at + 1,
        sent.get(at).unwrap_or(&""),
        saved.get(at).unwrap_or(&"")
    ))
}

fn run() -> Result<(), Box<dyn Error>> {
    let cli: Vec<String> = std::env::args().skip(1).collect();
    let first = parse(&cli)?;
    if first.help {
        println!("{HELP}");
        return Ok(());
    }
    if first.list {
        let kb = kbd::Keyboard::new(BTreeSet::new(), first.window, first.o.app)?;
        for title in kb.windows() {
            println!("{title}");
        }
        return Ok(());
    }
    let files = first.files;
    if files.is_empty() {
        return Err(USAGE.into());
    }
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let input = input.replace("\r\n", "\n");
    if files.len() > 1 && (!first.o.stream || !input.is_empty() || first.edit) {
        return Err("several files need --stream, empty stdin and no --edit".into());
    }
    for file in &files {
        one(file, &cli, input.clone())?;
    }
    Ok(())
}

fn one(file: &str, cli: &[String], mut text: String) -> Result<(), Box<dyn Error>> {
    let mut args = Vec::new();
    let full = std::path::absolute(file)?;
    if let Some(found) = full
        .ancestors()
        .skip(1)
        .map(|d| d.join(".handtype"))
        .find(|p| p.is_file())
    {
        args = project_args(&fs::read_to_string(found)?)?;
    }
    let state = state_path(file)?;
    let given = parse(cli)?;
    // options of this run, without the file names
    let mut kept: Vec<String> = cli
        .iter()
        .filter(|a| !given.files.contains(a))
        .cloned()
        .collect();
    if given.o.resume && text.is_empty() {
        if let Some((old, saved)) = load(&state) {
            kept = old.into_iter().chain(kept).collect();
            text = saved;
        }
    }
    args.extend(kept.iter().cloned());
    let Cli {
        mut replace,
        edit,
        dry,
        window,
        seed,
        o,
        ..
    } = parse(&args)?;
    if let Some(seed) = seed {
        fastrand::seed(seed);
    }
    validate_settings(&o)?;
    if text.is_empty() && !o.stream && !o.resume {
        return Err(USAGE.into());
    }
    let mut before = None;
    if edit {
        if o.stream || o.resume || o.verify_lines {
            return Err("--edit cannot be used with --stream, --resume or --verify-lines".into());
        }
        (before, text) = fs::read_to_string(file)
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

    // held until the run ends, the kernel drops it if handtype is killed
    let lock = fs::File::create(state.with_extension("lock"))?;
    lock.try_lock()
        .map_err(|_| format!("another handtype is typing {file}"))?;
    if !edit {
        save(&state, &kept, &text)?;
    }
    let state_of = (!edit).then_some(state.as_path());
    session(
        file,
        &mut text,
        before,
        window,
        replace || o.resume,
        state_of,
        &o,
    )
    .inspect_err(|e| tell(&o, &format!("failed on {file}: {e}")))?;
    // an --edit fix keeps the stopped run resumable
    if !edit {
        let _ = fs::remove_file(state.with_extension("json"));
    }
    Ok(())
}

fn session(
    file: &str,
    text: &mut String,
    before: Option<String>,
    window: String,
    replace: bool,
    state: Option<&Path>,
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
    chars.extend(['\u{1b}', '\u{f704}', '\u{f72b}']);
    if o.resume {
        // the file may hold text that stdin does not
        chars.extend(fs::read_to_string(path).unwrap_or_default().chars());
    }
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
    let mut kb = kbd::Keyboard::new(chars, window, o.app.clone())?;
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
            type_text(&mut kb, &mut new, 0, None, path, o)
        }
        None if o.resume => {
            // the tab may be ahead of the disk
            kb.ctrl('s')?;
            sleep(700);
            let saved = fs::read_to_string(path)?.replace("\r\n", "\n");
            if o.stream && saved.starts_with(text.as_str()) {
                text.clone_from(&saved);
            }
            let (at, extra) =
                resume_at(text, &saved).ok_or("the file is not a prefix of the text to type")?;
            kb.ctrl('\u{f72b}')?;
            if extra {
                kb.tap('\u{8}')?;
            }
            type_text(&mut kb, text, at, state, path, o)
        }
        None => {
            kb.ctrl('a')?;
            kb.tap('\u{8}')?;
            type_text(&mut kb, text, 0, state, path, o)
        }
    };
    typed.map_err(|e| {
        format!("{e}\nthe tab may hold half-typed, unsaved text: undo or close it without saving")
    })?;

    println!("typed {file}");
    if o.verify {
        if let Some(diff) = differs(text, &fs::read_to_string(path)?) {
            return Err(format!("verify failed, {diff}").into());
        }
    }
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
    use super::{
        apply, away, changed, control, differs, number, project_args, range, resume_at, unfence,
        validate_settings, Control, Opts,
    };

    #[test]
    fn reads_thread_replies() {
        assert_eq!(control(" Skip break\n"), Some(Control::Skip));
        assert_eq!(control("wpm 7"), Some(Control::Wpm(7.0)));
        assert_eq!(control("wpm 0"), None);
        assert_eq!(control("please stop"), None);
        assert_eq!(unfence("```rs\na\n\n```"), Some("a\n\n"));
        assert_eq!(unfence("how is it going?"), None);
    }

    #[test]
    fn resumes_and_verifies() {
        assert_eq!(resume_at("ab\ncd\n", "ab\n"), Some((3, false)));
        assert_eq!(resume_at("abcd", "ab\n"), Some((2, true)));
        assert_eq!(resume_at("abcd", "x"), None);
        assert_eq!(differs("a\nb", "a\nb\n"), None);
        assert!(differs("a\nb", "a\nc\n").is_some_and(|d| d.starts_with("line 2")));
    }

    #[test]
    fn project_file_cannot_run_commands() {
        assert_eq!(project_args("--wpm 40-50\n").unwrap(), ["--wpm", "40-50"]);
        assert!(project_args("--run rm -rf .").is_err());
    }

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
            ..Opts::default()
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
