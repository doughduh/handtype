use font8x8::UnicodeFonts;
use std::{error::Error, fs, os::fd::AsFd, os::unix::fs::FileExt};
use wayland_client::{
    globals::{registry_queue_init, GlobalListContents},
    protocol::{
        wl_buffer, wl_compositor::WlCompositor, wl_registry::WlRegistry, wl_shm,
        wl_shm_pool::WlShmPool, wl_surface::WlSurface,
    },
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self as layer, Anchor, ZwlrLayerSurfaceV1},
};

const HEIGHT: usize = 24;

#[derive(Default)]
struct State {
    width: usize,
}

pub struct Bar {
    queue: EventQueue<State>,
    state: State,
    surface: WlSurface,
    shm: wl_shm::WlShm,
}

impl Bar {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let conn = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=4, ())?;
        let shm = globals.bind(&qh, 1..=1, ())?;
        let shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ())?;
        let surface = compositor.create_surface(&qh, ());
        let bar =
            shell.get_layer_surface(&surface, None, Layer::Overlay, "handtype".into(), &qh, ());
        bar.set_anchor(Anchor::Bottom | Anchor::Left | Anchor::Right);
        bar.set_size(0, HEIGHT as u32);
        bar.set_exclusive_zone(HEIGHT as i32);
        surface.commit();
        let mut state = State::default();
        queue.roundtrip(&mut state)?;
        Ok(Self {
            queue,
            state,
            surface,
            shm,
        })
    }

    pub fn show(&mut self, text: &str) -> Result<(), Box<dyn Error>> {
        self.queue.roundtrip(&mut self.state)?;
        let width = self.state.width;
        if width == 0 {
            return Ok(());
        }
        let mut pixels = [0x1e, 0x1e, 0x1e, 0xff].repeat(width * HEIGHT);
        let text = format!("handtype: {text}");
        for (i, c) in text.chars().take(width.saturating_sub(16) / 8).enumerate() {
            let glyph = font8x8::BASIC_FONTS.get(c).unwrap_or_default();
            for (y, row) in glyph.iter().enumerate() {
                for x in 0..8 {
                    if row & (1 << x) != 0 {
                        let at = ((y + 8) * width + 8 + i * 8 + x) * 4;
                        pixels[at..at + 3].fill(0xe0);
                    }
                }
            }
        }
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
