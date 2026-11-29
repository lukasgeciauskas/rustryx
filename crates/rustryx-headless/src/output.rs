//! Writing a run's pictures: PNGs, crops, contact-sheet strips, and videos through ffmpeg.

use std::io::Write as _;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

use anyhow::{Context as _, Result, bail};
use image::{Rgba, RgbaImage};

/// Writes `image` as a PNG, making its folder if needed.
pub(crate) fn save_png(image: &RgbaImage, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("making the folder {}", parent.display()))?;
    }
    image
        .save_with_format(path, image::ImageFormat::Png)
        .with_context(|| format!("writing {}", path.display()))
}

/// `image` cut to each of `crops` (logical pixels, scaled to the image by `scale`) and
/// stacked top to bottom with a gap; the whole image when there are no crops.
pub(crate) fn crop(image: &RgbaImage, crops: &[[f32; 4]], scale: f32) -> RgbaImage {
    if crops.is_empty() {
        return image.clone();
    }
    let gap = (4.0 * scale).round() as u32;
    let pieces: Vec<RgbaImage> = crops
        .iter()
        .map(|[x, y, w, h]| {
            let x = ((x * scale).round().max(0.0) as u32).min(image.width().saturating_sub(1));
            let y = ((y * scale).round().max(0.0) as u32).min(image.height().saturating_sub(1));
            let w = ((w * scale).round() as u32).clamp(1, image.width() - x);
            let h = ((h * scale).round() as u32).clamp(1, image.height() - y);
            image::imageops::crop_imm(image, x, y, w, h).to_image()
        })
        .collect();
    let width = pieces.iter().map(RgbaImage::width).max().unwrap_or(1);
    let height =
        pieces.iter().map(RgbaImage::height).sum::<u32>() + gap * (pieces.len() as u32 - 1);
    let mut out = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]));
    let mut top = 0;
    for piece in &pieces {
        image::imageops::overlay(&mut out, piece, 0, top as i64);
        top += piece.height() + gap;
    }
    out
}

/// Frames laid out left to right in `cols` columns, then down, with a gap.
pub(crate) fn strip(frames: &[RgbaImage], cols: usize, scale: f32) -> RgbaImage {
    let gap = (4.0 * scale).round() as u32;
    let cols = cols.max(1).min(frames.len().max(1)) as u32;
    let rows = (frames.len() as u32).div_ceil(cols).max(1);
    let cell_w = frames.iter().map(RgbaImage::width).max().unwrap_or(1);
    let cell_h = frames.iter().map(RgbaImage::height).max().unwrap_or(1);
    let mut out = RgbaImage::from_pixel(
        cols * cell_w + (cols - 1) * gap,
        rows * cell_h + (rows - 1) * gap,
        Rgba([128, 128, 128, 255]),
    );
    for (index, frame) in frames.iter().enumerate() {
        let col = index as u32 % cols;
        let row = index as u32 / cols;
        image::imageops::overlay(
            &mut out,
            frame,
            (col * (cell_w + gap)) as i64,
            (row * (cell_h + gap)) as i64,
        );
    }
    out
}

/// A video ffmpeg encodes from frames piped to it.
pub(crate) struct Video {
    child: Child,
    stdin: Option<ChildStdin>,
    size: (u32, u32),
}

impl Video {
    /// Starts ffmpeg writing `path` (`.mp4`: H.264; `.mov`: ProRes 4444 with alpha;
    /// `.webm`: VP9) from `width` x `height` RGBA frames at `fps`.
    pub(crate) fn start(path: &Path, width: u32, height: u32, fps: f64) -> Result<Video> {
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let codec: &[&str] = match extension.as_str() {
            "mp4" | "m4v" => &[
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-vf",
                "scale=trunc(iw/2)*2:trunc(ih/2)*2",
            ],
            "mov" => &[
                "-c:v",
                "prores_ks",
                "-profile:v",
                "4444",
                "-pix_fmt",
                "yuva444p10le",
            ],
            "webm" => &["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p"],
            other => bail!("--video writes .mp4, .mov or .webm, not .{other}"),
        };
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let mut child = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
            ])
            .args([
                "-s",
                &format!("{width}x{height}"),
                "-r",
                &format!("{fps}"),
                "-i",
                "-",
            ])
            .args(codec)
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|error| {
                anyhow::anyhow!(
                    "--video streams frames into ffmpeg, which isn't on PATH ({error}); \
                     install ffmpeg yourself, or use --out or --strip"
                )
            })?;
        let stdin = child.stdin.take();
        Ok(Video {
            child,
            stdin,
            size: (width, height),
        })
    }

    /// Adds a frame; a frame of another size is stretched to the video's.
    pub(crate) fn push(&mut self, frame: &RgbaImage) -> Result<()> {
        let frame = if frame.dimensions() == self.size {
            std::borrow::Cow::Borrowed(frame)
        } else {
            std::borrow::Cow::Owned(image::imageops::resize(
                frame,
                self.size.0,
                self.size.1,
                image::imageops::FilterType::Triangle,
            ))
        };
        self.stdin
            .as_mut()
            .context("ffmpeg's input closed")?
            .write_all(frame.as_raw())
            .context("writing a frame to ffmpeg")
    }

    /// Ends the video and waits for ffmpeg.
    pub(crate) fn finish(mut self) -> Result<()> {
        drop(self.stdin.take());
        let status = self.child.wait().context("waiting for ffmpeg")?;
        if !status.success() {
            bail!("ffmpeg failed: {status}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_stack_top_to_bottom_at_the_image_scale() {
        let image = RgbaImage::from_pixel(100, 100, Rgba([255, 0, 0, 255]));
        let out = crop(&image, &[[0., 0., 10., 5.], [10., 10., 20., 10.]], 2.0);
        assert_eq!(out.width(), 40);
        assert_eq!(out.height(), 10 + 8 + 20);
    }

    #[test]
    fn a_strip_lays_frames_out_in_columns() {
        let frame = RgbaImage::from_pixel(10, 6, Rgba([0, 0, 255, 255]));
        let out = strip(&[frame.clone(), frame.clone(), frame], 2, 1.0);
        assert_eq!(out.dimensions(), (10 * 2 + 4, 6 * 2 + 4));
        assert_eq!(out.get_pixel(0, 0).0, [0, 0, 255, 255]);
        // The third frame starts the second row; the last cell is the background.
        assert_eq!(out.get_pixel(0, 10).0, [0, 0, 255, 255]);
        assert_eq!(out.get_pixel(20, 15).0, [128, 128, 128, 255]);
    }
}
