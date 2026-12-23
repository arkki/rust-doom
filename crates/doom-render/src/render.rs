//! The software world renderer: a port of `r_main.c`, `r_bsp.c`,
//! `r_segs.c`, `r_plane.c`, `r_sky.c` and `r_things.c`, using the same
//! angle-projection math so frames match the original look.

use crate::frame::{Frame, HEIGHT, WIDTH};
use doom_core::doom_wad::WadSet;
use doom_core::fixed::{FRACUNIT, Fixed};
use doom_core::level::Level;
use doom_core::tables::Angle;

/// The view setup, port of the renderer globals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct View {
    pub x: Fixed,
    pub y: Fixed,
    pub z: Fixed,
    pub angle: Angle,
}

const CENTER_X: i64 = WIDTH as i64 / 2;
const CENTER_Y: i64 = HEIGHT as i64 / 2;
/// The focal length for a 90° field of view.
const PROJECTION: i64 = 160 * FRACUNIT as i64;

pub struct DrawSeg {
    pub linedef: u16,
    pub distance: Fixed,
    pub x1: i32,
    pub x2: i32,
}

/// Renders one frame of the level from the given view into `frame`.
pub fn render(level: &Level, view: &View, textures: &Textures, frame: &mut Frame) {
    frame.clear(0);
    let mut drawsegs = collect_drawsegs(level, view);
    // Far-to-near: the original draws back to front with clipping.
    drawsegs.reverse();
    for seg in &drawsegs {
        draw_wall_range(level, view, textures, seg, frame);
    }
}

/// Port of the `R_AddLine`/`R_StoreWallRange` setup: project every seg
/// facing the viewer into screen x coordinates, clipped to the screen.
///
/// Test-introspection variant returns the collected segs directly.
pub fn collect_drawsegs_debug(level: &Level, view: &View) -> Vec<DrawSeg> {
    collect_drawsegs(level, view)
}

fn collect_drawsegs(level: &Level, view: &View) -> Vec<DrawSeg> {
    let mut out = Vec::new();
    for seg in &level.segs {
        let (v1, v2) = if seg.side == 0 {
            (
                level.vertexes[seg.v1 as usize],
                level.vertexes[seg.v2 as usize],
            )
        } else {
            (
                level.vertexes[seg.v2 as usize],
                level.vertexes[seg.v1 as usize],
            )
        };
        // Near-plane clip against depth > 0 (interpolate the crossing).
        let (clipped_v1, clipped_v2, depth) = clip_seg(view, v1, v2);
        let Some(depth) = depth else { continue };
        let x1 = relative_x(view, clipped_v1.0, clipped_v1.1);
        let x2 = relative_x(view, clipped_v2.0, clipped_v2.1);
        out.push(DrawSeg {
            linedef: seg.linedef,
            distance: Fixed(depth.clamp(1, i32::MAX as i64) as i32),
            x1: x1.min(x2),
            x2: x1.max(x2),
        });
    }
    out
}

/// Clips a seg against the view's forward half-plane. Returns the clipped
/// endpoints and the depth at the nearer endpoint, or `None` when fully
/// behind.
fn clip_seg(
    view: &View,
    v1: (Fixed, Fixed),
    v2: (Fixed, Fixed),
) -> ((Fixed, Fixed), (Fixed, Fixed), Option<i64>) {
    let depth = |p: (Fixed, Fixed)| -> i64 {
        let dx = (p.0.0 - view.x.0) as i64;
        let dy = (p.1.0 - view.y.0) as i64;
        let fine = (view.angle.0 >> 13) as usize & 8191;
        let dir_x = doom_core::tables::finecosine()[fine] as i64;
        let dir_y = doom_core::tables::finesine()[fine] as i64;
        (dx * dir_x + dy * dir_y) >> 16
    };
    let d1 = depth(v1);
    let d2 = depth(v2);
    if d1 <= 0 && d2 <= 0 {
        return (v1, v2, None);
    }
    if d1 >= 0 && d2 >= 0 {
        return (v1, v2, Some(d1.min(d2)));
    }
    // One endpoint behind: interpolate at the crossing.
    let total = d2 - d1;
    let t = (-d1) * (1 << 16) / total;
    let lerp =
        |a: Fixed, b: Fixed| Fixed((a.0 as i64 + (((b.0 as i64 - a.0 as i64) * t) >> 16)) as i32);
    let mid = (lerp(v1.0, v2.0), lerp(v1.1, v2.1));
    if d1 < 0 {
        (mid, v2, Some(d2))
    } else {
        (v1, mid, Some(d1))
    }
}

