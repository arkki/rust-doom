use doom_core::doom_wad::{WadArchive, WadSet};
use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_render::{Textures, View, collect_drawsegs_debug, render};
fn main() {
    let bytes = std::fs::read("assets/tests/one-room.wad").unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    let set = WadSet::from_archives(vec![iwad]).unwrap();
    let textures = Textures::from_set(&set).unwrap();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    game.tick(&[TickCommand::default()]);
    let player = game.player_mobj().unwrap();
    let mo = game.mobj(player).unwrap();
    let view = View {
        x: mo.x,
        y: mo.y,
        z: game.players()[0].view_z,
        angle: mo.angle,
    };
    for s in collect_drawsegs_debug(game.level(), &view) {
        let line = &game.level().lines[s.linedef as usize];
        println!(
            "linedef {} x1 {} x2 {} dist {:.2} tex-idx {:?}",
            s.linedef,
            s.x1,
            s.x2,
            s.distance.0 as f64 / 65536.0,
            textures.texture(&game.level().sides[0].middle_texture)
        );
        let _ = line;
    }
    let mut frame = doom_render::Frame::new();
    render(game.level(), &view, &textures, &mut frame);
    // Row 199, columns 0,1,2: what's there?
    for x in [0usize, 1, 2, 50, 106, 160, 213, 300] {
        println!("col {x} row 199 = {}", frame.pixel(x, 199));
    }
}
