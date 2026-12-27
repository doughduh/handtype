use std::{
    collections::{BTreeSet, HashMap},
    error::Error,
    fs,
    io::Write,
    os::fd::AsFd,
    thread,
    time::{Duration, Instant},
};
use wayland_client::{
    event_created_child,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{
        wl_registry,
        wl_seat::{self, WlSeat},
    },
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1 as VkManager,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1 as Vk,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1 as Handle},
    zwlr_foreign_toplevel_manager_v1::{
        self as toplevels, ZwlrForeignToplevelManagerV1 as Toplevels,
    },
};

const CTRL: char = '\u{11}';
const SHIFT: char = '\u{12}';

#[derive(Default)]
struct Window {
    app_id: String,
    title: String,
    active: bool,
    handle: Option<Handle>,
}

impl Window {
    fn matches(&self, app: &str, title: &str) -> bool {
        self.app_id.to_lowercase().contains(app) && self.title.contains(title)
    }

    /// Zed titles are "project — file name"
    fn shows(&self, file: &str) -> bool {
        self.title.rsplit(" — ").next() == Some(file)
    }
}

#[derive(Default)]
struct State(HashMap<u32, Window>);

pub struct Keyboard {
    queue: EventQueue<State>,
    state: State,
    vk: Vk,
    seat: WlSeat,
    title: String,
    /// part of the editor's app_id
    app: String,
    /// Name of the target file; the focused window must be showing it
    pub file: String,
    bar: Option<crate::bar::Bar>,
    codes: HashMap<char, u32>,
    order: Vec<char>,
    start: Instant,
}

impl Keyboard {
    pub fn new(chars: BTreeSet<char>, title: String, app: String) -> Result<Self, Box<dyn Error>> {
        let conn = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        let seat: WlSeat = globals.bind(&qh, 1..=1, ())?;
        let manager: VkManager = globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| "compositor lacks virtual-keyboard (GNOME is unsupported)")?;
        let _: Toplevels = globals
            .bind(&qh, 1..=3, ())
            .map_err(|_| "compositor lacks wlr-foreign-toplevel (needed for focus safety)")?;
        let vk = manager.create_virtual_keyboard(&seat, &qh, ());

        // One key per distinct character, so any layout and Unicode work.
        let mut order = vec![CTRL, SHIFT, '\u{8}'];
        order.extend(
            chars
                .into_iter()
                .filter(|&c| c != CTRL && c != SHIFT && c != '\u{8}'),
        );
        if order.len() > 247 {
            return Err("too many distinct characters (max 247)".into());
        }
        let mut codes = HashMap::new();
        for (i, &c) in order.iter().enumerate() {
            codes.insert(c, i as u32 + 1);
        }
        let map = Self::keymap(&order);
        Self::upload(&vk, &map)?;