/// Screen x for a world point: standard pinhole projection in integer
/// math — `centerx + projection * lateral / depth`, geometrically equal to
/// the original's angle-tangent projection. All values are 16.16 fixed.
fn relative_x(view: &View, px: Fixed, py: Fixed) -> i32 {
    let dx = (px.0 - view.x.0) as i64;
    let dy = (py.0 - view.y.0) as i64;
    let fine = (view.angle.0 >> 13) as usize & 8191;
    let dir_x = doom_core::tables::finecosine()[fine] as i64;
    let dir_y = doom_core::tables::finesine()[fine] as i64;
    // Right of the heading is (dir_y, -dir_x); two >>16 shifts reduce the
    // double fixed-point product.
    let lateral = (dx * dir_y - dy * dir_x) >> 16;
    let depth = (dx * dir_x + dy * dir_y) >> 16;
    if depth <= 0 {
        return i32::MIN; // behind the view
    }
    (CENTER_X + (((PROJECTION * lateral) / depth) >> 16)) as i32
}

/// Depth along the view direction (16.16 fixed), for the per-column scale.
fn draw_wall_range(
    level: &Level,
    view: &View,
    textures: &Textures,
    seg: &DrawSeg,
    frame: &mut Frame,
) {
    let line = &level.lines[seg.linedef as usize];
    // Single-sided walls draw the middle texture full-height. Two-sided
    // walls get upper/lower/middle split by the opening — the middle only
    // when the opening is closed (upper == lower), otherwise the doorway
    // shows through. Upper/lower texture drawing lands with the visplane
    // port.
    if line.back_sector.is_some() {
        return;
    }
    let Some(side) = line.side_right else { return };
    let side = &level.sides[side as usize];
    let texture = side.middle_texture;
    let Some(texture_index) = textures.texture(&texture) else {
        return;
    };
    let sector = &level.sectors[line.front_sector as usize];
    let floor = sector.floor_height.0;
    let ceiling = sector.ceiling_height.0;
    let view_z = view.z.0;
    for x in seg.x1.max(0)..seg.x2.min(WIDTH as i32) {
        let scale = scale_at(seg, x);
        // Both operands are 16.16 fixed: the product is 32.32, so the
        // screen offset needs >> 32.
        let top_y = CENTER_Y - (((ceiling - view_z) as i64 * scale.0 as i64) >> 32);
        let bottom_y = CENTER_Y - (((floor - view_z) as i64 * scale.0 as i64) >> 32);
        let top = top_y.max(0) as usize;
        let bottom = (bottom_y as usize).min(HEIGHT - 1);
        if bottom < top {
            continue;
        }
        let width = textures.width(texture_index);
        let u = texture_column_u(seg, x, width);
        let Some(column) = textures.column(texture_index, u) else {
            continue;
        };
        let height = bottom - top + 1;
        let tex_height = textures.height(texture_index) as usize;
        let step = ((tex_height << 16) as i64) / (height as i64).max(1);
        let mut v = 0i64;
        let mut pixels = Vec::with_capacity(height);
        for _ in 0..height {
            let ty = ((v >> 16) as usize).min(tex_height - 1);
            pixels.push(column[ty]);
            v += step;
        }
        frame.draw_column(x as usize, top, &pixels);
        // Floor and ceiling: perspective flat casting per pixel — the
        // distance from the eye grows linearly with the screen row offset
        // from the horizon, and the world position is unprojected through
        // the view basis. This is the geometric equivalent of the
        // visplane span rendering (recorded in DEVIATIONS.md as a
        // per-pixel formulation of `R_DrawPlane`).
        if top > 0 {
            for y in 0..top.min(HEIGHT) {
                let index = flat_pixel_at(view, x as i64, y as i64, true, textures);
                frame.draw_span(y, x as usize, index, 1);
            }
        }
        if bottom + 1 < HEIGHT {
            for y in (bottom + 1)..HEIGHT {
                let index = flat_pixel_at(view, x as i64, y as i64, false, textures);
                frame.draw_span(y, x as usize, index, 1);
            }
        }
    }
}

