//! Fixture WAD generator: writes the small test WADs under `assets/tests/`
//! (ADR 0001, decision 14). Run from the workspace root:
//!
//! ```text
//! cargo run -p doom-wad --bin make-fixtures
//! ```
//!
//! All geometry is hand-built here; no id-Software content is used or
//! produced. Maps ship prebuilt BSP nodes (ADR 0001, decision 6); the
//! fixture node trees are simple enough to state by hand, and the
//! `fixtures` test validates their consistency.

use doom_wad::WadWriter;

// ---------------------------------------------------------------- helpers

type V = (i16, i16);

const STARTAN: [u8; 8] = *b"STARTAN\0";
const NO_TEXTURE: [u8; 8] = [0; 8];

struct LineSpec {
    v1: V,
    v2: V,
    /// Sector index on the right of v1->v2, if the line has a right side.
    right: Option<u16>,
    /// Sector index on the left of v1->v2, if the line has a left side.
    left: Option<u16>,
    special: u16,
    tag: u16,
}

struct SectorSpec {
    floor: i16,
    ceiling: i16,
    light: i16,
    special: u16,
    tag: u16,
}

struct ThingSpec {
    x: i16,
    y: i16,
    angle: u16,
    thing_type: u16,
}

/// One seg: on `line`, facing `side` (0 = right, 1 = left), with explicit
/// endpoints (v2->v1 when side 1). Full-line segs pass the line's own
/// endpoints.
#[derive(Clone)]
struct SegSpec {
    line: usize,
    side: u16,
    v1: V,
    v2: V,
}

struct MapSpec {
    things: Vec<ThingSpec>,
    lines: Vec<LineSpec>,
    sectors: Vec<SectorSpec>,
    /// Subsectors in index order; each holds its segs.
    ssectors: Vec<Vec<SegSpec>>,
    /// Node records, deepest first; the last one is the root.
    nodes: Vec<NodeSpec>,
}

struct NodeSpec {
    x: i16,
    y: i16,
    delta_x: i16,
    delta_y: i16,
    right_bbox: [i16; 4],
    left_bbox: [i16; 4],
    right_child: u16,
    left_child: u16,
}

/// Binary angle for an axis-aligned direction (0x10000 = full turn).
fn angle_of(dx: i16, dy: i16) -> u16 {
    match (dx, dy) {
        (0, d) if d > 0 => 0x4000,
        (d, _) if d < 0 => 0x8000,
        (_, d) if d < 0 => 0xC000,
        _ => 0x0000,
    }
}

type Sidedef = (i16, i16, [u8; 8], [u8; 8], [u8; 8], u16);

