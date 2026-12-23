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

use doom_platform::x11::{
    connect_packet, create_window_packet, image_bands, map_window_packet, parse_handshake,
    put_image_packet,
};

#[test]
fn the_connect_packet_has_the_wire_layout() {
    let packet = connect_packet();
    assert_eq!(packet[0], b'l', "little-endian byte order flag");
    assert_eq!(
        u16::from_le_bytes([packet[2], packet[3]]),
        11,
        "protocol major"
    );
    assert_eq!(
        u16::from_le_bytes([packet[4], packet[5]]),
        0,
        "protocol minor"
    );
    assert_eq!(packet.len(), 12, "no auth name or data");
}

#[test]
fn a_success_handshake_yields_the_first_screen() {
    // A canned handshake reply: fixed header (32), vendor "X.Org" padded
    // to 8, one format (8), one screen (40 + one depth).
    let mut buf = Vec::new();
    buf.push(1); // success
    buf.push(0);
    buf.extend_from_slice(&11u16.to_le_bytes()); // protocol major
    buf.extend_from_slice(&0u16.to_le_bytes()); // minor
    buf.extend_from_slice(&0u16.to_le_bytes()); // additional length (unused here)
    buf.extend_from_slice(&1u32.to_le_bytes()); // release
    buf.extend_from_slice(&0x40000000u32.to_le_bytes()); // id base
    buf.extend_from_slice(&0x1FFFu32.to_le_bytes()); // id mask
    buf.extend_from_slice(&100u32.to_le_bytes()); // motion buffer
    buf.extend_from_slice(&5u16.to_le_bytes()); // vendor len
    buf.extend_from_slice(&65535u16.to_le_bytes()); // max request
    buf.push(1); // one screen
    buf.push(1); // one format
    buf.push(0); // image byte order
    buf.push(0); // bitmap bit order
    buf.push(32); // scanline unit
    buf.push(32); // scanline pad
    buf.push(8); // min keycode
    buf.push(255); // max keycode
    buf.extend_from_slice(&[0; 4]); // pad
    buf.extend_from_slice(b"X.Org"); // vendor
    buf.extend_from_slice(&[0, 0, 0]); // pad to 8
    buf.extend_from_slice(&[24, 32, 1, 0, 0, 0, 0, 0]); // one format
    // Screen (40 bytes).
    buf.extend_from_slice(&0x123u32.to_le_bytes()); // root window
    buf.extend_from_slice(&0u32.to_le_bytes()); // default colormap
    buf.extend_from_slice(&0u32.to_le_bytes()); // white
    buf.extend_from_slice(&0u32.to_le_bytes()); // black
    buf.extend_from_slice(&0u32.to_le_bytes()); // input masks
    buf.extend_from_slice(&320u16.to_le_bytes()); // width
    buf.extend_from_slice(&200u16.to_le_bytes()); // height
    buf.extend_from_slice(&100u16.to_le_bytes()); // width mm
    buf.extend_from_slice(&60u16.to_le_bytes()); // height mm
    buf.extend_from_slice(&1u16.to_le_bytes()); // min maps
    buf.extend_from_slice(&1u16.to_le_bytes()); // max maps
    buf.extend_from_slice(&0x21u32.to_le_bytes()); // root visual
    buf.push(0); // backing stores
    buf.push(0); // save unders
    buf.push(24); // root depth
    buf.push(1); // allowed depths
    // One depth (8 bytes: depth, bits-per-pixel, scanline-pad, pad[5]).
    buf.extend_from_slice(&[24, 32, 32, 0, 0, 0, 0, 0]);

    let handshake = parse_handshake(&buf).expect("parses");
    assert_eq!(handshake.root_window, 0x123);
    assert_eq!(handshake.root_visual, 0x21);
    assert_eq!(handshake.screen_width, 320);
    assert_eq!(handshake.screen_height, 200);
    assert_eq!(handshake.max_request, 65535);
}

#[test]
fn a_failed_handshake_reports_the_reason() {
    let mut buf = vec![0]; // failed
    buf.push(0);
    buf.extend_from_slice(&11u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    let reason = b"no display";
    buf.extend_from_slice(&(reason.len() as u8).to_le_bytes());
    buf.push(0); // pad
    buf.extend_from_slice(reason);
    assert_eq!(
        parse_handshake(&buf).expect_err("fails").to_string(),
        "the X server refused the connection: no display"
    );
}

#[test]
fn request_builders_have_the_wire_layouts() {
    // CreateWindow (opcode 1): header 16 + title property.
    let window = create_window_packet(0x123, 0x456, 0x21, 320, 200);
    assert_eq!(window[0], 1, "opcode");
    assert_eq!(
        u32::from_le_bytes(window[4..8].try_into().unwrap()),
        0x123,
        "wid"
    );
    assert_eq!(
        u32::from_le_bytes(window[8..12].try_into().unwrap()),
        0x456,
        "parent"
    );
    // MapWindow (opcode 8).
    let map = map_window_packet(0x123);
    assert_eq!(map[0], 8);
    assert_eq!(u32::from_le_bytes(map[4..8].try_into().unwrap()), 0x123);
    // PutImage (opcode 72): format 2 (ZPixmap), depth 24, with payload.
    // Layout: opcode(1), format(1), length(2), drawable(4), gc(4),
    // x(2), y(2), width(2), height(2), dst-x/y(4), depth(1), pad(1).
    let image = put_image_packet(0x123, 5, 6, 4, 2, &[0; 32]);
    assert_eq!(image[0], 72, "opcode");
    assert_eq!(image[1], 2, "ZPixmap format");
    assert_eq!(
        u32::from_le_bytes(image[4..8].try_into().unwrap()),
        0x123,
        "drawable"
    );
    assert_eq!(
        u16::from_le_bytes(image[12..14].try_into().unwrap()),
        5,
        "x"
    );
    assert_eq!(
        u16::from_le_bytes(image[14..16].try_into().unwrap()),
        6,
        "y"
    );
    assert_eq!(
        u16::from_le_bytes(image[16..18].try_into().unwrap()),
        4,
        "width"
    );
    assert_eq!(
        u16::from_le_bytes(image[18..20].try_into().unwrap()),
        2,
        "height"
    );
    assert_eq!(image[24], 24, "depth");
    assert_eq!(image[25], 0, "left pad");
    // Banding keeps every request inside the wire limit.
    let bands = image_bands(800, 600, 65535 * 4);
    assert!(bands.len() > 1, "a full frame needs several requests");
    for (y, h) in &bands {
        assert!(*y + *h <= 600, "bands tile the frame");
        assert!(*h * 800 * 4 <= 65535 * 4, "each band fits");
    }
    assert_eq!(bands.iter().map(|(_, h)| *h).sum::<usize>(), 600);
}