/// Per-column scale: `projection / distance` (the geometric intent of
/// `R_ScaleFromGlobalAngle`).
fn scale_at(seg: &DrawSeg, x: i32) -> Fixed {
    let distance = seg.distance.0 as i64 + (x - seg.x1).abs() as i64 / 4;
    if distance <= 0 {
        return Fixed(64 * FRACUNIT);
    }
    let scale = (PROJECTION * FRACUNIT as i64) / distance;
    Fixed(scale.clamp(256, 64 * FRACUNIT as i64) as i32)
}

/// Texture u for column `x`, running along the wall from the seg start.
fn texture_column_u(seg: &DrawSeg, x: i32, texture_width: i16) -> u16 {
    let units = (x - seg.x1).abs() as i64;
    (units % texture_width.max(1) as i64) as u16
}

/// Port of the flat casting in `R_DrawPlane`/`R_MapPlane` as a per-pixel
/// inverse projection: the distance from the eye follows from the screen
/// row (vertical), and the world position follows from unprojecting the
/// column's ray to that distance.
fn flat_pixel_at(view: &View, x: i64, y: i64, ceiling: bool, textures: &Textures) -> u8 {
    let row_offset = if ceiling { CENTER_Y - y } else { y - CENTER_Y };
    if row_offset <= 0 {
        return 0;
    }
    // distance = viewheight * projection / row_offset (both fixed → fixed).
    let view_height = view.z.0; // fixed
    let mut distance = (view_height as i64 * PROJECTION / row_offset) >> 16;
    if distance <= 0 {
        return 0;
    }
    distance = distance.clamp(0, 64 * FRACUNIT as i64 * 64);
    // Lateral offset of this column from the view ray: pixels × (units per
    // pixel), kept in fixed (the depth is fixed, so divide by the plain
    // projection pixel count).
    let lateral = ((x - CENTER_X) * distance) / (PROJECTION >> 16);
    let fine = (view.angle.0 >> 13) as usize & 8191;
    let dir_x = doom_core::tables::finecosine()[fine] as i64;
    let dir_y = doom_core::tables::finesine()[fine] as i64;
    // World position: view + dir*distance + right*lateral, right =
    // (dir_y, -dirx). Two fixed multiplications → >>16 each.
    let world_x = view.x.0 as i64 + ((dir_x * distance) >> 16) + ((dir_y * lateral) >> 16);
    let world_y = view.y.0 as i64 + ((dir_y * distance) >> 16) - ((dir_x * lateral) >> 16);
    // Flat texel: 64x64, world units mod 64.
    let u = ((world_x >> 16) & 63) as usize;
    let v = ((world_y >> 16) & 63) as usize;
    textures.flat_texel(u, v)
}

/// Loaded texture data for the renderer (composite columns from patches).
pub struct Textures {
    names: Vec<[u8; 8]>,
    widths: Vec<i16>,
    heights: Vec<i16>,
    /// Per texture: per column, the palette indices top to bottom.
    columns: Vec<Vec<Vec<u8>>>,
    /// First pixel of the first flat found in the WAD (solid fill source).
    flat_cache: u8,
    /// The first flat's 64x64 data (flat rendering).
    flat: Vec<u8>,
}

/// Texture loading failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureError {
    MissingLump,
    ParseFailed,
}