fn build_map(spec: &MapSpec) -> Vec<(&'static str, Vec<u8>)> {
    // Linedefs and sidedefs (sidedefs created per side, in order).
    let mut linedefs = Vec::new();
    let mut sidedefs: Vec<Sidedef> = Vec::new();
    for line in &spec.lines {
        let right = line.right.map(|sector| {
            sidedefs.push((0, 0, NO_TEXTURE, NO_TEXTURE, STARTAN, sector));
            (sidedefs.len() - 1) as u16
        });
        let left = line.left.map(|sector| {
            sidedefs.push((0, 0, NO_TEXTURE, NO_TEXTURE, STARTAN, sector));
            (sidedefs.len() - 1) as u16
        });
        let two_sided: u16 = if left.is_some() { 0x4 } else { 0x1 };
        linedefs.push((
            line.v1,
            line.v2,
            two_sided,
            line.special,
            line.tag,
            right,
            left,
        ));
    }

    // Vertexes, deduplicated in first-seen order.
    let mut vertexes: Vec<V> = Vec::new();
    let mut vertex_of = |v: V, seen: &mut Vec<V>| -> u16 {
        if let Some(index) = seen.iter().position(|&s| s == v) {
            index as u16
        } else {
            seen.push(v);
            (seen.len() - 1) as u16
        }
    };
    let _ = &mut vertex_of;
    for line in &spec.lines {
        let mut seen = std::mem::take(&mut vertexes);
        vertex_of(line.v1, &mut seen);
        vertex_of(line.v2, &mut seen);
        vertexes = seen;
    }
    for thing in &spec.things {
        let mut seen = std::mem::take(&mut vertexes);
        vertex_of((thing.x, thing.y), &mut seen);
        vertexes = seen;
    }
    // Things don't need vertices; drop the ones added above by rebuilding
    // from lines only.
    let mut vertexes: Vec<V> = Vec::new();
    for line in &spec.lines {
        for v in [line.v1, line.v2] {
            if !vertexes.contains(&v) {
                vertexes.push(v);
            }
        }
    }
    for seg_group in &spec.ssectors {
        for seg in seg_group {
            for v in [seg.v1, seg.v2] {
                if !vertexes.contains(&v) {
                    vertexes.push(v);
                }
            }
        }
    }

    // Segs and subsectors.
    let mut segs: Vec<[u16; 6]> = Vec::new();
    let mut ssectors: Vec<(u16, u16)> = Vec::new();
    for group in &spec.ssectors {
        ssectors.push((group.len() as u16, segs.len() as u16));
        for seg in group {
            let line = &spec.lines[seg.line];
            let _ = line;
            let dx = seg.v2.0 - seg.v1.0;
            let dy = seg.v2.1 - seg.v1.1;
            let angle = angle_of(dx, dy);
            let v1 = vertexes.iter().position(|&v| v == seg.v1).expect("seg v1");
            let v2 = vertexes.iter().position(|&v| v == seg.v2).expect("seg v2");
            segs.push([v1 as u16, v2 as u16, angle, seg.line as u16, seg.side, 0]);
        }
    }

    // Sectors.
    type SectorRec = (i16, i16, [u8; 8], [u8; 8], i16, u16, u16);
    let sectors: Vec<SectorRec> = spec
        .sectors
        .iter()
        .map(|s| {
            (
                s.floor,
                s.ceiling,
                *b"FLAT1\0\0\0",
                *b"FLAT1\0\0\0",
                s.light,
                s.special,
                s.tag,
            )
        })
        .collect();

    // REJECT: ceil(sectors^2 / 8) zero bytes, the vanilla formula.
    let n = sectors.len();
    let reject = vec![0u8; (n * n).div_ceil(8)];

    // BLOCKMAP: 128x128 blocks covering all linedef bounding boxes.
    let min_x = linedefs.iter().map(|l| l.0.0.min(l.1.0)).min().unwrap_or(0);
    let max_x = linedefs.iter().map(|l| l.0.0.max(l.1.0)).max().unwrap_or(0);
    let min_y = linedefs.iter().map(|l| l.0.1.min(l.1.1)).min().unwrap_or(0);
    let max_y = linedefs.iter().map(|l| l.0.1.max(l.1.1)).max().unwrap_or(0);
    let origin_x = (min_x / 128) * 128 - 128;
    let origin_y = (min_y / 128) * 128 - 128;
    let columns = ((max_x - origin_x) / 128 + 1) as u16;
    let rows = ((max_y - origin_y) / 128 + 1) as u16;
    let mut blockmap = Vec::new();
    blockmap.extend_from_slice(&origin_x.to_le_bytes());
    blockmap.extend_from_slice(&origin_y.to_le_bytes());
    blockmap.extend_from_slice(&columns.to_le_bytes());
    blockmap.extend_from_slice(&rows.to_le_bytes());
    let mut offsets = vec![0u16; columns as usize * rows as usize];
    let mut lists: Vec<Vec<u16>> = vec![Vec::new(); offsets.len()];
    for (line_index, line) in linedefs.iter().enumerate() {
        let x0 = line.0.0.min(line.1.0);
        let x1 = line.0.0.max(line.1.0);
        let y0 = line.0.1.min(line.1.1);
        let y1 = line.0.1.max(line.1.1);
        for row in 0..rows {
            for column in 0..columns {
                let bx0 = origin_x + column as i16 * 128;
                let by0 = origin_y + row as i16 * 128;
                let intersects = x0 < bx0 + 128 && x1 >= bx0 && y0 < by0 + 128 && y1 >= by0;
                if intersects {
                    let index = row as usize * columns as usize + column as usize;
                    lists[index].push(line_index as u16);
                }
            }
        }
    }
    // Vanilla P_LoadBlockMap semantics: offsets count 2-byte words
    // from the start of the offsets table.
    let mut pos = (8 + offsets.len() * 2) as usize;
    for (index, list) in lists.iter().enumerate() {
        offsets[index] = (pos / 2) as u16;
        pos += (list.len() + 1) * 2;
    }
    for offset in &offsets {
        blockmap.extend_from_slice(&offset.to_le_bytes());
    }
    for list in &lists {
        for line in list {
            blockmap.extend_from_slice(&line.to_le_bytes());
        }
        blockmap.extend_from_slice(&0xFFFFu16.to_le_bytes());
    }

    // Serialise.
    let mut things = Vec::new();
    for t in &spec.things {
        things.extend_from_slice(&t.x.to_le_bytes());
        things.extend_from_slice(&t.y.to_le_bytes());
        things.extend_from_slice(&t.angle.to_le_bytes());
        things.extend_from_slice(&t.thing_type.to_le_bytes());
        things.extend_from_slice(&7u16.to_le_bytes()); // skills 1-3
    }
    let mut linedef_bytes = Vec::new();
    for (v1, v2, flags, special, tag, right, left) in &linedefs {
        linedef_bytes.extend_from_slice(&index_of(&vertexes, *v1).to_le_bytes());
        linedef_bytes.extend_from_slice(&index_of(&vertexes, *v2).to_le_bytes());
        linedef_bytes.extend_from_slice(&flags.to_le_bytes());
        linedef_bytes.extend_from_slice(&special.to_le_bytes());
        linedef_bytes.extend_from_slice(&tag.to_le_bytes());
        linedef_bytes.extend_from_slice(&right.unwrap_or(0xFFFF).to_le_bytes());
        linedef_bytes.extend_from_slice(&left.unwrap_or(0xFFFF).to_le_bytes());
    }
    let mut sidedef_bytes = Vec::new();
    for (x, y, upper, lower, middle, sector) in &sidedefs {
        sidedef_bytes.extend_from_slice(&x.to_le_bytes());
        sidedef_bytes.extend_from_slice(&y.to_le_bytes());
        sidedef_bytes.extend_from_slice(upper);
        sidedef_bytes.extend_from_slice(lower);
        sidedef_bytes.extend_from_slice(middle);
        sidedef_bytes.extend_from_slice(&sector.to_le_bytes());
    }
    let mut vertex_bytes = Vec::new();
    for &(x, y) in &vertexes {
        vertex_bytes.extend_from_slice(&x.to_le_bytes());
        vertex_bytes.extend_from_slice(&y.to_le_bytes());
    }
    let mut seg_bytes = Vec::new();
    for seg in &segs {
        let fields: [u16; 6] = *seg;
        for field in fields {
            seg_bytes.extend_from_slice(&field.to_le_bytes());
        }
    }
    let mut ssector_bytes = Vec::new();
    for (count, first) in &ssectors {
        ssector_bytes.extend_from_slice(&count.to_le_bytes());
        ssector_bytes.extend_from_slice(&first.to_le_bytes());
    }
    let mut node_bytes = Vec::new();
    for node in &spec.nodes {
        node_bytes.extend_from_slice(&node.x.to_le_bytes());
        node_bytes.extend_from_slice(&node.y.to_le_bytes());
        node_bytes.extend_from_slice(&node.delta_x.to_le_bytes());
        node_bytes.extend_from_slice(&node.delta_y.to_le_bytes());
        for v in node.right_bbox {
            node_bytes.extend_from_slice(&v.to_le_bytes());
        }
        for v in node.left_bbox {
            node_bytes.extend_from_slice(&v.to_le_bytes());
        }
        node_bytes.extend_from_slice(&node.right_child.to_le_bytes());
        node_bytes.extend_from_slice(&node.left_child.to_le_bytes());
    }
    let mut sector_bytes = Vec::new();
    for sector in &sectors {
        sector_bytes.extend_from_slice(&sector.0.to_le_bytes());
        sector_bytes.extend_from_slice(&sector.1.to_le_bytes());
        sector_bytes.extend_from_slice(&sector.2);
        sector_bytes.extend_from_slice(&sector.3);
        sector_bytes.extend_from_slice(&sector.4.to_le_bytes());
        sector_bytes.extend_from_slice(&sector.5.to_le_bytes());
        sector_bytes.extend_from_slice(&sector.6.to_le_bytes());
    }

    let mut lumps: Vec<(&'static str, Vec<u8>)> = vec![
        ("MAP01", Vec::new()),
        ("THINGS", things),
        ("LINEDEFS", linedef_bytes),
        ("SIDEDEFS", sidedef_bytes),
        ("VERTEXES", vertex_bytes),
        ("SEGS", seg_bytes),
        ("SSECTORS", ssector_bytes),
        ("NODES", node_bytes),
        ("SECTORS", sector_bytes),
        ("REJECT", reject),
        ("BLOCKMAP", blockmap),
    ];
    lumps.extend(resources());
    lumps
}

