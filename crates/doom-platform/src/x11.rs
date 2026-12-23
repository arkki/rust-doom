//! A pure-stdlib X11 backend speaking the X11 core wire protocol
//! directly over a Unix socket: no Xlib, no third-party crates, no
//! unsafe. It presents the 320×200 indexed framebuffer through a
//! depth-24 window with integer scaling, and translates X keycodes
//! (evdev-based, keycode = evdev + 8 on modern servers) into the
//! engine-neutral `Event`s.
//!
//! Byte-level pieces are pure functions and unit-tested; the socket
//! path (`connect`) is exercised manually on a machine with an X
//! server.

use doom_core::input::Event;
use doom_core::keys;
use doom_render::frame::WIDTH;
use doom_render::{Frame, Palette};
use std::fmt;

/// Handshake/connection failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum X11Error {
    /// `DISPLAY` is not set or unparseable.
    NoDisplay,
    /// The socket could not be connected.
    ConnectFailed(String),
    /// The server refused the connection.
    Refused(String),
    /// The reply was malformed.
    Malformed,
    /// The server's wire format is not little-endian-friendly.
    UnsupportedByteOrder,
}

impl fmt::Display for X11Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            X11Error::NoDisplay => write!(f, "DISPLAY is not set"),
            X11Error::ConnectFailed(reason) => {
                write!(f, "connecting to the X server failed: {reason}")
            }
            X11Error::Refused(reason) => {
                write!(f, "the X server refused the connection: {reason}")
            }
            X11Error::Malformed => write!(f, "malformed X server reply"),
            X11Error::UnsupportedByteOrder => {
                write!(f, "the X server's byte order is not supported")
            }
        }
    }
}

impl std::error::Error for X11Error {}

/// The connection setup packet: byte order 'l' (little-endian),
/// protocol 11.0, no authentication.
pub fn connect_packet() -> [u8; 12] {
    let mut packet = [0u8; 12];
    packet[0] = b'l';
    packet[2..4].copy_from_slice(&11u16.to_le_bytes());
    packet[4..6].copy_from_slice(&0u16.to_le_bytes());
    packet
}

/// The essentials parsed from a successful handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handshake {
    pub root_window: u32,
    pub root_visual: u32,
    pub screen_width: u16,
    pub screen_height: u16,
    /// Maximum request length in 4-byte units.
    pub max_request: u16,
}

/// Parses a handshake reply. `data` begins at the success byte.
pub fn parse_handshake(data: &[u8]) -> Result<Handshake, X11Error> {
    match data[0] {
        0 => {
            // Failed: 8 bytes fixed header then the reason string.
            if data.len() < 8 {
                return Err(X11Error::Malformed);
            }
            let reason_len = data[6] as usize;
            if data.len() < 8 + reason_len {
                return Err(X11Error::Malformed);
            }
            let reason = String::from_utf8_lossy(&data[8..8 + reason_len]).into_owned();
            Err(X11Error::Refused(reason))
        }
        1 => {
            if data.len() < 40 {
                return Err(X11Error::Malformed);
            }
            let vendor_len = u16::from_le_bytes([data[24], data[25]]) as usize;
            let max_request = u16::from_le_bytes([data[26], data[27]]);
            let num_screens = data[28] as usize;
            let num_formats = data[29] as usize;
            let mut offset = 40 + ((vendor_len + 3) & !3);
            // Formats: 8 bytes each.
            offset += num_formats * 8;
            // First screen: 40 bytes.
            if num_screens < 1 || data.len() < offset + 40 {
                return Err(X11Error::Malformed);
            }
            let screen = &data[offset..offset + 40];
            let root_window = u32::from_le_bytes(screen[0..4].try_into().unwrap());
            let screen_width = u16::from_le_bytes(screen[20..22].try_into().unwrap());
            let screen_height = u16::from_le_bytes(screen[22..24].try_into().unwrap());
            let root_visual = u32::from_le_bytes(screen[32..36].try_into().unwrap());
            Ok(Handshake {
                root_window,
                root_visual,
                screen_width,
                screen_height,
                max_request,
            })
        }
        _ => Err(X11Error::Malformed),
    }
}

