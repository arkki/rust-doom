//! Behavioural tests for the typed configuration bindings.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Every variable is a typed accessor bound by name (the Doom2Rust
//! review's untyped-binding corruption finding): out-of-range values
//! clamp to the variable's declared range, unknown names error, and
//! the persisted file round-trips byte-for-byte through
//! `to_string`/`parse`.

use doom_platform::config::{Config, DEFAULT_PATH};

#[test]
fn typed_accessors_clamp_to_their_ranges() {
    let mut config = Config::default();
    config
        .set("mouse_sensitivity", "99")
        .expect("in range? no — clamps");
    // mouse_sensitivity range 0..=15: 99 clamps to 15.
    assert_eq!(config.get_i32("mouse_sensitivity"), Some(15));
    config.set("screenblocks", "99").expect("clamps to 12");
    assert_eq!(config.get_i32("screenblocks"), Some(12));
    config.set("screenblocks", "-5").expect("clamps to 0");
    assert_eq!(config.get_i32("screenblocks"), Some(0));
}

#[test]
fn boolean_and_string_variables_round_trip() {
    let mut config = Config::default();
    config.set("show_messages", "true").expect("bool var");
    assert_eq!(config.get_bool("show_messages"), Some(true));
    config.set("show_messages", "0").expect("bool accepts 0");
    assert_eq!(config.get_bool("show_messages"), Some(false));
    config
        .set("chatmacro0", "hello, world!")
        .expect("string var");
    assert_eq!(config.get_str("chatmacro0"), Some("hello, world!"));
}

#[test]
fn unknown_names_error_and_use_is_typed() {
    let mut config = Config::default();
    assert!(config.set("not_a_variable", "1").is_err(), "unknown name");
    // A string variable read as a number yields None, not a parse.
    config.set("chatmacro0", "42").expect("string var");
    assert_eq!(config.get_i32("chatmacro0"), None, "typed access");
}

#[test]
fn persisted_file_round_trips() {
    let mut config = Config::default();
    config.set("mouse_sensitivity", "9").expect("set");
    config.set("show_messages", "false").expect("set");
    config.set("chatmacro0", "hi").expect("set");
    let text = config.to_string();
    let parsed = Config::parse(&text).expect("parses");
    assert_eq!(parsed.to_string(), text, "byte-for-byte stable");
    assert_eq!(parsed.get_i32("mouse_sensitivity"), Some(9));
    assert_eq!(parsed.get_bool("show_messages"), Some(false));
    // The persisted header names the path it would live at.
    assert!(text.contains(DEFAULT_PATH));
}
