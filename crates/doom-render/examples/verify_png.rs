//! Verifies the committed PNG round-trips: chunk CRCs, stored-deflate
//! structure, adler32, and pixels vs the .frame golden.

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, entry) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *entry = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc = table[((crc ^ byte as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

use doom_render::Palette;
fn main() {
    let png = std::fs::read("golden-frame.png").expect("png");
    assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n", "signature");
    let mut pos = 8;
    let mut idat = Vec::new();
    while pos < png.len() {
        let len = u32::from_be_bytes(png[pos..pos + 4].try_into().unwrap()) as usize;
        let tag = &png[pos + 4..pos + 8];
        let payload = &png[pos + 8..pos + 8 + len];
        let crc = u32::from_be_bytes(png[pos + 8 + len..pos + 12 + len].try_into().unwrap());
        assert_eq!(crc32(&png[pos + 4..pos + 8 + len]), crc, "CRC of {tag:?}");
        if tag == b"IDAT" {
            idat.extend_from_slice(payload);
        }
        pos += 12 + len;
        if tag == b"IEND" {
            break;
        }
    }
    println!("all chunk CRCs valid");
    // Inflate stored blocks.
    assert_eq!(idat[0], 0x78, "zlib CMF");
    let mut pos = 2;
    let mut raw = Vec::new();
    loop {
        let flags = idat[pos];
        pos += 1;
        assert_eq!(flags & 6, 0, "stored block type");
        let last = flags & 1 != 0;
        let len = u16::from_le_bytes(idat[pos..pos + 2].try_into().unwrap()) as usize;
        let nlen = u16::from_le_bytes(idat[pos + 2..pos + 4].try_into().unwrap()) as usize;
        assert_eq!(len ^ 0xFFFF, nlen, "LEN/NLEN");
        pos += 4;
        raw.extend_from_slice(&idat[pos..pos + len]);
        pos += len;
        if last {
            break;
        }
    }
    println!("deflate stored blocks: {} raw bytes", raw.len());
    // Adler32.
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    let adler = (b << 16) | a;
    let stored = u32::from_be_bytes(idat[idat.len() - 4..].try_into().unwrap());
    assert_eq!(adler, stored, "adler32");
    println!("adler32 valid");
    // Compare pixels against the .frame golden (row filter byte 0):
    // expand the frame's palette indices to RGB and compare to the PNG.
    let frame = std::fs::read("crates/doom-render/tests/golden/one-room.frame").unwrap();
    let set_bytes = std::fs::read("assets/tests/one-room.wad").unwrap();
    let iwad = doom_core::doom_wad::WadArchive::from_bytes(&set_bytes).unwrap();
    let set = doom_core::doom_wad::WadSet::from_archives(vec![iwad]).unwrap();
    let palette = Palette::from_bytes(set.lump_data("PLAYPAL").unwrap()).unwrap();
    for y in 0..200 {
        for x in 0..320 {
            let frame_index = frame[y * 320 + x];
            let [r, g, b] = palette.rgb(frame_index);
            let base = y * (1 + 320 * 3) + 1 + x * 3;
            assert_eq!(
                &raw[base..base + 3],
                &[r, g, b][..],
                "pixel ({x},{y}) index {frame_index}"
            );
        }
    }
    println!("all 64000 pixels match the committed .frame bytes");
}