fn index_of(vertexes: &[V], v: V) -> u16 {
    vertexes
        .iter()
        .position(|&s| s == v)
        .expect("vertex in list") as u16
}

/// Shared resource lumps: palette, colormap, texture directory and one flat.
fn resources() -> Vec<(&'static str, Vec<u8>)> {
    let mut playpal = Vec::with_capacity(14 * 768);
    for _ in 0..14 {
        for i in 0..256u16 {
            let value = (i / 4) as u8;
            playpal.extend_from_slice(&[value, value, value]);
        }
    }
    let mut colormap = Vec::with_capacity(34 * 256);
    for _ in 0..34 {
        colormap.extend((0..256u16).map(|i| i as u8));
    }
    let mut pnames = 1u32.to_le_bytes().to_vec();
    pnames.extend_from_slice(b"PATCH1\0\0");
    let mut texture1 = 1u32.to_le_bytes().to_vec();
    texture1.extend_from_slice(&8i32.to_le_bytes()); // def starts after table
    texture1.extend_from_slice(b"STARTAN\0");
    texture1.extend_from_slice(&0i32.to_le_bytes()); // masked
    texture1.extend_from_slice(&64i16.to_le_bytes());
    texture1.extend_from_slice(&128i16.to_le_bytes());
    texture1.extend_from_slice(&0i16.to_le_bytes()); // columndirectory
    texture1.extend_from_slice(&1i16.to_le_bytes()); // one patch
    texture1.extend_from_slice(&0i16.to_le_bytes()); // origin x
    texture1.extend_from_slice(&0i16.to_le_bytes()); // origin y
    texture1.extend_from_slice(&0u16.to_le_bytes()); // patch index
    texture1.extend_from_slice(&0u16.to_le_bytes()); // stepdir
    texture1.extend_from_slice(&0u16.to_le_bytes()); // colormap
    let flat1 = (0..4096u32).map(|i| (i / 64) as u8).collect();
    // PATCH1: a 64x128 patch with a simple column pattern, referenced by
    // PNAMES[0] and composited into STARTAN.
    let mut patch1 = Vec::new();
    patch1.extend_from_slice(&64i16.to_le_bytes());
    patch1.extend_from_slice(&128i16.to_le_bytes());
    patch1.extend_from_slice(&0i16.to_le_bytes());
    patch1.extend_from_slice(&0i16.to_le_bytes());
    let table_end = 8 + 64 * 4;
    for column in 0..64i32 {
        patch1.extend_from_slice(&(table_end + column * 131).to_le_bytes());
    }
    for column in 0..64i32 {
        // One full run: topdelta 0, length 128, then terminator.
        patch1.push(0u8);
        patch1.push(128u8);
        let base = (column * 4) as u8;
        for row in 0..128u8 {
            patch1.push(base.wrapping_add(row / 2));
        }
        patch1.push(0xFF);
    }
    vec![
        ("PLAYPAL", playpal),
        ("COLORMAP", colormap),
        ("PNAMES", pnames),
        ("TEXTURE1", texture1),
        ("PATCH1", patch1),
        ("F_START", Vec::new()),
        ("FLAT1", flat1),
        ("F_END", Vec::new()),
    ]
}