/// Builds a CreateWindow request (opcode 1) for a 24-bit visual with
/// key/exposure event masks.
pub fn create_window_packet(
    window: u32,
    parent: u32,
    visual: u32,
    width: u16,
    height: u16,
) -> Vec<u8> {
    let mut request = Vec::new();
    request.push(1); // opcode
    request.push(24); // depth
    request.extend_from_slice(&7u16.to_le_bytes()); // request length in words
    request.extend_from_slice(&window.to_le_bytes());
    request.extend_from_slice(&parent.to_le_bytes());
    request.extend_from_slice(&0i16.to_le_bytes()); // x
    request.extend_from_slice(&0i16.to_le_bytes()); // y
    request.extend_from_slice(&width.to_le_bytes());
    request.extend_from_slice(&height.to_le_bytes());
    request.extend_from_slice(&0u16.to_le_bytes()); // border width
    request.extend_from_slice(&2u16.to_le_bytes()); // value mask: class
    request.extend_from_slice(&visual.to_le_bytes());
    request.extend_from_slice(&1u32.to_le_bytes()); // class: InputOutput
    request
}

/// Builds a MapWindow request (opcode 8).
pub fn map_window_packet(window: u32) -> Vec<u8> {
    let mut request = Vec::new();
    request.push(8);
    request.push(0);
    request.extend_from_slice(&2u16.to_le_bytes()); // request length
    request.extend_from_slice(&window.to_le_bytes());
    request
}

/// Builds a ChangeProperty request (opcode 18) storing a UTF-8 window
/// title (WM_NAME as STRING).
pub fn set_title_packet(window: u32, title: &str) -> Vec<u8> {
    let mut request = Vec::new();
    request.push(18);
    request.push(0); // replace
    let words = (12 + title.len()).div_ceil(4);
    request.extend_from_slice(&(words as u16).to_le_bytes());
    request.extend_from_slice(&window.to_le_bytes());
    request.extend_from_slice(&0x17u32.to_le_bytes()); // WM_NAME atom
    request.extend_from_slice(&0x1Fu32.to_le_bytes()); // STRING atom
    request.extend_from_slice(&8u32.to_le_bytes()); // 8-bit format
    request.extend_from_slice(&(title.len() as u32).to_le_bytes());
    request.extend_from_slice(title.as_bytes());
    while request.len() % 4 != 0 {
        request.push(0);
    }
    request
}

/// Builds a PutImage request (opcode 72, ZPixmap, depth 24) carrying
/// exactly `w * h * 4` bytes (the caller bands the frame).
pub fn put_image_packet(drawable: u32, x: u16, y: u16, w: u16, h: u16, data: &[u8]) -> Vec<u8> {
    assert_eq!(data.len(), w as usize * h as usize * 4);
    let mut request = Vec::new();
    request.push(72);
    request.push(2); // ZPixmap
    let words = (8 + data.len()).div_ceil(4);
    request.extend_from_slice(&(words as u16).to_le_bytes());
    request.extend_from_slice(&drawable.to_le_bytes());
    request.extend_from_slice(&0u32.to_le_bytes()); // gc
    request.extend_from_slice(&x.to_le_bytes());
    request.extend_from_slice(&y.to_le_bytes());
    request.extend_from_slice(&w.to_le_bytes());
    request.extend_from_slice(&h.to_le_bytes());
    request.extend_from_slice(&0i16.to_le_bytes()); // dst x
    request.extend_from_slice(&0i16.to_le_bytes()); // dst y
    request.push(24); // depth
    request.push(0); // left pad
    request.extend_from_slice(data);
    while request.len() % 4 != 0 {
        request.push(0);
    }
    request
}

/// Splits a `width × height` frame into (y, height) bands whose pixel
/// payloads fit `max_payload` bytes (32-bit pixels).
pub fn image_bands(width: usize, height: usize, max_payload: usize) -> Vec<(usize, usize)> {
    let rows_that_fit = (max_payload / (width * 4)).max(1);
    let mut bands = Vec::new();
    let mut y = 0;
    while y < height {
        let h = rows_that_fit.min(height - y);
        bands.push((y, h));
        y += h;
    }
    bands
}

