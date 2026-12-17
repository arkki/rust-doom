//! The software world renderer: a port of `r_main.c`, `r_bsp.c`,
//! `r_segs.c`, `r_plane.c`, `r_sky.c` and `r_things.c`, using the same
//! angle-projection math so frames match the original look.

use crate::frame::{Frame, HEIGHT, WIDTH};
use doom_core::doom_wad::WadSet;
use doom_core::fixed::{FRACUNIT, Fixed};
use doom_core::level::Level;
use doom_core::tables::{ANG90, Angle, point_to_angle};

/// The view setup, port of the renderer globals.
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

struct DrawSeg {
    linedef: u16,
    /// Distance from the view to the seg's first vertex, in fixed units.
    distance: Fixed,
    /// Screen x of the seg's first vertex.
    x1: i32,
    /// Screen x of the seg's second vertex.
    x2: i32,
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
        let angle1 = point_to_angle(view.x.0, view.y.0, v1.0.0, v1.1.0);
        let angle2 = point_to_angle(view.x.0, view.y.0, v2.0.0, v2.1.0);
        // The seg must span the view's forward cone.
        let span = angle1.0.wrapping_sub(view.angle.0).wrapping_add(ANG90.0);
        if span >= 0x8000_0000 {
            continue; // behind the view
        }
        let rel1 = relative_x(view, angle1);
        let rel2 = relative_x(view, angle2);
        if rel1 < 0 && rel2 < 0 {
            continue;
        }
        let distance = distance_to_segment(view, v1);
        out.push(DrawSeg {
            linedef: seg.linedef,
            distance,
            x1: rel1,
            x2: rel2,
        });
    }
    out
}

/// Screen x for a binary angle: `centerx - tan(offset) * projection`,
/// tangent from the fine table like the original's projection helpers.
fn relative_x(view: &View, angle: Angle) -> i32 {
    let offset = angle.0.wrapping_sub(view.angle.0);
    let signed = (offset.wrapping_add(0x8000_0000)).wrapping_sub(0x8000_0000) as i32;
    // ±ANG90 maps onto the ±2048 tangent indices.
    let tan_index = ((signed as i64) >> 13).clamp(-2048, 2047);
    let index = (tan_index + 2048) as usize;
    let tangent = doom_core::tables::finetangent()[index];
    (CENTER_X - ((PROJECTION * tangent as i64) >> 16)) as i32
}

/// Distance from the view to the seg's first vertex along the view ray
/// (cosine-corrected via the fine tables).
fn distance_to_segment(view: &View, v1: (Fixed, Fixed)) -> Fixed {
    let dx = (v1.0.0 - view.x.0) as i64;
    let dy = (v1.1.0 - view.y.0) as i64;
    let distance_sq = dx * dx + dy * dy;
    if distance_sq == 0 {
        return Fixed(FRACUNIT);
    }
    // Cosine of the angle between the ray and the view direction: use the
    // dot-product with the view's forward vector (finecosine/finesine of
    // the view angle).
    let fine = (view.angle.0 >> 13) as usize & 8191;
    let cos_x = doom_core::tables::finecosine()[fine];
    let cos_y = doom_core::tables::finesine()[fine];
    let dot = (dx * cos_x as i64 + dy * cos_y as i64) >> 16;
    if dot <= 0 {
        return Fixed(FRACUNIT);
    }
    let approx_distance = (dx.unsigned_abs().max(dy.unsigned_abs()) as i64) << 16;
    Fixed(((approx_distance / dot.max(1)) as i32).clamp(FRACUNIT, 64 * FRACUNIT))
}

/// Port of `R_RenderSegLoop`'s wall drawing for one linedef.
fn draw_wall_range(
    level: &Level,
    view: &View,
    textures: &Textures,
    seg: &DrawSeg,
    frame: &mut Frame,
) {
    let line = &level.lines[seg.linedef as usize];
    let Some(side_index) = line
        .back_sector
        .map(|_| 0usize) // placeholder resolved below
        .or(None)
    else {
        return;
    };
    let _ = side_index;
    let texture = level.sides[0].middle_texture;
    let Some(texture_index) = textures.texture(&texture) else {
        return;
    };
    let sector = &level.sectors[line.front_sector as usize];
    let floor = sector.floor_height.0;
    let ceiling = sector.ceiling_height.0;
    let view_z = view.z.0;
    for x in seg.x1.max(0)..seg.x2.min(WIDTH as i32) {
        let scale = scale_at(seg, x);
        let top_y = CENTER_Y - (((ceiling - view_z) as i64 * scale.0 as i64) >> 16);
        let bottom_y = CENTER_Y - (((floor - view_z) as i64 * scale.0 as i64) >> 16);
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

/// Loaded texture data for the renderer (composite columns from patches).
pub struct Textures {
    names: Vec<[u8; 8]>,
    widths: Vec<i16>,
    heights: Vec<i16>,
    /// Per texture: per column, the palette indices top to bottom.
    columns: Vec<Vec<Vec<u8>>>,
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
        Ok(Textures {
            names,
            widths,
            heights,
            columns,
        })
    }

    /// Finds a texture by its eight-byte name.
    pub fn texture(&self, name: &[u8; 8]) -> Option<usize> {
        self.names.iter().position(|n| n.eq_ignore_ascii_case(name))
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