        let mut state = State::default();
        queue.roundtrip(&mut state)?;
        Ok(Self {
            queue,
            state,
            vk,
            seat,
            title,
            app: app.to_lowercase(),
            file: String::new(),
            bar: crate::bar::Bar::new().ok(),
            codes,
            order,
            start: Instant::now(),
        })
    }

    fn keymap(order: &[char]) -> String {
        let (mut keycodes, mut symbols) = (String::new(), String::new());
        for (i, &c) in order.iter().enumerate() {
            let code = i as u32 + 1;
            let sym = match c {
                CTRL => "Control_L".into(),
                SHIFT => "Shift_L".into(),
                '\u{8}' => "BackSpace".into(),
                '\n' => "Return".into(),
                '\t' => "Tab".into(),
                '\u{1b}' => "Escape".into(),
                '\u{f704}' => "F1".into(),
                '\u{f72b}' => "End".into(),
                c => format!("U{:04X}", c as u32),
            };
            keycodes += &format!("<K{code}> = {};\n", code + 8);
            symbols += &format!("key <K{code}> {{ [ {sym} ] }};\n");
        }
        symbols += "modifier_map Control { <K1> };\nmodifier_map Shift { <K2> };\n";
        format!("xkb_keymap {{\nxkb_keycodes {{ minimum = 8; maximum = 255;\n{keycodes}}};\nxkb_types {{ include \"complete\" }};\nxkb_compat {{ include \"complete\" }};\nxkb_symbols {{\n{symbols}}};\n}};\n\0")
    }

    fn upload(vk: &Vk, map: &str) -> Result<(), Box<dyn Error>> {
        let tmp = format!(
            "{}/handtype-{}-{}",
            std::env::var("XDG_RUNTIME_DIR")?,
            std::process::id(),
            fastrand::u64(..)
        );
        let mut f = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        fs::remove_file(&tmp)?;
        f.write_all(map.as_bytes())?;
        vk.keymap(1, f.as_fd(), map.len() as u32);
        Ok(())
    }

    /// Add a character that was not known when the keymap was made, such as Unicode from --stream.
    fn add_char(&mut self, c: char) -> Result<(), Box<dyn Error>> {
        if self.codes.contains_key(&c) {
            return Ok(());
        }
        if self.order.len() >= 247 {
            return Err("too many distinct characters (max 247)".into());
        }
        self.order.push(c);
        self.codes.insert(c, self.order.len() as u32);
        let map = Self::keymap(&self.order);
        Self::upload(&self.vk, &map)?;
        self.queue.roundtrip(&mut self.state)?;
        Ok(())
    }

    pub fn status(&mut self, text: &str) {
        // the bar is only a readout, typing goes on without it
        if let Some(bar) = &mut self.bar {
            if bar.show(text).is_err() {
                self.bar = None;
            }
        }
    }

    /// Raise the default browser's window
    pub fn browser(&mut self) -> Result<(), Box<dyn Error>> {
        let out = std::process::Command::new("xdg-settings")
            .args(["get", "default-web-browser"])
            .output()?;
        let name = String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_end_matches(".desktop")
            .to_lowercase();
        self.queue.roundtrip(&mut self.state)?;
        let window = self
            .state
            .0
            .values()
            .find(|w| !name.is_empty() && w.app_id.to_lowercase().contains(&name));
        if let Some(handle) = window.and_then(|w| w.handle.as_ref()) {
            handle.activate(&self.seat);
            self.queue.roundtrip(&mut self.state)?;
        } else {
            eprintln!("warning: no open window for the default browser");
        }
        Ok(())
    }

    /// Titles of the open Zed windows.
    pub fn windows(&self) -> Vec<&str> {
        self.state
            .0
            .values()
            .filter(|w| w.matches(&self.app, ""))
            .map(|w| w.title.as_str())
            .collect()
    }

    pub fn focus(&mut self) -> Result<(), Box<dyn Error>> {
        self.queue.roundtrip(&mut self.state)?;
        if self
            .state
            .0
            .values()
            .filter(|w| w.matches(&self.app, &self.title) && w.shows(&self.file))
            .count()
            > 1
        {
            return Err(format!(
                "several Zed windows show a file named {}, close or switch all but the target",
                self.file
            )
            .into());
        }
        if self.title.is_empty() {
            let shown = self
                .state
                .0
                .values()
                .find(|w| w.matches(&self.app, "") && w.shows(&self.file));
            if let Some(handle) = shown.and_then(|w| w.handle.as_ref()) {
                handle.activate(&self.seat);
                self.queue.roundtrip(&mut self.state)?;
                thread::sleep(Duration::from_millis(300));
            }
            return Ok(());
        }
        let found: Vec<_> = self
            .state
            .0
            .values()
            .filter(|w| w.matches(&self.app, &self.title))
            .collect();
        let [Window {
            handle: Some(handle),
            ..
        }] = found[..]
        else {
            return Err(format!(
                "--window must match one Zed window, open: {:?}",
                self.windows()
            )
            .into());
        };
        handle.activate(&self.seat);
        self.queue.roundtrip(&mut self.state)?;
        thread::sleep(Duration::from_millis(300));
        Ok(())
    }

    /// Sleep while still reading events, so a long rest does not drop the connection.
    pub fn idle(&mut self, secs: f64) -> Result<(), Box<dyn Error>> {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            thread::sleep((end - Instant::now()).min(Duration::from_secs(1)));
            self.queue.roundtrip(&mut self.state)?;
        }
        Ok(())
    }

    /// Pause until the target file is focused again, keys never go anywhere else
    fn wait(&mut self) -> Result<(), Box<dyn Error>> {
        let mut paused = false;
        loop {
            self.queue.roundtrip(&mut self.state)?;
            if self
                .state
                .0
                .values()
                .any(|w| w.active && w.matches(&self.app, &self.title) && w.shows(&self.file))
            {
                break;
            }
            if !self
                .state
                .0
                .values()
                .any(|w| w.matches(&self.app, &self.title))
            {
                return Err("the Zed window is gone: stopped typing".into());
            }
            self.status("paused, go back to the file in Zed");
            paused = true;
            thread::sleep(Duration::from_millis(500));
        }
        if paused {
            self.status(&format!("typing {}", self.file.clone()));
            // time to let go of the keyboard and mouse
            thread::sleep(Duration::from_millis(1500));
            return self.wait();
        }
        Ok(())
    }

    /// Press one key, but only while Zed is focused.
    pub fn tap(&mut self, c: char) -> Result<(), Box<dyn Error>> {
        self.wait()?;
        self.add_char(c)?;
        let code = *self.codes.get(&c).ok_or("character missing from keymap")?;
        self.vk
            .key(self.start.elapsed().as_millis() as u32, code, 1);
        self.queue.flush()?;
        thread::sleep(Duration::from_millis(fastrand::u64(15..45)));
        self.vk
            .key(self.start.elapsed().as_millis() as u32, code, 0);
        self.queue.roundtrip(&mut self.state)?;
        Ok(())
    }

    pub fn showing(&mut self) -> Result<bool, Box<dyn Error>> {
        self.queue.roundtrip(&mut self.state)?;
        Ok(self
            .state
            .0
            .values()
            .any(|w| w.matches(&self.app, &self.title) && w.shows(&self.file)))
    }

    /// Return in the focused Zed window, for the trust dialog; skips the target file check
    pub fn dismiss(&mut self) -> Result<(), Box<dyn Error>> {
        if !self
            .state
            .0
            .values()
            .any(|w| w.active && w.matches(&self.app, &self.title))
        {
            return Err("focused window is not Zed: stopped".into());
        }
        let code = self.codes[&'\n'];
        self.vk
            .key(self.start.elapsed().as_millis() as u32, code, 1);
        self.queue.flush()?;
        thread::sleep(Duration::from_millis(fastrand::u64(15..45)));
        self.vk
            .key(self.start.elapsed().as_millis() as u32, code, 0);
        self.queue.roundtrip(&mut self.state)?;
        Ok(())
    }

    pub fn ctrl(&mut self, c: char) -> Result<(), Box<dyn Error>> {
        self.chord(&[CTRL], 4, c)
    }

    pub fn ctrl_shift(&mut self, c: char) -> Result<(), Box<dyn Error>> {
        self.chord(&[CTRL, SHIFT], 5, c)
    }

    fn chord(&mut self, held: &[char], mask: u32, c: char) -> Result<(), Box<dyn Error>> {
        self.wait()?;
        // some compositors ignore modifiers() and need the keys held
        for m in held {
            self.vk
                .key(self.start.elapsed().as_millis() as u32, self.codes[m], 1);
        }
        self.vk.modifiers(mask, 0, 0, 0);
        let result = self.tap(c);
        for m in held {
            self.vk
                .key(self.start.elapsed().as_millis() as u32, self.codes[m], 0);
        }
        self.vk.modifiers(0, 0, 0, 0);
        self.queue.roundtrip(&mut self.state)?;
        result
    }
}

impl Dispatch<Toplevels, ()> for State {
    fn event(
        _: &mut Self,
        _: &Toplevels,
        _: toplevels::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
    event_created_child!(State, Toplevels, [toplevels::EVT_TOPLEVEL_OPCODE => (Handle, ())]);
}

impl Dispatch<Handle, ()> for State {
    fn event(
        s: &mut Self,
        h: &Handle,
        e: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = h.id().protocol_id();
        if let handle::Event::Closed = e {
            s.0.remove(&id);
            h.destroy();
            return;
        }
        let w = s.0.entry(id).or_default();
        w.handle = Some(h.clone());
        match e {
            handle::Event::AppId { app_id } => w.app_id = app_id,
            handle::Event::Title { title } => w.title = title,
            handle::Event::State { state } => {
                w.active = state
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|bytes| u32::from_ne_bytes(*bytes) == 2)
            }
            _ => {}
        }
    }
}

macro_rules! ignore {
    ($($t:ty: $e:ty),*) => {$(impl Dispatch<$t, ()> for State {
        fn event(_: &mut Self, _: &$t, _: $e, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    })*};
}
ignore!(WlSeat: wl_seat::Event, VkManager: <VkManager as Proxy>::Event, Vk: <Vk as Proxy>::Event);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