/// Maps an X keycode (evdev code + 8 on modern servers) to a DOOM key.
pub fn keycode_to_key(keycode: u8) -> Option<u32> {
    let evdev = keycode.wrapping_sub(8);
    Some(match evdev {
        1 => keys::KEY_ESCAPE,
        9 => b'8' as u32,
        15 => keys::KEY_TAB,
        14 => keys::KEY_BACKSPACE,
        28 => keys::KEY_ENTER,
        57 => 32,
        103 => keys::KEY_UPARROW,
        105 => keys::KEY_LEFTARROW,
        106 => keys::KEY_RIGHTARROW,
        108 => keys::KEY_DOWNARROW,
        29 => keys::KEY_RCTRL,
        97 => keys::KEY_RCTRL,
        56 => keys::KEY_RALT,
        100 => keys::KEY_RALT,
        16 => b'q' as u32,
        17 => b'w' as u32,
        18 => b'e' as u32,
        19 => b'r' as u32,
        20 => b't' as u32,
        21 => b'y' as u32,
        22 => b'u' as u32,
        23 => b'i' as u32,
        24 => b'o' as u32,
        25 => b'p' as u32,
        30 => b'a' as u32,
        31 => b's' as u32,
        32 => b'd' as u32,
        33 => b'f' as u32,
        34 => b'g' as u32,
        35 => b'h' as u32,
        36 => b'j' as u32,
        37 => b'k' as u32,
        38 => b'l' as u32,
        44 => b'z' as u32,
        45 => b'x' as u32,
        46 => b'c' as u32,
        47 => b'v' as u32,
        48 => b'b' as u32,
        49 => b'n' as u32,
        50 => b'm' as u32,
        2 => b'1' as u32,
        3 => b'2' as u32,
        4 => b'3' as u32,
        5 => b'4' as u32,
        6 => b'5' as u32,
        7 => b'6' as u32,
        8 => b'7' as u32,
        10 => b'9' as u32,
        11 => b'0' as u32,
        _ => return None,
    })
}

/// The X11 video backend.
pub struct X11Backend {
    stream: std::os::unix::net::UnixStream,
    window: u32,
    width: u16,
    height: u16,
    max_request: usize,
}

impl X11Backend {
    /// Connects to the server named by `DISPLAY` over the Unix socket,
    /// creates and maps the window.
    pub fn connect(width: u16, height: u16, title: &str) -> Result<X11Backend, X11Error> {
        let display = std::env::var("DISPLAY").map_err(|_| X11Error::NoDisplay)?;
        let screen = display
            .strip_prefix(':')
            .and_then(|rest| rest.split('.').next().and_then(|n| n.parse::<u8>().ok()))
            .ok_or(X11Error::NoDisplay)?;
        let path = format!("/tmp/.X11-unix/X{screen}");
        let mut stream = std::os::unix::net::UnixStream::connect(&path)
            .map_err(|e| X11Error::ConnectFailed(e.to_string()))?;
        use std::io::Write;
        stream
            .write_all(&connect_packet())
            .map_err(|e| X11Error::ConnectFailed(e.to_string()))?;
        // The failed variant has an 8-byte header; success is 32.
        let mut head = [0u8; 8];
        read_exact(&mut stream, &mut head)?;
        if head[0] == 0 {
            let reason_len = head[6] as usize;
            let mut reason = vec![0u8; reason_len];
            read_exact(&mut stream, &mut reason)?;
            return Err(X11Error::Refused(
                String::from_utf8_lossy(&reason).into_owned(),
            ));
        }
        // Success: the fixed block is 40 bytes in total (8 + 32).
        let mut rest32 = [0u8; 32];
        read_exact(&mut stream, &mut rest32)?;
        let header: Vec<u8> = head.iter().chain(rest32.iter()).copied().collect();
        let vendor_len = u16::from_le_bytes([header[16], header[17]]) as usize;
        let num_formats = header[25] as usize;
        let mut additional = vec![0u8; ((vendor_len + 3) & !3) + num_formats * 8 + 40];
        read_exact(&mut stream, &mut additional)?;
        let data = header
            .iter()
            .copied()
            .chain(additional.iter().copied())
            .collect::<Vec<u8>>();
        let handshake = parse_handshake(&data)?;
        let max_request = handshake.max_request as usize * 4;
        let window = 0x400_0001;
        let window_packet = create_window_packet(
            window,
            handshake.root_window,
            handshake.root_visual,
            width,
            height,
        );
        let map = map_window_packet(window);
        let title_packet = set_title_packet(window, title);
        stream
            .write_all(&window_packet)
            .and_then(|_| stream.write_all(&map))
            .and_then(|_| stream.write_all(&title_packet))
            .map_err(|e| X11Error::ConnectFailed(e.to_string()))?;
        Ok(X11Backend {
            stream,
            window,
            width,
            height,
            max_request,
        })
    }

