//! The windowed game loop core: poll events → build the tick command →
//! tick → render → present, one step per frame (35 Hz is the caller's
//! pacing). Generic over `VideoBackend` so tests drive it with a fake;
//! the binary wires `X11Backend` and paces with `std::thread::sleep`.

use doom_core::doom_wad::WadSet;
use doom_core::game::Game;
use doom_core::input::{Event, InputState, TickCommand};
use doom_platform::config::Config;
use doom_platform::x11::VideoBackend;
use doom_platform::x11::X11Error;
use doom_render::{Frame, Palette, Textures, View, render};
use std::fmt;

/// Loop failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoopError {
    /// The user closed the window or asked to quit.
    Quit,
    /// The backend could not start.
    Video(String),
    /// The level failed to load.
    Level(String),
}

impl fmt::Display for LoopError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoopError::Quit => write!(f, "quit"),
            LoopError::Video(reason) => write!(f, "video: {reason}"),
            LoopError::Level(reason) => write!(f, "level: {reason}"),
        }
    }
}

impl std::error::Error for LoopError {}

impl From<X11Error> for LoopError {
    fn from(error: X11Error) -> LoopError {
        LoopError::Video(error.to_string())
    }
}

/// One windowed game session.
pub struct GameLoop<V: VideoBackend> {
    game: Game,
    video: V,
    textures: Textures,
    palette: Palette,
    frame: Frame,
    input: InputState,
    scale: u32,
}

impl<V: VideoBackend> GameLoop<V> {
    /// Loads the level, textures and palette, and takes the video
    /// backend.
    pub fn new(
        set: &WadSet,
        map: &str,
        video: V,
        config: &Config,
    ) -> Result<GameLoop<V>, LoopError> {
        let game = Game::load_level(set, map).map_err(|e| LoopError::Level(e.to_string()))?;
        let textures = Textures::from_set(set).map_err(|e| LoopError::Level(format!("{e:?}")))?;
        let playpal = set
            .lump_data("PLAYPAL")
            .map_err(|e| LoopError::Level(e.to_string()))?;
        let palette =
            Palette::from_bytes(playpal).map_err(|e| LoopError::Level(format!("{e:?}")))?;
        let scale = config
            .get_i32("screenblocks")
            .map(|blocks| blocks.clamp(1, 12) as u32)
            .unwrap_or(3);
        Ok(GameLoop {
            game,
            video,
            textures,
            palette,
            frame: Frame::new(),
            input: InputState::new(),
            scale: scale.max(1),
        })
    }

    /// One frame: poll → fold events → tick → render → present.
    /// `Err(LoopError::Quit)` ends the session.
    pub fn step(&mut self) -> Result<(), LoopError> {
        for event in self.video.poll() {
            if event == Event::Quit {
                return Err(LoopError::Quit);
            }
            self.input.handle_event(event);
        }
        let command = self.input.build_command(true);
        self.game.tick(std::slice::from_ref(&command));
        let player = self.game.player_mobj();
        let view = player
            .and_then(|handle| self.game.mobj(handle))
            .map(|mo| View {
                x: mo.x,
                y: mo.y,
                z: self.game.players()[0].view_z,
                angle: mo.angle,
            })
            .unwrap_or_default();
        render(self.game.level(), &view, &self.textures, &mut self.frame);
        self.video
            .present(&self.frame.clone(), &self.palette, self.scale);
        Ok(())
    }

    /// Injects an event into the input state (test seams and the
    /// shell's menu path).
    pub fn push_event(&mut self, event: Event) {
        self.input.handle_event(event);
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn tick_count(&self) -> u32 {
        self.game.tick_count()
    }

    pub fn into_video(self) -> V {
        self.video
    }
}

/// The event type re-exported for the binary's use.
pub type GameEvent = Event;
pub type LoopCommand = TickCommand;
