//! One Wayland connection to one instance's headless sway, used for everything the agent does:
//! * capture with `zwlr_screencopy_manager_v1` (whole output or a region) into a reusable shm buffer
//! * keyboard with `zwp_virtual_keyboard_v1`, using a STANDARD keymap and real evdev keycodes
//!   (Cordial ignores the keymap and reads raw evdev codes; Sober honours the keymap)
//! * pointer with `zwlr_virtual_pointer_v1` (absolute moves, relative mouse-look, buttons, wheel)
//!
//! Keep ONE `Session` alive per alt: Sober ignores keys from a freshly created virtual keyboard
//! until it sees a click, so the agent clicks somewhere harmless once after `Session::connect`.

pub mod keys;

use anyhow::{anyhow, bail, Context, Result};
use bss_vision::{Frame, Order};
use rustix::fs::{ftruncate, memfd_create, MemfdFlags};
use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_keyboard, wl_output, wl_output::WlOutput, wl_pointer, wl_registry::WlRegistry,
    wl_seat::WlSeat, wl_shm, wl_shm::WlShm, wl_shm_pool::WlShmPool,
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

/// A standard US layout. sway's libxkbcommon resolves the includes from /usr/share/X11/xkb and sends
/// clients the fully compiled keymap, so this tiny string is enough.
pub const KEYMAP: &str = "xkb_keymap {
  xkb_keycodes  { include \"evdev+aliases(qwerty)\" };
  xkb_types     { include \"complete\" };
  xkb_compat    { include \"complete\" };
  xkb_symbols   { include \"pc+us+inet(evdev)\" };
  xkb_geometry  { include \"pc(pc105)\" };
};
";

#[derive(Default)]
struct FrameState {
    format: Option<wl_shm::Format>,
    width: u32,
    height: u32,
    stride: u32,
    buffer_done: bool,
    y_invert: bool,
    ready: bool,
    failed: bool,
}

#[derive(Default)]
struct State {
    frame: FrameState,
    output_size: Option<(i32, i32)>,
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &WlRegistry, _: wayland_client::protocol::wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WlOutput, ()> for State {
    fn event(state: &mut Self, _: &WlOutput, event: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_output::Event::Mode { flags: WEnum::Value(flags), width, height, .. } = event {
            if flags.contains(wl_output::Mode::Current) {
                state.output_size = Some((width, height));
            }
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for State {
    fn event(state: &mut Self, _: &ZwlrScreencopyFrameV1, event: zwlr_screencopy_frame_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use zwlr_screencopy_frame_v1::Event;
        let f = &mut state.frame;
        match event {
            Event::Buffer { format, width, height, stride } => {
                if let WEnum::Value(fmt) = format {
                    if f.format.is_none() {
                        f.format = Some(fmt);
                        f.width = width;
                        f.height = height;
                        f.stride = stride;
                    }
                }
            }
            Event::BufferDone => f.buffer_done = true,
            Event::Flags { flags: WEnum::Value(fl) } => f.y_invert = fl.contains(zwlr_screencopy_frame_v1::Flags::YInvert),
            Event::Ready { .. } => f.ready = true,
            Event::Failed => f.failed = true,
            _ => {}
        }
    }
}

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ZwlrScreencopyManagerV1);
delegate_noop!(State: ZwlrVirtualPointerManagerV1);
delegate_noop!(State: ZwlrVirtualPointerV1);
delegate_noop!(State: ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ZwpVirtualKeyboardV1);

struct ShmBuf {
    fd: OwnedFd,
    pool: WlShmPool,
    buffer: WlBuffer,
    format: wl_shm::Format,
    width: u32,
    height: u32,
    stride: u32,
}

/// Capture statistics for experiment 6.
#[derive(Debug, Default, Clone, Copy)]
pub struct CaptureTiming {
    /// request -> buffer description from the compositor
    pub negotiate: Duration,
    /// copy request -> `ready`
    pub copy: Duration,
    /// shm -> our Vec
    pub read: Duration,
}

pub struct Session {
    conn: Connection,
    queue: EventQueue<State>,
    qh: QueueHandle<State>,
    state: State,
    shm: WlShm,
    output: WlOutput,
    seat: WlSeat,
    screencopy: ZwlrScreencopyManagerV1,
    kbd_mgr: Option<ZwpVirtualKeyboardManagerV1>,
    ptr_mgr: Option<ZwlrVirtualPointerManagerV1>,
    keyboard: Option<ZwpVirtualKeyboardV1>,
    pointer: Option<ZwlrVirtualPointerV1>,
    shmbuf: Option<ShmBuf>,
    mods: u32,
    t0: Instant,
    pub last_timing: CaptureTiming,
}

impl Session {
    /// Connect using WAYLAND_DISPLAY / XDG_RUNTIME_DIR from the environment.
    pub fn connect() -> Result<Session> {
        let conn = Connection::connect_to_env().context("connecting to Wayland (check WAYLAND_DISPLAY and XDG_RUNTIME_DIR)")?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn).context("reading the Wayland registry")?;
        let qh = queue.handle();
        let shm: WlShm = globals.bind(&qh, 1..=1, ()).context("compositor has no wl_shm")?;
        let output: WlOutput = globals.bind(&qh, 1..=4, ()).context("compositor has no wl_output")?;
        let seat: WlSeat = globals.bind(&qh, 1..=7, ()).context("compositor has no wl_seat")?;
        let screencopy: ZwlrScreencopyManagerV1 =
            globals.bind(&qh, 1..=3, ()).context("compositor has no zwlr_screencopy_manager_v1")?;
        let kbd_mgr = globals.bind::<ZwpVirtualKeyboardManagerV1, _, _>(&qh, 1..=1, ()).ok();
        let ptr_mgr = globals.bind::<ZwlrVirtualPointerManagerV1, _, _>(&qh, 1..=2, ()).ok();
        let mut state = State::default();
        queue.roundtrip(&mut state)?;
        Ok(Session {
            conn,
            queue,
            qh,
            state,
            shm,
            output,
            seat,
            screencopy,
            kbd_mgr,
            ptr_mgr,
            keyboard: None,
            pointer: None,
            shmbuf: None,
            mods: 0,
            t0: Instant::now(),
            last_timing: CaptureTiming::default(),
        })
    }

    /// Create the virtual keyboard AND pointer now and give the client time to adopt them.
    /// Each new device is a hot-plug for the client (Sober creates a new wl_pointer / Android
    /// InputDevice), and a seat with only a pointer gives the window no keyboard focus, so
    /// Sober ignores clicks. Call once at agent start and keep the Session alive.
    pub fn attach_devices(&mut self, settle: Duration) -> Result<()> {
        self.keyboard()?;
        self.pointer()?;
        self.conn.flush()?;
        self.queue.roundtrip(&mut self.state)?;
        std::thread::sleep(settle);
        Ok(())
    }

    /// One round trip to the compositor: flushes our requests, reads what it sent, and fails once
    /// the compositor is gone.
    pub fn roundtrip(&mut self) -> Result<()> {
        self.conn.flush()?;
        self.queue.roundtrip(&mut self.state)?;
        Ok(())
    }

    pub fn output_size(&self) -> Option<(i32, i32)> {
        self.state.output_size
    }

    pub fn screencopy_version(&self) -> u32 {
        self.screencopy.version()
    }

    /// Event timestamps in CLOCK_MONOTONIC milliseconds, like libinput, wlroots and wayvnc use.
    /// (Starting from 0 made Roblox ignore our pointer events: they looked older than the last
    /// events from other devices.)
    fn ms(&self) -> u32 {
        let ts = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
        (ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000) as u32
    }

    fn dispatch_until(&mut self, what: &str, timeout: Duration, done: impl Fn(&FrameState) -> bool) -> Result<()> {
        let deadline = Instant::now() + timeout;
        while !done(&self.state.frame) {
            if self.state.frame.failed {
                bail!("screencopy failed while waiting for {what}");
            }
            if Instant::now() > deadline {
                bail!("screencopy timed out waiting for {what}");
            }
            self.queue.blocking_dispatch(&mut self.state)?;
        }
        Ok(())
    }

    /// Capture the whole output (`None`) or a region `(x, y, w, h)` in output coordinates.
    pub fn capture(&mut self, region: Option<(i32, i32, i32, i32)>) -> Result<Frame> {
        let t_start = Instant::now();
        self.state.frame = FrameState::default();
        let frame = match region {
            Some((x, y, w, h)) => self.screencopy.capture_output_region(0, &self.output, x, y, w, h, &self.qh, ()),
            None => self.screencopy.capture_output(0, &self.output, &self.qh, ()),
        };
        let v3 = self.screencopy.version() >= 3;
        let r = self.dispatch_until("buffer description", Duration::from_secs(3), |f| f.format.is_some() && (!v3 || f.buffer_done));
        if let Err(e) = r {
            frame.destroy();
            return Err(e);
        }
        let (fmt, w, h, stride) = {
            let f = &self.state.frame;
            (f.format.unwrap(), f.width, f.height, f.stride)
        };
        let order = match fmt {
            wl_shm::Format::Xrgb8888 | wl_shm::Format::Argb8888 => Order::Bgrx,
            wl_shm::Format::Xbgr8888 | wl_shm::Format::Abgr8888 => Order::Rgbx,
            other => {
                frame.destroy();
                bail!("unsupported shm format {other:?}");
            }
        };
        self.ensure_buffer(fmt, w, h, stride)?;
        let t_neg = Instant::now();
        frame.copy(&self.shmbuf.as_ref().unwrap().buffer);
        let r = self.dispatch_until("ready", Duration::from_secs(3), |f| f.ready);
        frame.destroy();
        r?;
        let t_copy = Instant::now();
        let size = (stride * h) as usize;
        let mut data = vec![0u8; size];
        let fd = &self.shmbuf.as_ref().unwrap().fd;
        let mut got = 0;
        while got < size {
            let n = rustix::io::pread(fd, &mut data[got..], got as u64)?;
            if n == 0 {
                bail!("short read from the shm buffer");
            }
            got += n;
        }
        let t_read = Instant::now();
        self.last_timing = CaptureTiming { negotiate: t_neg - t_start, copy: t_copy - t_neg, read: t_read - t_copy };
        let (x0, y0) = region.map(|(x, y, _, _)| (x, y)).unwrap_or((0, 0));
        Ok(Frame { x0, y0, width: w, height: h, stride, order, y_invert: self.state.frame.y_invert, data })
    }

    fn ensure_buffer(&mut self, format: wl_shm::Format, width: u32, height: u32, stride: u32) -> Result<()> {
        if let Some(b) = &self.shmbuf {
            if b.format == format && b.width == width && b.height == height && b.stride == stride {
                return Ok(());
            }
        }
        if let Some(old) = self.shmbuf.take() {
            old.buffer.destroy();
            old.pool.destroy();
        }
        let size = stride as u64 * height as u64;
        let fd = memfd_create("bss-capture", MemfdFlags::CLOEXEC).context("memfd_create")?;
        ftruncate(&fd, size)?;
        let pool = self.shm.create_pool(fd.as_fd(), size as i32, &self.qh, ());
        let buffer = pool.create_buffer(0, width as i32, height as i32, stride as i32, format, &self.qh, ());
        self.shmbuf = Some(ShmBuf { fd, pool, buffer, format, width, height, stride });
        Ok(())
    }

    // ---------------------------------------------------------------- keyboard

    fn keyboard(&mut self) -> Result<&ZwpVirtualKeyboardV1> {
        if self.keyboard.is_none() {
            let mgr = self.kbd_mgr.as_ref().ok_or_else(|| anyhow!("compositor has no zwp_virtual_keyboard_manager_v1"))?;
            let kb = mgr.create_virtual_keyboard(&self.seat, &self.qh, ());
            let fd = memfd_create("bss-keymap", MemfdFlags::CLOEXEC)?;
            let mut bytes = KEYMAP.as_bytes().to_vec();
            bytes.push(0);
            let mut off = 0;
            while off < bytes.len() {
                off += rustix::io::write(&fd, &bytes[off..])?;
            }
            kb.keymap(wl_keyboard::KeymapFormat::XkbV1 as u32, fd.as_fd(), bytes.len() as u32);
            self.keyboard = Some(kb);
            self.conn.flush()?;
        }
        Ok(self.keyboard.as_ref().unwrap())
    }

    /// Press (`down = true`) or release an evdev keycode. Modifier keys also update the
    /// modifier state, so both "raw evdev" and "keymap" clients see a real Shift.
    pub fn key(&mut self, code: u32, down: bool) -> Result<()> {
        let t = self.ms();
        let mask = keys::modifier_mask(code);
        if let Some(m) = mask {
            if down {
                self.mods |= m;
            } else {
                self.mods &= !m;
            }
        }
        let mods = self.mods;
        let kb = self.keyboard()?;
        kb.key(t, code, if down { 1 } else { 0 });
        if mask.is_some() {
            kb.modifiers(mods, 0, 0, 0);
        }
        self.conn.flush()?;
        Ok(())
    }

    pub fn tap(&mut self, code: u32, hold: Duration) -> Result<()> {
        self.key(code, true)?;
        std::thread::sleep(hold);
        self.key(code, false)
    }

    /// Hold several keys together for `hold` (e.g. W+A to walk diagonally).
    pub fn hold(&mut self, codes: &[u32], hold: Duration) -> Result<()> {
        for &c in codes {
            self.key(c, true)?;
        }
        std::thread::sleep(hold);
        for &c in codes.iter().rev() {
            self.key(c, false)?;
        }
        Ok(())
    }

    // ---------------------------------------------------------------- pointer

    fn pointer(&mut self) -> Result<&ZwlrVirtualPointerV1> {
        if self.pointer.is_none() {
            let mgr = self.ptr_mgr.as_ref().ok_or_else(|| anyhow!("compositor has no zwlr_virtual_pointer_manager_v1"))?;
            // Bind the pointer to our output (v2), as wayvnc does; absolute coordinates are then output pixels.
            let p = if mgr.version() >= 2 {
                mgr.create_virtual_pointer_with_output(Some(&self.seat), Some(&self.output), &self.qh, ())
            } else {
                mgr.create_virtual_pointer(Some(&self.seat), &self.qh, ())
            };
            self.pointer = Some(p);
            self.conn.flush()?;
            // let the compositor add the device to the seat before the first event
            self.queue.roundtrip(&mut self.state)?;
        }
        Ok(self.pointer.as_ref().unwrap())
    }

    pub fn move_to(&mut self, x: u32, y: u32) -> Result<()> {
        let (w, h) = self.state.output_size.unwrap_or((1280, 720));
        let t = self.ms();
        let p = self.pointer()?;
        p.motion_absolute(t, x, y, w as u32, h as u32);
        p.frame();
        self.conn.flush()?;
        Ok(())
    }

    /// Relative motion: this is what Roblox's locked camera (shift-lock / right-drag) reads.
    pub fn move_by(&mut self, dx: f64, dy: f64) -> Result<()> {
        let t = self.ms();
        let p = self.pointer()?;
        p.motion(t, dx, dy);
        p.frame();
        self.conn.flush()?;
        Ok(())
    }

    /// `button` is an evdev code: 0x110 left, 0x111 right, 0x112 middle.
    pub fn button(&mut self, button: u32, down: bool) -> Result<()> {
        let t = self.ms();
        let p = self.pointer()?;
        p.button(t, button, if down { wl_pointer::ButtonState::Pressed } else { wl_pointer::ButtonState::Released });
        p.frame();
        self.conn.flush()?;
        Ok(())
    }

    pub fn click(&mut self, x: u32, y: u32) -> Result<()> {
        self.move_to(x, y)?;
        std::thread::sleep(Duration::from_millis(40));
        self.button(keys::BTN_LEFT, true)?;
        std::thread::sleep(Duration::from_millis(60));
        self.button(keys::BTN_LEFT, false)
    }

    /// Mouse wheel: positive = down / zoom out in Roblox, negative = up / zoom in.
    pub fn scroll(&mut self, clicks: i32) -> Result<()> {
        let t = self.ms();
        let p = self.pointer()?;
        if p.version() >= 2 {
            p.axis_source(wl_pointer::AxisSource::Wheel);
            p.axis_discrete(t, wl_pointer::Axis::VerticalScroll, 15.0 * clicks as f64, clicks);
        } else {
            p.axis(t, wl_pointer::Axis::VerticalScroll, 15.0 * clicks as f64);
        }
        p.frame();
        self.conn.flush()?;
        Ok(())
    }

    /// Release everything we might be holding (call on shutdown or before a pause).
    pub fn release_all(&mut self) -> Result<()> {
        for code in keys::MOVEMENT {
            if self.keyboard.is_some() {
                self.key(code, false)?;
            }
        }
        if self.pointer.is_some() {
            self.button(keys::BTN_LEFT, false)?;
            self.button(keys::BTN_RIGHT, false)?;
        }
        Ok(())
    }
}
