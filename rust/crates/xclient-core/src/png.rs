//! The small PNG reader/writer from electron/elytraBake.cjs (`readPngRgba`, `writePngRgba`).
//!
//! The reader is deliberately the same forgiving decoder, quirks included, so capes and totems
//! that load in the Electron app load the same here: chunk types are compared with the high
//! bit of each byte cleared (Node's 'ascii' decoding), short rows are zero-filled, an unknown
//! colour type is read as grey, and anything after the zlib stream is ignored.

use std::io::Write;

const SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// Images larger than this are refused instead of allocated (Node would try, and run out of
/// memory on a corrupt header).
const MAX_PIXELS: u64 = 1 << 26;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PngError {
    NotPng,
    Unsupported,
    /// Anything Node reports as a thrown TypeError/RangeError/zlib error.
    Corrupt(&'static str),
}

impl std::fmt::Display for PngError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PngError::NotPng => f.write_str("Not a PNG"),
            PngError::Unsupported => f.write_str("Unsupported PNG (need 8-bit)"),
            PngError::Corrupt(why) => write!(f, "corrupt PNG: {why}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut c: u32 = !0;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg());
        }
    }
    !c
}

fn paeth(a: i32, b: i32, c: i32) -> i32 {
    let p = a + b - c;
    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

/// `zlib.inflateSync`: the stream must end (with a good checksum); bytes after it are ignored.
fn inflate(data: &[u8]) -> Result<Vec<u8>, PngError> {
    let mut d = flate2::Decompress::new(true);
    let mut out = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let in_before = d.total_in() as usize;
        let out_before = d.total_out();
        let status = d
            .decompress(&data[in_before..], &mut chunk, flate2::FlushDecompress::None)
            .map_err(|_| PngError::Corrupt("zlib"))?;
        let produced = (d.total_out() - out_before) as usize;
        out.extend_from_slice(&chunk[..produced]);
        if status == flate2::Status::StreamEnd {
            return Ok(out);
        }
        if produced == 0 && d.total_in() as usize == in_before {
            return Err(PngError::Corrupt("unexpected end of file"));
        }
    }
}

pub fn read_png_rgba(buf: &[u8]) -> Result<Image, PngError> {
    if buf.len() < 33 || buf[..8] != SIG {
        return Err(PngError::NotPng);
    }
    let mut offset: u64 = 8;
    let (mut width, mut height) = (0u32, 0u32);
    let (mut bit_depth, mut color_type): (Option<u8>, Option<u8>) = (Some(8), Some(6));
    let mut idat: Vec<u8> = Vec::new();
    let mut plte: Option<&[u8]> = None;
    let mut trns: Option<&[u8]> = None;
    let n = buf.len() as u64;
    while offset + 12 <= n {
        let o = offset as usize;
        let len = u64::from(be32(buf, o).unwrap());
        let ty: Vec<u8> = buf[o + 4..o + 8].iter().map(|b| b & 0x7f).collect();
        let start = o + 8;
        let end = (offset + 8 + len).min(n) as usize;
        let data = &buf[start..end];
        offset += 12 + len;
        match &ty[..] {
            b"IHDR" => {
                width = be32(data, 0).ok_or(PngError::Corrupt("IHDR"))?;
                height = be32(data, 4).ok_or(PngError::Corrupt("IHDR"))?;
                bit_depth = data.get(8).copied();
                color_type = data.get(9).copied();
            }
            b"PLTE" => plte = Some(data),
            b"tRNS" => trns = Some(data),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
    }
    if width == 0 || height == 0 || bit_depth != Some(8) {
        return Err(PngError::Unsupported);
    }
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(PngError::Corrupt("too large"));
    }
    let raw = inflate(&idat)?;
    let bpp: usize = match color_type {
        Some(2) => 3,
        Some(6) => 4,
        Some(3) | Some(0) => 1,
        _ => 4,
    };
    let (w, h) = (width as usize, height as usize);
    let stride = w * bpp;
    let mut rows: Vec<Vec<u8>> = Vec::with_capacity(h);
    let mut p = 0usize;
    let zero = vec![0u8; stride];
    for y in 0..h {
        let filter = raw.get(p).copied();
        p += 1;
        // Buffer.copy throws when the start is past the end (a zero-length copy at the end is fine).
        if p > raw.len() {
            return Err(PngError::Corrupt("sourceStart out of range"));
        }
        let mut row = vec![0u8; stride];
        let avail = (raw.len() - p).min(stride);
        row[..avail].copy_from_slice(&raw[p..p + avail]);
        p += stride;
        let prev = if y > 0 { &rows[y - 1] } else { &zero };
        for i in 0..stride {
            let left = if i >= bpp { i32::from(row[i - bpp]) } else { 0 };
            let up = i32::from(prev[i]);
            let up_left = if i >= bpp { i32::from(prev[i - bpp]) } else { 0 };
            let x = i32::from(row[i]);
            row[i] = match filter {
                Some(1) => (x + left) & 255,
                Some(2) => (x + up) & 255,
                Some(3) => (x + ((left + up) >> 1)) & 255,
                Some(4) => (x + paeth(left, up, up_left)) & 255,
                _ => x,
            } as u8;
        }
        rows.push(row);
    }

    let mut rgba = vec![0u8; w * h * 4];
    for (y, row) in rows.iter().enumerate() {
        for x in 0..w {
            let o = (y * w + x) * 4;
            match color_type {
                Some(6) => rgba[o..o + 4].copy_from_slice(&row[x * 4..x * 4 + 4]),
                Some(2) => {
                    rgba[o..o + 3].copy_from_slice(&row[x * 3..x * 3 + 3]);
                    rgba[o + 3] = 255;
                }
                Some(3) => {
                    let Some(pal) = plte else { return Err(PngError::Corrupt("no palette")) };
                    let idx = usize::from(row[x]);
                    for k in 0..3 {
                        rgba[o + k] = pal.get(idx * 3 + k).copied().unwrap_or(0);
                    }
                    rgba[o + 3] = match trns {
                        Some(t) if idx < t.len() => t[idx],
                        _ => 255,
                    };
                }
                _ => {
                    let g = row[x];
                    rgba[o] = g;
                    rgba[o + 1] = g;
                    rgba[o + 2] = g;
                    rgba[o + 3] = 255;
                }
            }
        }
    }
    Ok(Image { width, height, rgba })
}

pub fn write_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let stride = width as usize * 4;
    let mut raw = vec![0u8; (stride + 1) * height as usize];
    for y in 0..height as usize {
        let src_start = (y * stride).min(rgba.len());
        let src_end = ((y + 1) * stride).min(rgba.len());
        let dst = (stride + 1) * y + 1;
        raw[dst..dst + (src_end - src_start)].copy_from_slice(&rgba[src_start..src_end]);
    }
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(&raw).expect("in-memory deflate");
    let idat = enc.finish().expect("in-memory deflate");

    let mut out = SIG.to_vec();
    for (ty, data) in [(&b"IHDR"[..], &ihdr[..]), (b"IDAT", &idat), (b"IEND", &[])] {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = ty.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let rgba: Vec<u8> = (0..3 * 2 * 4).map(|i| (i * 37) as u8).collect();
        let png = write_png_rgba(3, 2, &rgba);
        assert_eq!(read_png_rgba(&png).unwrap(), Image { width: 3, height: 2, rgba });
    }

    #[test]
    fn crc_matches_zlib() {
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
    }
}
