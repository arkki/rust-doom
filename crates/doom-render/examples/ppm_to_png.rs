//! Converts a PPM to PNG (uncompressed deflate) so it can be viewed with
//! any image viewer. Usage: cargo run -p doom-render --example ppm_to_png
use std::io::Write;

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    // The CRC covers tag + data only, not the length prefix.
    let mut crc_payload = tag.to_vec();
    crc_payload.extend_from_slice(data);
    let crc = crc32(&crc_payload);
    out.extend_from_slice(&crc_payload);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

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

fn main() {
    let src = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/opencode/golden-frame.ppm".into());
    let dst = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "golden-frame.png".into());
    let ppm = std::fs::read(&src).expect("read ppm");
    // Parse P6 header: "P6\n<w> <h>\n255\n" (tokens may span lines).
    let text = String::from_utf8_lossy(&ppm[..ppm.len().min(64)]).into_owned();
    let mut tokens = text.split_whitespace();
    let _magic = tokens.next().unwrap();
    let w: usize = tokens.next().unwrap().parse().unwrap();
    let h: usize = tokens.next().unwrap().parse().unwrap();
    // Skip past the third token (255) and its trailing whitespace.
    let header_end = {
        let mut pos = 0;
        let mut found = 0;
        let bytes = &ppm;
        while found < 4 {
            while bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            while !bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            found += 1;
            while bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
        }
        pos
    };
    let raw = &ppm[header_end..];
    println!("{src}: {w}x{h}, {} pixel bytes", raw.len());

    // PNG: signature, IHDR, IDAT with stored deflate blocks, IEND.
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(2); // colour type: RGB
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    png.extend_from_slice(&chunk(b"IHDR", &ihdr));

    // Raw scanlines: filter byte 0 + RGB per pixel.
    let mut raw_image = Vec::with_capacity(h * (1 + w * 3));
    for y in 0..h {
        raw_image.push(0);
        raw_image.extend_from_slice(&raw[y * w * 3..(y + 1) * w * 3]);
    }
    // Stored deflate: blocks of up to 65535 bytes, final flag on the last.
    let mut zdata = vec![0x78, 0x01];
    let mut chunks_out = raw_image.as_slice();
    loop {
        let take = chunks_out.len().min(65_535);
        let (block, rest) = chunks_out.split_at(take);
        let final_flag = if rest.is_empty() { 1u8 } else { 0u8 };
        zdata.push(final_flag);
        zdata.extend_from_slice(&(take as u16).to_le_bytes());
        let nlen = (take as u16) ^ 0xFFFF;
        zdata.extend_from_slice(&nlen.to_le_bytes());
        zdata.extend_from_slice(block);
        chunks_out = rest;
        if rest.is_empty() {
            break;
        }
    }
    zdata.extend_from_slice(&adler32(&raw_image).to_be_bytes());
    png.extend_from_slice(&chunk(b"IDAT", &zdata));
    png.extend_from_slice(&chunk(b"IEND", &[]));

    let mut f = std::fs::File::create(&dst).expect("create png");
    f.write_all(&png).expect("write png");
    println!("wrote {dst} ({} bytes)", png.len());
}
