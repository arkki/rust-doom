//! Renders one-room.wad from the player start and writes a PPM for review.
use doom_core::doom_wad::{WadArchive, WadSet};
use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_render::{Frame, Palette, Textures, View, render};

fn main() {
    let bytes = std::fs::read("assets/tests/one-room.wad").unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    let set = WadSet::from_archives(vec![iwad]).unwrap();
    let textures = Textures::from_set(&set).expect("textures load");
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    // One tick settles the view height (P_CalcHeight).
    game.tick(&[TickCommand::default()]);
    let player = game.player_mobj().unwrap();
    let mo = game.mobj(player).unwrap();
    let view = View {
        x: mo.x,
        y: mo.y,
        z: game.players()[0].view_z,
        angle: mo.angle,
    };
    let mut frame = Frame::new();
    render(game.level(), &view, &textures, &mut frame);
    let mut ppm = b"P6\n320 200\n255\n".to_vec();
    let palette_data = set.lump_data("PLAYPAL").unwrap();
    let palette = Palette::from_bytes(palette_data).unwrap();
    ppm.extend(frame.to_rgba(&palette));
    std::fs::write("/tmp/opencode/one-room.ppm", ppm).unwrap();
    println!("rendered to /tmp/opencode/one-room.ppm");
}
