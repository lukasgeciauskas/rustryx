//! Media for the engines' smoke tests, written by the tests so no media file ships with
//! the repository: a tone (WAV) and a short uncompressed clip (AVI).

/// A mono 16-bit PCM WAV file of `seconds` of a 440 Hz tone.
pub(super) fn tone(seconds: f32) -> Vec<u8> {
    let rate = 8000u32;
    let samples = (rate as f32 * seconds) as u32;
    let data_len = samples * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..samples {
        let t = i as f32 / rate as f32;
        let v = ((t * 440. * std::f32::consts::TAU).sin() * 8000.) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// An uncompressed 32-bit AVI of `count` frames of `w` × `h`, each a flat color.
pub(super) fn clip(w: u32, h: u32, count: u32) -> Vec<u8> {
    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(body.len() + 9);
        out.extend_from_slice(id);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
        if body.len() % 2 == 1 {
            out.push(0);
        }
        out
    }
    fn list(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut inner = kind.to_vec();
        inner.extend_from_slice(body);
        chunk(b"LIST", &inner)
    }
    let le = |v: u32| v.to_le_bytes();
    let frame_size = w * h * 4;
    let micro_per_frame = 100_000u32; // 10 frames a second
    let mut avih = Vec::new();
    for v in [
        micro_per_frame,
        frame_size * 10,
        0,
        0x10,
        count,
        0,
        1,
        frame_size,
        w,
        h,
        0,
        0,
        0,
        0,
    ] {
        avih.extend_from_slice(&le(v));
    }
    let mut strh = Vec::new();
    strh.extend_from_slice(b"vids");
    strh.extend_from_slice(b"DIB ");
    for v in [0u32, 0, 0, 1, 10, 0, count, frame_size, u32::MAX, 0] {
        strh.extend_from_slice(&le(v));
    }
    strh.extend_from_slice(&[0u8; 8]); // rcFrame
    let mut strf = Vec::new();
    for v in [40u32, w, h] {
        strf.extend_from_slice(&le(v));
    }
    strf.extend_from_slice(&1u16.to_le_bytes());
    strf.extend_from_slice(&32u16.to_le_bytes());
    for v in [0u32, frame_size, 0, 0, 0, 0] {
        strf.extend_from_slice(&le(v));
    }
    let strl = list(
        b"strl",
        &[chunk(b"strh", &strh), chunk(b"strf", &strf)].concat(),
    );
    let hdrl = list(b"hdrl", &[chunk(b"avih", &avih), strl].concat());
    let mut movi_body = Vec::new();
    let mut index = Vec::new();
    for i in 0..count {
        let offset = movi_body.len() as u32 + 4;
        let shade = (i * 25 % 256) as u8;
        let pixels: Vec<u8> = (0..w * h)
            .flat_map(|_| [shade, 128, 255 - shade, 255])
            .collect();
        movi_body.extend_from_slice(&chunk(b"00db", &pixels));
        index.extend_from_slice(b"00db");
        index.extend_from_slice(&le(0x10));
        index.extend_from_slice(&le(offset));
        index.extend_from_slice(&le(frame_size));
    }
    let movi = list(b"movi", &movi_body);
    let body = [b"AVI ".to_vec(), hdrl, movi, chunk(b"idx1", &index)].concat();
    chunk(b"RIFF", &body)
}

/// A one-second H.264 and AAC MP4 (a test pattern and a tone) made with ffmpeg, the
/// formats the gallery's examples use; `None` where ffmpeg is not on `PATH`.
pub(super) fn h264_clip(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let path = dir.join("clip.mp4");
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=64x48:rate=10",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=44100",
            "-t",
            "1",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(&path)
        .status()
        .ok()?;
    status.success().then_some(path)
}
