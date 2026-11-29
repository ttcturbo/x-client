//! A stand-in for yt-dlp in the discs parity cases (rust/parity/cases/discs.cjs), so both
//! sides can pull "YouTube audio" without the network. The URL decides what happens:
//!
//! - `private`, `gone`, `agegate`, `broken`: fail with the matching yt-dlp error.
//! - `noaudio`: succeed but write no audio; `tiny`: write a 10-byte file.
//! - `long`: 5 s of audio instead of 2 s.
//! - `t=<title>` (percent-encoded): the video title; otherwise "Fake Song".
//!
//! `--version` prints a version; `--print-to-file` gets the title; `-o` the audio as WAV.

use std::io::Write;

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
                continue;
            }
            (b'+', _) => out.push(b' '),
            (c, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Stereo 16-bit PCM at 22.05 kHz: 440 Hz left, 660 Hz right.
fn wav(seconds: u32) -> Vec<u8> {
    let rate = 22050u32;
    let frames = rate * seconds;
    let mut data = Vec::with_capacity(frames as usize * 4);
    for i in 0..frames {
        let t = f64::from(i) / f64::from(rate);
        for hz in [440.0, 660.0] {
            let v = ((2.0 * std::f64::consts::PI * hz * t).sin() * 9000.0).round() as i16;
            data.extend_from_slice(&v.to_le_bytes());
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("2099.01.01");
        return;
    }
    let (mut print_file, mut out, mut skip) = (None, None, false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--print-to-file" => {
                print_file = args.get(i + 2).cloned();
                i += 3;
                continue;
            }
            "-o" => {
                out = args.get(i + 1).cloned();
                i += 2;
                continue;
            }
            "-f" | "--ffmpeg-location" => {
                i += 2;
                continue;
            }
            "--skip-download" => skip = true,
            _ => {}
        }
        i += 1;
    }
    let url = args.last().cloned().unwrap_or_default();
    if url.contains("private") {
        fail("ERROR: [youtube] abc: Private video. Sign in if you've been granted access to this video");
    }
    if url.contains("gone") {
        fail("ERROR: [youtube] abc: Video unavailable. This video has been removed by the uploader");
    }
    if url.contains("agegate") {
        fail("ERROR: [youtube] abc: This video is age-restricted");
    }
    if url.contains("broken") {
        fail("ERROR: [youtube] abc: Unable to extract player response");
    }
    let title = url
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("t="))
        .map(percent_decode)
        .unwrap_or_else(|| "Fake Song".into());
    if let Some(f) = print_file {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
            let _ = writeln!(file, "{title}");
        }
    }
    if skip || url.contains("noaudio") {
        return;
    }
    if let Some(o) = out {
        let path = o.replace("%(ext)s", "wav");
        let bytes = if url.contains("tiny") { vec![0u8; 10] } else { wav(if url.contains("long") { 5 } else { 2 }) };
        if std::fs::write(path, bytes).is_err() {
            fail("ERROR: unable to write the audio file");
        }
    }
}