    /// Presents the frame: indexed → RGB32 with the palette, nearest-
    /// neighbour integer scaling, banded PutImage requests.
    pub fn present(&mut self, frame: &Frame, palette: &Palette, scale: u32) {
        use std::io::Write;
        let out_w = self.width as usize;
        let out_h = self.height as usize;
        let src_w = WIDTH;
        let mut pixels = Vec::with_capacity(out_w * out_h * 4);
        for out_y in 0..out_h {
            let src_y = out_y.min(src_w * scale as usize) / scale as usize;
            for out_x in 0..out_w {
                let src_x = (out_x / scale as usize).min(WIDTH - 1);
                let index = frame.pixel(src_x, src_y);
                let [r, g, b] = palette.rgb(index);
                pixels.extend_from_slice(&[r, g, b, 0]);
            }
        }
        for (y, h) in image_bands(out_w, out_h, self.max_request) {
            let start = y * out_w * 4;
            let band = &pixels[start..start + h * out_w * 4];
            let request = put_image_packet(self.window, 0, y as u16, out_w as u16, h as u16, band);
            let _ = self.stream.write_all(&request);
        }
        let _ = self.stream.flush();
    }

    /// Drains the event stream into engine-neutral `Event`s.
    pub fn poll(&mut self) -> Vec<Event> {
        use std::io::Read;
        let mut events = Vec::new();
        loop {
            // Peek without blocking: 32-byte event granularity.
            let mut header = [0u8; 32];
            match self.stream.read(&mut header) {
                Ok(0) => break,
                Ok(32) => {
                    let event = header[0];
                    let keycode = header[8];
                    match event {
                        2 => {
                            if let Some(key) = keycode_to_key(keycode) {
                                events.push(Event::KeyDown { key, ascii: None });
                            }
                        }
                        3 => {
                            if let Some(key) = keycode_to_key(keycode) {
                                events.push(Event::KeyUp { key });
                            }
                        }
                        _ => {}
                    }
                }
                Ok(_) => break,
                Err(_) => break,
            }
        }
        events
    }
}

fn read_exact(stream: &mut std::os::unix::net::UnixStream, buf: &mut [u8]) -> Result<(), X11Error> {
    use std::io::Read;
    stream.read_exact(buf).map_err(|_| X11Error::Malformed)
}

/// The video side of the platform trait (ADR 0001, decision 7): the
/// backend presents frames and translates device input into `Event`s.
pub trait VideoBackend {
    /// Presents one frame with the given palette and integer scale.
    fn present(&mut self, frame: &Frame, palette: &Palette, scale: u32);
    /// Drains device input.
    fn poll(&mut self) -> Vec<Event>;
}

impl VideoBackend for X11Backend {
    fn present(&mut self, frame: &Frame, palette: &Palette, scale: u32) {
        X11Backend::present(self, frame, palette, scale);
    }

    fn poll(&mut self) -> Vec<Event> {
        X11Backend::poll(self)
    }
}
