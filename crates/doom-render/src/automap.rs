//! The automap slice: `AM_ClipMline`'s outcode clipping and
//! `AM_drawFline`'s Bresenham over a scale+centre transform of map space.

use crate::frame::{Frame, HEIGHT, WIDTH};

/// A map-space line in 16.16 fixed coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapLine {
    pub x1: i64,
    pub y1: i64,
    pub x2: i64,
    pub y2: i64,
    /// Two-sided linedef (draws the floor-change colour).
    pub two_sided: bool,
}

impl MapLine {
    pub fn new(x1: i64, y1: i64, x2: i64, y2: i64, two_sided: bool) -> MapLine {
        MapLine {
            x1,
            y1,
            x2,
            y2,
            two_sided,
        }
    }
}

/// The automap colour ids (the renderer resolves ids to palette indices
/// through the WAD palette, like the status bar skin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutomapColours {
    pub one_sided: u8,
    pub floor_change: u8,
    pub ceiling_change: u8,
}

impl AutomapColours {
    /// A greyscale test palette: distinct ids per class.
    pub fn greyscale() -> AutomapColours {
        AutomapColours {
            one_sided: 200,
            floor_change: 180,
            ceiling_change: 160,
        }
    }
}

/// The automap view: centre (map-space fixed), scale (screen px per
/// world unit).
pub struct Automap {
    centre_x: i64,
    centre_y: i64,
    scale: i64,
    colours: AutomapColours,
}

/// Outcode bits, the vanilla order (TOP=1, BOTTOM=2, LEFT=4, RIGHT=8).
const TOP: i32 = 1;
const BOTTOM: i32 = 2;
const LEFT: i32 = 4;
const RIGHT: i32 = 8;

impl Automap {
    pub fn new(centre_x: i64, centre_y: i64, scale: i64, colours: AutomapColours) -> Automap {
        Automap {
            centre_x,
            centre_y,
            scale,
            colours,
        }
    }

    /// Moves the view centre (map-space fixed).
    pub fn centre_on(&mut self, x: i64, y: i64) {
        self.centre_x = x;
        self.centre_y = y;
    }

    /// Draws every line with the class colour of a one-sided wall; lines
    /// that are two-sided draw `floor_change` (the vanilla
    /// `backsector->floorheight != frontsector->floorheight` case).
    pub fn draw_walls(&mut self, lines: &[MapLine], frame: &mut Frame) {
        for line in lines {
            let colour = if line.two_sided {
                self.colours.floor_change
            } else {
                self.colours.one_sided
            };
            self.draw_mline(line, colour, frame);
        }
    }

    /// Port of `AM_drawMline`: clip to the view, then rasterise.
    fn draw_mline(&self, line: &MapLine, colour: u8, frame: &mut Frame) {
        // Transform to screen space (fline coordinates).
        let ax = self.to_screen_x(line.x1);
        let ay = self.to_screen_y(line.y1);
        let bx = self.to_screen_x(line.x2);
        let by = self.to_screen_y(line.y2);
        let mut fl = FLine { ax, ay, bx, by };
        if clip_mline(&mut fl) {
            draw_fline(&mut fl, colour, frame);
        }
    }

    fn to_screen_x(&self, map_x: i64) -> i64 {
        (WIDTH as i64 / 2) + (((map_x - self.centre_x) * self.scale) >> 16)
    }

    fn to_screen_y(&self, map_y: i64) -> i64 {
        (HEIGHT as i64 / 2) - (((map_y - self.centre_y) * self.scale) >> 16)
    }
}

/// Screen-space line, port of `fline_t`.
struct FLine {
    ax: i64,
    ay: i64,
    bx: i64,
    by: i64,
}

/// Port of `AM_ClipMline`: Cohen–Sutherland against the framebuffer
/// bounds, intersecting against the map view first (the vanilla double
/// clip), then rasterising only when a segment survives.
fn clip_mline(fl: &mut FLine) -> bool {
    // Trivial reject against the map view (the vanilla m_y/m_y2/m_x/m_x2
    // checks; the whole-map view here accepts everything inside bounds).
    let mut outcode1 = 0;
    let mut outcode2 = 0;
    compute_outcode(fl.ax, fl.ay, &mut outcode1);
    compute_outcode(fl.bx, fl.by, &mut outcode2);
    if outcode1 & outcode2 != 0 {
        return false; // trivially outside
    }
    loop {
        if outcode1 | outcode2 == 0 {
            return true; // both endpoints inside
        }
        let outside = if outcode1 != 0 { outcode1 } else { outcode2 };
        let dx = fl.bx - fl.ax;
        let dy = fl.by - fl.ay;
        let tmp_x;
        let tmp_y;
        if outside & TOP != 0 {
            tmp_x = fl.ax + (dx * (0 - fl.ay)) / dy;
            tmp_y = 0;
        } else if outside & BOTTOM != 0 {
            tmp_x = fl.ax + (dx * (HEIGHT as i64 - 1 - fl.ay)) / dy;
            tmp_y = HEIGHT as i64 - 1;
        } else if outside & RIGHT != 0 {
            tmp_y = fl.ay + (dy * (WIDTH as i64 - 1 - fl.ax)) / dx;
            tmp_x = WIDTH as i64 - 1;
        } else {
            tmp_y = fl.ay + (dy * (0 - fl.ax)) / dx;
            tmp_x = 0;
        }
        if outside == outcode1 {
            fl.ax = tmp_x;
            fl.ay = tmp_y;
            compute_outcode(fl.ax, fl.ay, &mut outcode1);
        } else {
            fl.bx = tmp_x;
            fl.by = tmp_y;
            compute_outcode(fl.bx, fl.by, &mut outcode2);
        }
        if outcode1 & outcode2 != 0 {
            return false; // trivially outside
        }
    }
}

fn compute_outcode(x: i64, y: i64, outcode: &mut i32) {
    *outcode = 0;
    if y < 0 {
        *outcode |= TOP;
    } else if y >= HEIGHT as i64 {
        *outcode |= BOTTOM;
    }
    if x < 0 {
        *outcode |= LEFT;
    } else if x >= WIDTH as i64 {
        *outcode |= RIGHT;
    }
}

/// Port of `AM_drawFline`: Bresenham with the framebuffer bounds guard.
fn draw_fline(fl: &mut FLine, colour: u8, frame: &mut Frame) {
    let dx = fl.bx - fl.ax;
    let dy = fl.by - fl.ay;
    let sx = if dx < 0 { -1 } else { 1 };
    let sy = if dy < 0 { -1 } else { 1 };
    let dx = dx.abs();
    let dy = dy.abs();
    let (mut x, mut y) = (fl.ax, fl.ay);
    let (ax, ay) = if dx > dy { (dx, dy) } else { (dy, dx) };
    let mut d = 2 * ay - ax;
    for _ in 0..=ax {
        if x >= 0 && x < WIDTH as i64 && y >= 0 && y < HEIGHT as i64 {
            frame.draw_span(y as usize, x as usize, colour, 1);
        }
        if d <= 0 {
            if dx > dy {
                x += sx;
            } else {
                y += sy;
            }
            d += 2 * ay;
        } else {
            if dx > dy {
                x += sx;
                y += sy;
            } else {
                y += sy;
            }
            d += 2 * (ay - ax);
        }
    }
}
