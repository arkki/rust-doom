//! Behavioural tests for the BLOCKMAP parser.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

use doom_wad::WadError;
use doom_wad::map::parse_blockmap;

/// Builds a minimal BLOCKMAP: header (origin_x, origin_y, columns, rows),
/// then `columns * rows` u16 offsets, then line-number lists each ending in
/// 0xFFFF.
fn blockmap_bytes(
    origin_x: i16,
    origin_y: i16,
    cols: u16,
    rows: u16,
    lists: &[Vec<u16>],
) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&origin_x.to_le_bytes());
    data.extend_from_slice(&origin_y.to_le_bytes());
    data.extend_from_slice(&cols.to_le_bytes());
    data.extend_from_slice(&rows.to_le_bytes());
    let mut pos = 8u32 + cols as u32 * rows as u32 * 2;
    let mut offsets = Vec::new();
    for list in lists {
        // Vanilla semantics: offsets count 2-byte words from the start
        // of the lump.
        offsets.push((pos / 2) as u16);
        pos += (list.len() as u32 + 1) * 2; // + terminator
    }
    for offset in &offsets {
        data.extend_from_slice(&offset.to_le_bytes());
    }
    for list in lists {
        for line in list {
            data.extend_from_slice(&line.to_le_bytes());
        }
        data.extend_from_slice(&0xFFFFu16.to_le_bytes());
    }
    data
}

#[test]
fn parses_header_and_resolves_block_lists() {
    // 2x2 blockmap: block (0,0) has lines 1, 2; block (1,0) is empty;
    // block (0,1) has line 0; block (1,1) is empty.
    let lists = [vec![1, 2], vec![], vec![0], vec![]];
    let data = blockmap_bytes(-128, 0, 2, 2, &lists);
    let bm = parse_blockmap(&data).expect("valid blockmap");

    assert_eq!(bm.origin_x, -128);
    assert_eq!(bm.origin_y, 0);
    assert_eq!(bm.columns, 2);
    assert_eq!(bm.rows, 2);

    assert_eq!(bm.block_lines(0, 0), Ok(Some(&[1u16, 2][..])));
    assert_eq!(bm.block_lines(1, 0), Ok(None));
    assert_eq!(bm.block_lines(0, 1), Ok(Some(&[0u16][..])));
    assert_eq!(bm.block_lines(1, 1), Ok(None));
}

#[test]
fn empty_lump_rejected() {
    assert_eq!(
        parse_blockmap(&[]),
        Err(WadError::UnexpectedEof {
            offset: 0,
            needed: 8
        })
    );
}

#[test]
fn offset_table_outside_lump_rejected() {
    let mut data = blockmap_bytes(0, 0, 1, 1, &[vec![]]);
    // Claim 3 columns instead of 1: the offset table then overruns the lump.
    data[4..6].copy_from_slice(&3u16.to_le_bytes());
    let err = parse_blockmap(&data).expect_err("offset table overruns");
    match err {
        WadError::BlockmapOutOfRange { needed, data_len } => {
            assert!(needed > data_len, "needed {needed} > len {data_len}");
        }
        other => panic!("wrong error: {other:?}"),
    }
}

#[test]
fn unterminated_block_list_is_an_error_at_parse() {
    // Build a list that never stores its 0xFFFF terminator. The lump fails
    // to parse: malformed blockmaps must fail at load, not mid-game.
    let mut data = Vec::new();
    data.extend_from_slice(&0i16.to_le_bytes());
    data.extend_from_slice(&0i16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes()); // columns
    data.extend_from_slice(&1u16.to_le_bytes()); // rows
    data.extend_from_slice(&5u16.to_le_bytes()); // block 0 at word 5 (byte 10)
    data.extend_from_slice(&7u16.to_le_bytes()); // line 7, no terminator
    match parse_blockmap(&data) {
        Err(WadError::BlockmapUnterminated { block }) => assert_eq!(block, 0),
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn out_of_range_block_indices_are_errors() {
    let data = blockmap_bytes(0, 0, 2, 2, &[vec![], vec![], vec![], vec![]]);
    let bm = parse_blockmap(&data).expect("valid blockmap");
    assert!(bm.block_lines(2, 0).is_err());
    assert!(bm.block_lines(0, 2).is_err());
}

#[test]
fn blockmap_offsets_count_words_from_the_offsets_table() {
    // Vanilla P_LoadBlockMap semantics: the offsets are 2-byte word
    // counts relative to the start of the offsets table, not byte
    // positions in the lump.
    let mut data = Vec::new();
    data.extend_from_slice(&0i16.to_le_bytes()); // origin x
    data.extend_from_slice(&0i16.to_le_bytes()); // origin y
    data.extend_from_slice(&2u16.to_le_bytes()); // columns
    data.extend_from_slice(&1u16.to_le_bytes()); // rows
    // Offsets are words from the LUMP start: block 0 at word 6
    // (byte 12, the terminator after the table), block 1 at word 7.
    data.extend_from_slice(&6u16.to_le_bytes());
    data.extend_from_slice(&7u16.to_le_bytes());
    // Word 6 (byte 12): block 0's empty list.
    data.extend_from_slice(&0xFFFFu16.to_le_bytes());
    // Word 7 (byte 14): block 1's list: line 3, terminator.
    data.extend_from_slice(&3u16.to_le_bytes());
    data.extend_from_slice(&0xFFFFu16.to_le_bytes());
    let blockmap = parse_blockmap(&data).expect("parses");
    assert_eq!(blockmap.block_lines(0, 0).expect("in range"), None);
    assert_eq!(
        blockmap.block_lines(1, 0).expect("in range"),
        Some(&[3u16][..])
    );
}
