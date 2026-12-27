use fontdue::{Font, FontSettings};
use std::{error::Error, fs, os::fd::AsFd, os::unix::fs::FileExt};
use wayland_client::{
    globals::{registry_queue_init, GlobalListContents},
    protocol::{
        wl_buffer, wl_compositor::WlCompositor, wl_region::WlRegion, wl_registry::WlRegistry,
        wl_shm, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
    },
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self as layer, Anchor, ZwlrLayerSurfaceV1},
};

const HEIGHT: usize = 30;
const WIDTH: usize = 560;
const PX: f32 = 14.0;

#[derive(Default)]
struct State {
    width: usize,
}

pub struct Bar {
    queue: EventQueue<State>,
    state: State,
    surface: WlSurface,
    shm: wl_shm::WlShm,
    font: Font,
}

impl Bar {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let path = std::process::Command::new("fc-match")
            .args(["-f", "%{file}", "JetBrainsMono Nerd Font"])
            .output()?
            .stdout;
        let font = Font::from_bytes(fs::read(String::from_utf8(path)?)?, FontSettings::default())?;
        let conn = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=4, ())?;
        let shm = globals.bind(&qh, 1..=1, ())?;
        let shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ())?;
        let surface = compositor.create_surface(&qh, ());
        let bar =
            shell.get_layer_surface(&surface, None, Layer::Overlay, "handtype".into(), &qh, ());
        bar.set_anchor(Anchor::Top);
        bar.set_size(WIDTH as u32, HEIGHT as u32);
        bar.set_margin(6, 0, 0, 0);
        // an empty input region lets clicks pass through
        let region = compositor.create_region(&qh, ());
        surface.set_input_region(Some(&region));
        region.destroy();
        surface.commit();
        let mut state = State::default();
        queue.roundtrip(&mut state)?;
        Ok(Self {
            queue,
            state,
            surface,
            shm,
            font,
        })
    }

    pub fn show(&mut self, text: &str) -> Result<(), Box<dyn Error>> {
        self.queue.roundtrip(&mut self.state)?;
        let width = self.state.width;
        if width == 0 {
            return Ok(());
        }
        let pixels = draw(&self.font, text, width);
        let path = format!(
            "{}/handtype-bar-{}",
            std::env::var("XDG_RUNTIME_DIR")?,
            std::process::id()
        );
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        fs::remove_file(&path)?;
        file.write_all_at(&pixels, 0)?;
        let qh = self.queue.handle();
        let pool = self
            .shm
            .create_pool(file.as_fd(), pixels.len() as i32, &qh, ());
        let buffer = pool.create_buffer(
            0,
            width as i32,
            HEIGHT as i32,
            width as i32 * 4,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        pool.destroy();
        self.surface.attach(Some(&buffer), 0, 0);
        self.surface.damage(0, 0, width as i32, HEIGHT as i32);
        self.surface.commit();
        self.queue.roundtrip(&mut self.state)?;
        Ok(())
    }
}

/// Premultiplied BGRA pill, centred in a transparent strip
fn draw(font: &Font, text: &str, width: usize) -> Vec<u8> {
    let icon = match text.split([' ', ',']).next().unwrap_or_default() {
        "typing" => '\u{f040}',
        "trying" | "running" => '\u{f04b}',
        "checking" => '\u{f002}',
        "committing" => '\u{e729}',
        "done" => '\u{f00c}',
        _ => '\u{f0f4}',
    };
    let advance = font.metrics('m', PX).advance_width;
    let max = ((width as f32 - 60.0) / advance) as usize;
    let text: Vec<char> = format!("handtype: {text}").chars().take(max).collect();
    let pill = text.len() as f32 * advance + 54.0;
    let left = (width as f32 - pill) / 2.0;
    let r = HEIGHT as f32 / 2.0;
    let mut pixels = vec![0; width * HEIGHT * 4];
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % width) as f32 + 0.5, (i / width) as f32 + 0.5);
        let near = x.clamp(left + r, left + pill - r);
        let a = (r + 0.5 - (x - near).hypot(y - r)).clamp(0.0, 1.0);
        let v = (30.0 * a) as u8;
        p.copy_from_slice(&[v, v, v, (255.0 * a) as u8]);
    }
    let mut glyph = |c: char, pen: f32, color: [u8; 3]| {
        let (m, cover) = font.rasterize(c, PX);
        let x0 = pen as i32 + m.xmin;
        let y0 = 20 - m.height as i32 - m.ymin;
        for (i, &a) in cover.iter().enumerate() {
            let x = x0 + (i % m.width) as i32;
            let y = y0 + (i / m.width) as i32;
            if x < 0 || y < 0 || x >= width as i32 || y >= HEIGHT as i32 {
                continue;
            }
            let at = (y as usize * width + x as usize) * 4;
            for k in 0..3 {
                let old = pixels[at + k] as u32;
                pixels[at + k] =
                    ((color[k] as u32 * a as u32 + old * (255 - a as u32)) / 255) as u8;
            }
        }
    };
    glyph(icon, left + 16.0, [0x3c, 0x9c, 0xff]);
    for (i, &c) in text.iter().enumerate() {
        glyph(c, left + 38.0 + i as f32 * advance, [0xe0; 3]);
    }
    pixels
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        s: &mut Self,
        bar: &ZwlrLayerSurfaceV1,
        e: layer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let layer::Event::Configure { serial, width, .. } = e {
            bar.ack_configure(serial);
            s.width = width as usize;
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for State {
    fn event(
        _: &mut Self,
        buffer: &wl_buffer::WlBuffer,
        e: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = e {
            buffer.destroy();
        }
    }
}

macro_rules! ignore {
    ($($t:ty),*) => {$(impl Dispatch<$t, ()> for State {
        fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    })*};
}
ignore!(
    WlCompositor,
    WlSurface,
    wl_shm::WlShm,
    WlShmPool,
    WlRegion,
    ZwlrLayerShellV1
);

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
