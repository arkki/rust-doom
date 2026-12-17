//! Converts a committed .frame golden file to PPM for visual review.
use doom_render::Palette;
fn main() {
    let frame = std::fs::read("crates/doom-render/tests/golden/one-room.frame").unwrap();
    let set_bytes = std::fs::read("assets/tests/one-room.wad").unwrap();
    let iwad = doom_core::doom_wad::WadArchive::from_bytes(&set_bytes).unwrap();
    let set = doom_core::doom_wad::WadSet::from_archives(vec![iwad]).unwrap();
    let palette = Palette::from_bytes(set.lump_data("PLAYPAL").unwrap()).unwrap();
    let mut ppm = b"P6\n320 200\n255\n".to_vec();
    for &index in &frame {
        let [r, g, b] = palette.rgb(index);
        ppm.push(r);
        ppm.push(g);
        ppm.push(b);
    }
    std::fs::write("/tmp/opencode/golden-frame.ppm", ppm).unwrap();
    println!("wrote /tmp/opencode/golden-frame.ppm");
}
