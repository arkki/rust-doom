//! The software renderer's framebuffer: the original engine's 320×200
//! 8-bit indexed surface (ADR 0001, decisions 2 and 7). No floating point;
//! no platform code — the platform layer converts and presents.

/// Width of the vanilla framebuffer.
pub const WIDTH: usize = 320;
/// Height of the vanilla framebuffer.
pub const HEIGHT: usize = 200;

/// One 256-entry palette: 768 bytes of RGB triples.
pub struct Palette {
    rgb: Vec<[u8; 3]>,
}

impl Palette {
    /// Parses one palette from exactly 768 bytes.
    pub fn from_bytes(data: &[u8]) -> Result<Palette, crate::PaletteError> {
        if data.len() < 768 {
            return Err(crate::PaletteError::TooShort);
        }
        let mut rgb = Vec::with_capacity(256);
        for triple in data[..768].as_chunks::<3>().0 {
            rgb.push(*triple);
        }
        Ok(Palette { rgb })
    }

    /// The RGB triple at this palette index.
    pub fn rgb(&self, index: u8) -> [u8; 3] {
        self.rgb[index as usize]
    }
}

/// The 320×200 indexed framebuffer with the column/span writers the
/// renderer and the 2D layer use.
#[derive(Clone)]
pub struct Frame {
    pixels: [u8; WIDTH * HEIGHT],
}

impl Default for Frame {
    fn default() -> Self {
        Frame::new()
    }
}

impl Frame {
    /// A black frame.
    pub fn new() -> Frame {
        Frame {
            pixels: [0; WIDTH * HEIGHT],
        }
    }

    pub fn width(&self) -> usize {
        WIDTH
    }

    pub fn height(&self) -> usize {
        HEIGHT
    }

    /// The palette index at (x, y).
    pub fn pixel(&self, x: usize, y: usize) -> u8 {
        self.pixels[y * WIDTH + x]
    }

    /// Fills the whole frame with one index.
    pub fn clear(&mut self, index: u8) {
        self.pixels.fill(index);
    }

    /// Writes a vertical run of pixels starting at row `y` (the renderer's
    /// column primitive; transparent bytes are skipped by the callers that
    /// need it).
    pub fn draw_column(&mut self, x: usize, y: usize, pixels: &[u8]) {
        if x >= WIDTH {
            return;
        }
        for (offset, &pixel) in pixels.iter().enumerate() {
            let row = y + offset;
            if row < HEIGHT {
                self.pixels[row * WIDTH + x] = pixel;
            }
        }
    }

    /// Writes a horizontal run on row `y` starting at column `x`.
    pub fn draw_span(&mut self, y: usize, x: usize, index: u8, len: usize) {
        let row = y * WIDTH;
        for offset in 0..len {
            if x + offset < WIDTH {
                self.pixels[row + x + offset] = index;
            }
        }
    }

    /// Converts the indexed frame to RGB using the given palette (24-bit;
    /// the platform layer adds alpha and scales).
    pub fn to_rgba(&self, palette: &Palette) -> Vec<u8> {
        let mut out = Vec::with_capacity(WIDTH * HEIGHT * 3);
        for &index in &self.pixels {
            let [r, g, b] = palette.rgb(index);
            out.push(r);
            out.push(g);
            out.push(b);
        }
        out
    }

    /// The raw indexed bytes (the golden frame format).
    pub fn bytes(&self) -> &[u8] {
        &self.pixels
    }
}