fn write_fixture(name: &str, lumps: Vec<(&'static str, Vec<u8>)>) {
    let mut writer = WadWriter::iwad();
    for (lump_name, data) in lumps {
        writer = writer.add_lump(lump_name, &data);
    }
    let bytes = writer.finish();
    let out_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tests");
    std::fs::create_dir_all(out_dir).expect("assets/tests");
    let path = format!("{out_dir}/{name}");
    std::fs::write(&path, bytes).unwrap_or_else(|e| panic!("writing {path}: {e}"));
    println!("wrote {path}");
}

// ------------------------------------------------------------- the fixtures

fn one_room() -> MapSpec {
    // Rectangle x 0..256, y 0..128, split by a two-sided interior line at
    // x=128 so the BSP has two real subsectors.
    let lines = vec![
        LineSpec {
            v1: (0, 0),
            v2: (0, 128),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (256, 128),
            v2: (256, 0),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (256, 0),
            v2: (0, 0),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (0, 128),
            v2: (256, 128),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (128, 0),
            v2: (128, 128),
            right: Some(0),
            left: Some(0),
            special: 0,
            tag: 0,
        },
    ];
    MapSpec {
        things: vec![ThingSpec {
            x: 64,
            y: 64,
            angle: 0,
            thing_type: 1,
        }],
        lines,
        sectors: vec![SectorSpec {
            floor: 0,
            ceiling: 128,
            light: 160,
            special: 0,
            tag: 0,
        }],
        ssectors: vec![
            vec![
                SegSpec {
                    line: 0,
                    side: 0,
                    v1: (0, 0),
                    v2: (0, 128),
                },
                SegSpec {
                    line: 2,
                    side: 0,
                    v1: (128, 0),
                    v2: (0, 0),
                },
                SegSpec {
                    line: 3,
                    side: 0,
                    v1: (0, 128),
                    v2: (128, 128),
                },
                SegSpec {
                    line: 4,
                    side: 1,
                    v1: (128, 128),
                    v2: (128, 0),
                },
            ],
            vec![
                SegSpec {
                    line: 1,
                    side: 0,
                    v1: (256, 128),
                    v2: (256, 0),
                },
                SegSpec {
                    line: 2,
                    side: 0,
                    v1: (256, 0),
                    v2: (128, 0),
                },
                SegSpec {
                    line: 3,
                    side: 0,
                    v1: (128, 128),
                    v2: (256, 128),
                },
                SegSpec {
                    line: 4,
                    side: 0,
                    v1: (128, 0),
                    v2: (128, 128),
                },
            ],
        ],
        nodes: vec![NodeSpec {
            x: 128,
            y: 0,
            delta_x: 0,
            delta_y: 128,
            right_bbox: [128, 0, 128, 256],
            left_bbox: [128, 0, 0, 128],
            right_child: 0x8001,
            left_child: 0x8000,
        }],
    }
}

fn door() -> MapSpec {
    // Rooms A (x<112) and B (x>144) with a door sector D (x 112..144,
    // y 48..80) through the wall; line 8 is the manual-door trigger. The
    // doorway is 32 units wide so the player box (radius 16) fits.
    let lines = vec![
        LineSpec {
            v1: (0, 0),
            v2: (0, 128),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (112, 0),
            v2: (0, 0),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (0, 128),
            v2: (112, 128),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (256, 0),
            v2: (144, 0),
            right: Some(2),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (144, 128),
            v2: (256, 128),
            right: Some(2),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (256, 128),
            v2: (256, 0),
            right: Some(2),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (144, 44),
            v2: (112, 44),
            right: Some(1),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (112, 84),
            v2: (144, 84),
            right: Some(1),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (112, 44),
            v2: (112, 84),
            right: Some(1),
            left: Some(0),
            special: 1,
            tag: 0,
        },
        LineSpec {
            v1: (144, 44),
            v2: (144, 84),
            right: Some(2),
            left: Some(1),
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (112, 44),
            v2: (112, 0),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (112, 128),
            v2: (112, 84),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (144, 44),
            v2: (144, 0),
            right: Some(2),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (144, 84),
            v2: (144, 128),
            right: Some(2),
            left: None,
            special: 0,
            tag: 0,
        },
    ];
    MapSpec {
        things: vec![ThingSpec {
            x: 48,
            y: 64,
            angle: 0,
            thing_type: 1,
        }],
        lines,
        sectors: vec![
            SectorSpec {
                floor: 0,
                ceiling: 128,
                light: 160,
                special: 0,
                tag: 0,
            },
            SectorSpec {
                floor: 0,
                ceiling: 0,
                light: 160,
                special: 0,
                tag: 0,
            },
            SectorSpec {
                floor: 0,
                ceiling: 128,
                light: 160,
                special: 0,
                tag: 0,
            },
        ],
        ssectors: vec![
            vec![
                SegSpec {
                    line: 0,
                    side: 0,
                    v1: (0, 0),
                    v2: (0, 128),
                },
                SegSpec {
                    line: 1,
                    side: 0,
                    v1: (112, 0),
                    v2: (0, 0),
                },
                SegSpec {
                    line: 2,
                    side: 0,
                    v1: (0, 128),
                    v2: (112, 128),
                },
                SegSpec {
                    line: 10,
                    side: 0,
                    v1: (112, 48),
                    v2: (112, 0),
                },
                SegSpec {
                    line: 11,
                    side: 0,
                    v1: (112, 128),
                    v2: (112, 80),
                },
                SegSpec {
                    line: 8,
                    side: 1,
                    v1: (112, 80),
                    v2: (112, 48),
                },
            ],
            vec![
                SegSpec {
                    line: 6,
                    side: 0,
                    v1: (144, 48),
                    v2: (112, 48),
                },
                SegSpec {
                    line: 7,
                    side: 0,
                    v1: (112, 80),
                    v2: (144, 80),
                },
                SegSpec {
                    line: 8,
                    side: 0,
                    v1: (112, 48),
                    v2: (112, 80),
                },
                SegSpec {
                    line: 9,
                    side: 1,
                    v1: (144, 80),
                    v2: (144, 48),
                },
            ],
            vec![
                SegSpec {
                    line: 3,
                    side: 0,
                    v1: (256, 0),
                    v2: (144, 0),
                },
                SegSpec {
                    line: 4,
                    side: 0,
                    v1: (144, 128),
                    v2: (256, 128),
                },
                SegSpec {
                    line: 5,
                    side: 0,
                    v1: (256, 128),
                    v2: (256, 0),
                },
                SegSpec {
                    line: 12,
                    side: 0,
                    v1: (144, 48),
                    v2: (144, 0),
                },
                SegSpec {
                    line: 13,
                    side: 0,
                    v1: (144, 80),
                    v2: (144, 128),
                },
                SegSpec {
                    line: 9,
                    side: 0,
                    v1: (144, 48),
                    v2: (144, 80),
                },
            ],
        ],
        nodes: vec![
            NodeSpec {
                x: 112,
                y: 0,
                delta_x: 0,
                delta_y: 128,
                right_bbox: [72, 56, 112, 144],
                left_bbox: [128, 0, 0, 112],
                right_child: 0x8001,
                left_child: 0x8000,
            },
            NodeSpec {
                x: 144,
                y: 0,
                delta_x: 0,
                delta_y: 128,
                right_bbox: [128, 0, 144, 256],
                left_bbox: [128, 0, 0, 144],
                right_child: 0x8002,
                left_child: 0x0000,
            },
        ],
    }
}

fn lift() -> MapSpec {
    // One room with a lift pit (sector 1, tag 1) at x 96..160, y 48..80;
    // its west edge carries the SR lift special 62.
    let lines = vec![
        LineSpec {
            v1: (0, 0),
            v2: (0, 128),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (128, 0),
            v2: (0, 0),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (0, 128),
            v2: (128, 128),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (256, 128),
            v2: (256, 0),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (256, 0),
            v2: (128, 0),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (128, 128),
            v2: (256, 128),
            right: Some(0),
            left: None,
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (128, 0),
            v2: (128, 128),
            right: Some(0),
            left: Some(0),
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (96, 48),
            v2: (96, 80),
            right: Some(1),
            left: Some(0),
            special: 62,
            tag: 1,
        },
        LineSpec {
            v1: (160, 48),
            v2: (160, 80),
            right: Some(0),
            left: Some(1),
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (96, 48),
            v2: (160, 48),
            right: Some(0),
            left: Some(1),
            special: 0,
            tag: 0,
        },
        LineSpec {
            v1: (96, 80),
            v2: (160, 80),
            right: Some(0),
            left: Some(1),
            special: 0,
            tag: 0,
        },
    ];
    MapSpec {
        things: vec![ThingSpec {
            x: 48,
            y: 64,
            angle: 0,
            thing_type: 1,
        }],
        lines,
        sectors: vec![
            SectorSpec {
                floor: 0,
                ceiling: 128,
                light: 160,
                special: 0,
                tag: 0,
            },
            SectorSpec {
                floor: 64,
                ceiling: 128,
                light: 160,
                special: 0,
                tag: 1,
            },
        ],
        ssectors: vec![
            vec![
                SegSpec {
                    line: 0,
                    side: 0,
                    v1: (0, 0),
                    v2: (0, 128),
                },
                SegSpec {
                    line: 1,
                    side: 0,
                    v1: (128, 0),
                    v2: (0, 0),
                },
                SegSpec {
                    line: 2,
                    side: 0,
                    v1: (0, 128),
                    v2: (128, 128),
                },
                SegSpec {
                    line: 6,
                    side: 1,
                    v1: (128, 128),
                    v2: (128, 0),
                },
                SegSpec {
                    line: 7,
                    side: 0,
                    v1: (96, 48),
                    v2: (96, 80),
                },
            ],
            vec![
                SegSpec {
                    line: 3,
                    side: 0,
                    v1: (256, 128),
                    v2: (256, 0),
                },
                SegSpec {
                    line: 4,
                    side: 0,
                    v1: (256, 0),
                    v2: (128, 0),
                },
                SegSpec {
                    line: 5,
                    side: 0,
                    v1: (128, 128),
                    v2: (256, 128),
                },
                SegSpec {
                    line: 6,
                    side: 0,
                    v1: (128, 0),
                    v2: (128, 128),
                },
                SegSpec {
                    line: 8,
                    side: 0,
                    v1: (160, 48),
                    v2: (160, 80),
                },
                SegSpec {
                    line: 9,
                    side: 0,
                    v1: (96, 48),
                    v2: (160, 48),
                },
                SegSpec {
                    line: 10,
                    side: 0,
                    v1: (96, 80),
                    v2: (160, 80),
                },
            ],
        ],
        nodes: vec![NodeSpec {
            x: 128,
            y: 0,
            delta_x: 0,
            delta_y: 128,
            right_bbox: [128, 0, 128, 256],
            left_bbox: [128, 0, 0, 128],
            right_child: 0x8001,
            left_child: 0x8000,
        }],
    }
}

fn teleport() -> MapSpec {
    // One room; an interior teleporter line (special 39) at x=64 with a
    // destination thing east of it.
    let mut spec = one_room();
    spec.lines.push(LineSpec {
        v1: (64, 32),
        v2: (64, 96),
        right: Some(0),
        left: Some(0),
        special: 39,
        tag: 0,
    });
    spec.things.push(ThingSpec {
        x: 192,
        y: 64,
        angle: 0,
        thing_type: 14,
    });
    spec.things[0].x = 32; // start west of the teleporter line
    let mut left = spec.ssectors[0].clone();
    left.push(SegSpec {
        line: 5,
        side: 0,
        v1: (64, 32),
        v2: (64, 96),
    });
    left.push(SegSpec {
        line: 5,
        side: 1,
        v1: (64, 96),
        v2: (64, 32),
    });
    spec.ssectors[0] = left;
    spec
}

fn switch() -> MapSpec {
    // One room whose east wall is an S1 exit line (special 11).
    let mut spec = one_room();
    spec.lines[1].special = 11;
    spec
}

fn main() {
    write_fixture("empty.wad", vec![]);
    write_fixture("one-room.wad", build_map(&one_room()));
    write_fixture("door.wad", build_map(&door()));
    write_fixture("lift.wad", build_map(&lift()));
    write_fixture("teleport.wad", build_map(&teleport()));
    write_fixture("switch.wad", build_map(&switch()));

    // texture-override-pwad.wad: a PWAD redefining TEXTURE1.
    let mut texture1 = 1u32.to_le_bytes().to_vec();
    texture1.extend_from_slice(&8i32.to_le_bytes());
    texture1.extend_from_slice(b"WALLPW\0\0");
    texture1.extend_from_slice(&0i32.to_le_bytes());
    texture1.extend_from_slice(&64i16.to_le_bytes());
    texture1.extend_from_slice(&64i16.to_le_bytes());
    texture1.extend_from_slice(&0i16.to_le_bytes());
    texture1.extend_from_slice(&1i16.to_le_bytes());
    for field in [0i16, 0i16] {
        texture1.extend_from_slice(&field.to_le_bytes());
    }
    for field in [0u16, 0u16, 0u16] {
        texture1.extend_from_slice(&field.to_le_bytes());
    }
    write_fixture("texture-override-pwad.wad", vec![("TEXTURE1", texture1)]);

    // malformed-lump.wad: a valid one-room WAD whose THINGS directory entry
    // claims far more data than the file holds.
    let mut bytes = WadWriter::iwad()
        .add_lump("MAP01", &[])
        .add_lump("THINGS", &[])
        .finish();
    let tableofs = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let things_size = tableofs + 16 + 4; // entry 1 (THINGS), size field
    bytes[things_size..things_size + 4].copy_from_slice(&0xFFFFu32.to_le_bytes());
    let out_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tests");
    std::fs::create_dir_all(out_dir).expect("assets/tests");
    let path = format!("{out_dir}/malformed-lump.wad");
    std::fs::write(&path, bytes).expect("write malformed-lump.wad");
    println!("wrote {path}");
}
