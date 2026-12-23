//! Behavioural tests for the windowed game loop core (`doom` binary).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! The loop core (`GameLoop`) is generic over `VideoBackend`: poll
//! events → build the tick command → tick → render → present. A fake
//! backend pins the loop's behaviour without a display; the real
//! `X11Backend` plugs in at the binary.

use doom::{GameLoop, LoopError};
use doom_core::doom_wad::{WadArchive, WadSet};
use doom_core::game::Game;
use doom_core::input::{Event, TickCommand};
use doom_core::keys;
use doom_platform::config::Config;
use doom_platform::x11::VideoBackend;
use doom_render::{Frame, Palette};

fn wad_path() -> String {
    format!("{}/../../assets/tests/door.wad", env!("CARGO_MANIFEST_DIR"))
}

/// A fake backend recording presents and offering scripted events.
struct FakeVideo {
    presents: usize,
    events: Vec<Vec<Event>>,
}

impl FakeVideo {
    fn new(events: Vec<Vec<Event>>) -> FakeVideo {
        FakeVideo {
            presents: 0,
            events,
        }
    }
}

impl VideoBackend for FakeVideo {
    fn present(&mut self, _frame: &Frame, _palette: &Palette, _scale: u32) {
        self.presents += 1;
    }

    fn poll(&mut self) -> Vec<Event> {
        if self.events.is_empty() {
            vec![]
        } else {
            self.events.remove(0)
        }
    }
}

fn loop_with(video: FakeVideo) -> GameLoop<FakeVideo> {
    let bytes = std::fs::read(wad_path()).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    let set = WadSet::from_archives(vec![iwad]).unwrap();
    GameLoop::new(&set, "MAP01", video, &Config::default()).expect("loop")
}

#[test]
fn the_loop_ticks_renders_and_presents_once_per_frame() {
    let mut loop_ = loop_with(FakeVideo::new(vec![vec![]; 5]));
    for _ in 0..5 {
        loop_.step().expect("step");
    }
    assert_eq!(loop_.tick_count(), 5);
    assert_eq!(loop_.into_video().presents, 5);
}

#[test]
fn key_events_fold_into_the_tick_command() {
    let mut loop_ = loop_with(FakeVideo::new(vec![
        vec![Event::KeyDown {
            key: keys::KEY_UPARROW,
            ascii: None,
        }],
        vec![],
        vec![Event::KeyUp {
            key: keys::KEY_UPARROW,
        }],
    ]));
    // Holding up for two frames moves the player forward.
    let before = player_position(loop_.game());
    loop_.step().expect("step");
    loop_.step().expect("step");
    let moved = player_position(loop_.game());
    assert_ne!(before, moved, "forward move applied");
}

#[test]
fn use_key_runs_a_clean_full_script() {
    // Walk, press use, and keep running: the golden ticks pin the
    // simulation itself; here we only require the loop to run cleanly.
    let mut loop_ = loop_with(FakeVideo::new(vec![vec![]; 35]));
    for _ in 0..2 {
        loop_.step().expect("walk");
    }
    loop_.push_event(Event::KeyDown {
        key: keys::KEY_ENTER,
        ascii: None,
    });
    for _ in 0..33 {
        loop_.step().expect("run");
    }
}

#[test]
fn quit_event_ends_the_loop() {
    let mut loop_ = loop_with(FakeVideo::new(vec![vec![Event::Quit]]));
    assert!(matches!(loop_.step(), Err(LoopError::Quit)));
    assert_eq!(loop_.into_video().presents, 0, "quit before presenting");
}

#[test]
fn escape_press_is_swallowed_harmlessly() {
    // The menu slice consumes events; the loop feeds the input state
    // (the vanilla `M_Responder` order arrives with its wiring).
    let mut loop_ = loop_with(FakeVideo::new(vec![vec![Event::KeyDown {
        key: keys::KEY_ESCAPE,
        ascii: None,
    }]]));
    loop_.step().expect("swallowed");
}

fn player_position(game: &Game) -> (i32, i32) {
    let handle = game.player_mobj().expect("player");
    let mo = game.mobj(handle).expect("mobj");
    (mo.x.0, mo.y.0)
}

fn _command_type_check(_: &TickCommand) {}