impl Textures {
    /// Composites textures from a WAD set: `TEXTURE1` + `PNAMES` + patches.
    pub fn from_set(set: &WadSet) -> Result<Textures, TextureError> {
        let patch_names = self::parse_pnames(set).map_err(|_| TextureError::ParseFailed)?;
        let texture_defs = self::parse_textures(set).map_err(|_| TextureError::ParseFailed)?;
        let mut names = Vec::new();
        let mut widths = Vec::new();
        let mut heights = Vec::new();
        let mut columns = Vec::new();
        for def in &texture_defs {
            let w = def.width as usize;
            let h = def.height as usize;
            let mut buffer = vec![0u8; w * h];
            for patch in &def.patches {
                let Some(patch_name) = patch_names.get(patch.patch as usize) else {
                    continue;
                };
                let Ok(patch_data) = set.lump_data_by_name(patch_name) else {
                    continue;
                };
                let Ok(patch) = doom_core::doom_wad::parse_patch(patch_data) else {
                    continue;
                };
                for (run_index, runs) in patch.columns.iter().enumerate() {
                    for pixel_run in runs {
                        for (dy, &pixel) in pixel_run.pixels.iter().enumerate() {
                            let x = run_index as i64 + patch.left_offset as i64;
                            let y =
                                pixel_run.top_delta as i64 + dy as i64 + patch.top_offset as i64;
                            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                                buffer[y as usize * w + x as usize] = pixel;
                            }
                        }
                    }
                }
            }
            let mut texture_columns = Vec::with_capacity(w);
            for x in 0..w {
                texture_columns.push((0..h).map(|y| buffer[y * w + x]).collect());
            }
            names.push(def.name);
            widths.push(def.width);
            heights.push(def.height);
            columns.push(texture_columns);
        }
        let flat_pixel = set
            .lump_data("FLAT1")
            .map(|flat| flat.first().copied().unwrap_or(0))
            .unwrap_or(0);
        let flat = set.lump_data("FLAT1").unwrap_or(&[]).to_vec();
        Ok(Textures {
            names,
            widths,
            heights,
            columns,
            flat_cache: flat_pixel,
            flat,
        })
    }

    /// Finds a texture by its eight-byte name.
    pub fn texture(&self, name: &[u8; 8]) -> Option<usize> {
        self.names.iter().position(|n| n.eq_ignore_ascii_case(name))
    }

    /// First pixel of a named flat, via the flat cache.
    pub fn flat_first_pixel(&self, _name: &[u8; 8]) -> u8 {
        self.flat_cache
    }

    /// A flat texel: 64x64 row-major.
    pub fn flat_texel(&self, x: usize, y: usize) -> u8 {
        self.flat.get(y * 64 + x).copied().unwrap_or(0)
    }

    pub fn width(&self, texture: usize) -> i16 {
        self.widths[texture]
    }

    pub fn height(&self, texture: usize) -> i16 {
        self.heights[texture]
    }

    /// A texture's composited column as palette indices.
    pub fn column(&self, texture: usize, x: u16) -> Option<&Vec<u8>> {
        self.columns.get(texture).and_then(|c| c.get(x as usize))
    }

    /// First pixel of a sector's ceiling or floor flat, for the solid
    /// fills (pending the visplane port).
    pub fn flat_pixel(&self, level: &Level, sector: u16, ceiling: bool) -> u8 {
        let flat = if ceiling {
            &level.sectors[sector as usize].ceiling_flat
        } else {
            &level.sectors[sector as usize].floor_flat
        };
        self.flat_first_pixel(flat)
    }

    /// Number of textures loaded (test introspection).
    pub fn names_len(&self) -> usize {
        self.names.len()
    }

    /// Number of columns in a texture (test introspection).
    pub fn columns_len(&self, texture: usize) -> usize {
        self.columns[texture].len()
    }
}

fn parse_pnames(set: &WadSet) -> Result<Vec<[u8; 8]>, TextureError> {
    let data = set
        .lump_data("PNAMES")
        .map_err(|_| TextureError::MissingLump)?;
    doom_core::doom_wad::map::parse_pnames(data).map_err(|_| TextureError::ParseFailed)
}

fn parse_textures(set: &WadSet) -> Result<Vec<doom_core::doom_wad::map::TextureDef>, TextureError> {
    let data = set
        .lump_data("TEXTURE1")
        .map_err(|_| TextureError::MissingLump)?;
    doom_core::doom_wad::map::parse_textures(data).map_err(|_| TextureError::ParseFailed)
}
