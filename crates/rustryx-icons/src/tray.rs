//! Tray icon pictures (a Rustryx extension, M25; Astryx has no tray): an icon or an app's SVG
//! logo drawn at the system tray's sizes, tinted or badged with a status colour, as the RGBA
//! picture GPUI's [`TrayIcon`](gpui::TrayIcon) takes (fork patch R47).
//!
//! - [`TrayPicture::svg`] takes an app's logo; [`TrayPicture::icon`] one of the embedded icons
//!   (core's, or a Lucide icon a theme maps to), which draw in `currentColor`, so give them a
//!   [`tint`](TrayPicture::tint).
//! - [`TrayPicture::badge`] adds a status dot in a corner, cut out of the picture so it reads on
//!   a light or a dark taskbar; [`TrayPicture::tint`] paints the whole shape in one colour.
//!   Give either a token colour: `t.color.success`, `t.color.warning` or `t.color.error`
//!   (danger) from `rustryx_theme`.
//! - [`TrayPicture::render`] draws it at a size and a scale: the tray's sizes are
//!   [`TRAY_SIZES`] (Windows' small icon at 100, 125, 150 and 200 percent) at 1x and 2x.
//!   GPUI scales the picture it is given to the tray's size, so render at the largest size the
//!   tray may use ([`TrayPicture::tray_image`]) when the display's scale isn't known.
//!
//! ```
//! use rustryx_icons::tray::TrayPicture;
//!
//! // `t.color.success` of the theme in use (neutral, dark).
//! let success = gpui::rgb(0x64af4c);
//! let picture = TrayPicture::icon("wrench")?.tint(gpui::white()).badge(success);
//! let image = picture.render(16, 2.0)?;
//! assert_eq!((image.width(), image.height()), (32, 32));
//! let icon = gpui::TrayIcon::new(image).tooltip("LAM ASM: 2 of 2 accounts connected");
//! # let _ = icon;
//! # anyhow::Ok(())
//! ```
//!
//! `rustryx docs desktop` shows it in an app, with the tray's menu and notifications.

use std::borrow::Cow;

use anyhow::{Context as _, Result, anyhow};
use gpui::{Hsla, Rgba, TrayIconImage};
use resvg::{tiny_skia, usvg};

use crate::{core_icon_path, embedded};

/// The sizes, in pixels at 1x, a system tray draws an icon at: Windows' small icon at 100, 125,
/// 150 and 200 percent. macOS's menu bar draws it 18 points high and Linux panels mostly at 22
/// or 24 pixels; GPUI scales a picture to the size it needs.
pub const TRAY_SIZES: [u32; 4] = [16, 20, 24, 32];

/// The scales [`TrayPicture::render_all`] draws each of [`TRAY_SIZES`] at: 1x and 2x.
pub const TRAY_SCALES: [f32; 2] = [1.0, 2.0];

/// The size, in pixels at 1x, this platform's tray shows an icon at: 18 on macOS (the menu
/// bar's 18 points), 22 on Linux (a common panel), else 16 (Windows' small icon).
pub fn platform_tray_size() -> u32 {
    if cfg!(target_os = "macos") {
        18
    } else if cfg!(any(target_os = "linux", target_os = "freebsd")) {
        22
    } else {
        16
    }
}

/// Which corner a [`StatusBadge`] sits in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeCorner {
    /// The bottom right, where trays and docks put a status. The default.
    #[default]
    BottomRight,
    /// The bottom left.
    BottomLeft,
    /// The top right, where a count usually goes.
    TopRight,
    /// The top left.
    TopLeft,
}

/// A status dot over a tray picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatusBadge {
    /// The dot's colour: a token such as `t.color.success`, `t.color.warning` or
    /// `t.color.error`.
    pub color: Hsla,
    /// What fills the gap round the dot: `None` cuts it out of the picture (transparent, so the
    /// dot reads on any taskbar); a colour paints it.
    pub ring: Option<Hsla>,
    /// The corner it sits in.
    pub corner: BadgeCorner,
    /// The dot's diameter as a share of the picture's width: 0.44 by default (7 pixels of 16).
    pub diameter: f32,
}

impl StatusBadge {
    /// A dot of this colour in the bottom-right corner, cut out of the picture.
    pub fn new(color: impl Into<Hsla>) -> Self {
        StatusBadge {
            color: color.into(),
            ring: None,
            corner: BadgeCorner::BottomRight,
            diameter: 0.44,
        }
    }

    /// Paints the gap round the dot in this colour instead of cutting it out.
    #[must_use]
    pub fn ring(mut self, color: impl Into<Hsla>) -> Self {
        self.ring = Some(color.into());
        self
    }

    /// Puts the dot in another corner.
    #[must_use]
    pub fn corner(mut self, corner: BadgeCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Sets the dot's diameter as a share of the picture's width (clamped to 0.1 to 1).
    #[must_use]
    pub fn diameter(mut self, diameter: f32) -> Self {
        self.diameter = diameter.clamp(0.1, 1.0);
        self
    }

    /// Where the dot is in a picture `size` pixels wide: its centre, its radius and the radius
    /// of the gap round it, in pixels.
    pub fn geometry(&self, size: u32) -> BadgeGeometry {
        let side = size as f32;
        let radius = side * self.diameter / 2.0;
        let outer = radius + (side / 16.0).max(1.0);
        let near = outer;
        let far = side - outer;
        let (x, y) = match self.corner {
            BadgeCorner::BottomRight => (far, far),
            BadgeCorner::BottomLeft => (near, far),
            BadgeCorner::TopRight => (far, near),
            BadgeCorner::TopLeft => (near, near),
        };
        BadgeGeometry {
            center: (x, y),
            radius,
            outer,
        }
    }
}

/// Where a [`StatusBadge`] is drawn, in pixels from the picture's top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BadgeGeometry {
    /// The dot's centre.
    pub center: (f32, f32),
    /// The dot's radius.
    pub radius: f32,
    /// The radius of the gap round it (cut out or ringed).
    pub outer: f32,
}

/// An SVG drawn as a tray icon's picture, with a tint or a status badge.
#[derive(Clone, Debug)]
pub struct TrayPicture {
    svg: Cow<'static, [u8]>,
    tint: Option<Hsla>,
    badge: Option<StatusBadge>,
}

impl TrayPicture {
    /// An app's logo (or any SVG), drawn in its own colours, fitted to the square and centred.
    pub fn svg(svg: impl Into<Cow<'static, [u8]>>) -> Self {
        TrayPicture {
            svg: svg.into(),
            tint: None,
            badge: None,
        }
    }

    /// One of the embedded icons: an asset path (`icons/lucide/triangle-alert.svg`, what a
    /// theme's icon map gives), a core icon's name (`warning`) or a Lucide icon's name
    /// (`triangle-alert`). They draw in `currentColor` (black): give them a
    /// [`tint`](Self::tint).
    pub fn icon(name: &str) -> Result<Self> {
        let path = if embedded(name).is_some() {
            name.to_string()
        } else if let Some(path) = core_icon_path(name) {
            path
        } else {
            format!("icons/lucide/{name}.svg")
        };
        let bytes = embedded(&path).with_context(|| format!("no embedded icon {name:?}"))?;
        Ok(Self::svg(bytes))
    }

    /// Paints the picture's whole shape in this colour, keeping its transparency: a monochrome
    /// icon in a status colour, or white or black for the taskbar.
    #[must_use]
    pub fn tint(mut self, color: impl Into<Hsla>) -> Self {
        self.tint = Some(color.into());
        self
    }

    /// Adds a status dot of this colour in the bottom-right corner, cut out of the picture.
    #[must_use]
    pub fn badge(self, color: impl Into<Hsla>) -> Self {
        self.status_badge(StatusBadge::new(color))
    }

    /// Adds a status dot drawn as described.
    #[must_use]
    pub fn status_badge(mut self, badge: StatusBadge) -> Self {
        self.badge = Some(badge);
        self
    }

    /// The picture `size` pixels square at `scale` (`render(16, 2.0)` is 32 by 32 pixels).
    pub fn render(&self, size: u32, scale: f32) -> Result<TrayIconImage> {
        self.draw(&self.tree()?, pixels(size, scale))
    }

    /// The picture at each of [`TRAY_SIZES`] at 1x, then at 2x: eight pictures, from 16 to 64
    /// pixels (an installer's `.ico`, or a check of every size).
    pub fn render_all(&self) -> Result<Vec<TrayIconImage>> {
        let tree = self.tree()?;
        TRAY_SCALES
            .iter()
            .flat_map(|scale| TRAY_SIZES.iter().map(move |size| pixels(*size, *scale)))
            .map(|side| self.draw(&tree, side))
            .collect()
    }

    /// The picture at this platform's tray size ([`platform_tray_size`]) at `scale`: the
    /// display's scale when the app knows it, else 2.0, which GPUI scales down cleanly.
    pub fn tray_image(&self, scale: f32) -> Result<TrayIconImage> {
        self.render(platform_tray_size(), scale)
    }

    fn tree(&self) -> Result<usvg::Tree> {
        usvg::Tree::from_data(&self.svg, &usvg::Options::default())
            .map_err(|error| anyhow!("the tray picture's SVG didn't parse: {error}"))
    }

    fn draw(&self, tree: &usvg::Tree, side: u32) -> Result<TrayIconImage> {
        let mut pixmap = tiny_skia::Pixmap::new(side, side)
            .with_context(|| format!("a {side} by {side} tray picture"))?;
        let size = tree.size();
        let fit = side as f32 / size.width().max(size.height());
        let (width, height) = (size.width() * fit, size.height() * fit);
        let transform = tiny_skia::Transform::from_row(
            fit,
            0.0,
            0.0,
            fit,
            (side as f32 - width) / 2.0,
            (side as f32 - height) / 2.0,
        );
        resvg::render(tree, transform, &mut pixmap.as_mut());
        if let Some(tint) = self.tint {
            recolor(&mut pixmap, rgba8(tint));
        }
        if let Some(badge) = &self.badge {
            draw_badge(&mut pixmap, badge, side);
        }
        let straight: Vec<u8> = pixmap
            .pixels()
            .iter()
            .flat_map(|pixel| {
                let color = pixel.demultiply();
                [color.red(), color.green(), color.blue(), color.alpha()]
            })
            .collect();
        TrayIconImage::from_rgba(side, side, straight)
    }
}

/// The side in pixels of a picture `size` square at `scale`.
fn pixels(size: u32, scale: f32) -> u32 {
    ((size as f32) * scale.max(0.0)).round().max(1.0) as u32
}

/// A colour as straight 8-bit RGBA.
fn rgba8(color: Hsla) -> [u8; 4] {
    let Rgba { r, g, b, a } = Rgba::from(color);
    let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
    [byte(r), byte(g), byte(b), byte(a)]
}

/// Paints every pixel `color`, keeping its coverage.
fn recolor(pixmap: &mut tiny_skia::Pixmap, [r, g, b, a]: [u8; 4]) {
    for pixel in pixmap.pixels_mut() {
        let alpha = ((u16::from(pixel.alpha()) * u16::from(a) + 127) / 255) as u8;
        *pixel = tiny_skia::ColorU8::from_rgba(r, g, b, alpha).premultiply();
    }
}

fn draw_badge(pixmap: &mut tiny_skia::Pixmap, badge: &StatusBadge, side: u32) {
    let BadgeGeometry {
        center: (x, y),
        radius,
        outer,
    } = badge.geometry(side);
    let mut gap = tiny_skia::Paint {
        anti_alias: true,
        ..Default::default()
    };
    match badge.ring {
        Some(ring) => {
            let [r, g, b, a] = rgba8(ring);
            // The ring replaces what is under it, so a translucent ring shows no picture.
            if let Some(path) = tiny_skia::PathBuilder::from_circle(x, y, outer) {
                let mut clear = gap.clone();
                clear.blend_mode = tiny_skia::BlendMode::Clear;
                fill(pixmap, &path, &clear);
            }
            gap.set_color_rgba8(r, g, b, a);
        }
        None => gap.blend_mode = tiny_skia::BlendMode::Clear,
    }
    if let Some(path) = tiny_skia::PathBuilder::from_circle(x, y, outer) {
        fill(pixmap, &path, &gap);
    }
    let [r, g, b, a] = rgba8(badge.color);
    let mut dot = tiny_skia::Paint {
        anti_alias: true,
        ..Default::default()
    };
    dot.set_color_rgba8(r, g, b, a);
    if let Some(path) = tiny_skia::PathBuilder::from_circle(x, y, radius) {
        fill(pixmap, &path, &dot);
    }
}

fn fill(pixmap: &mut tiny_skia::Pixmap, path: &tiny_skia::Path, paint: &tiny_skia::Paint) {
    pixmap.fill_path(
        path,
        paint,
        tiny_skia::FillRule::Winding,
        tiny_skia::Transform::identity(),
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: u32 = 0x64af4c;
    const AMBER: u32 = 0xffce2f;
    const RED: u32 = 0xff705d;
    const BLUE: u32 = 0x00a0d0;

    fn rgb_of(color: u32) -> [u8; 3] {
        [(color >> 16) as u8, (color >> 8) as u8, color as u8]
    }

    /// An opaque square logo in `color`.
    fn square(color: u32) -> TrayPicture {
        TrayPicture::svg(
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#{color:06x}"/></svg>"##
            )
            .into_bytes(),
        )
    }

    fn pixel(image: &TrayIconImage, x: u32, y: u32) -> [u8; 4] {
        let offset = ((y * image.width() + x) * 4) as usize;
        image.rgba()[offset..offset + 4].try_into().unwrap()
    }

    fn rgb(pixel: [u8; 4]) -> [u8; 3] {
        [pixel[0], pixel[1], pixel[2]]
    }

    fn every_picture() -> Vec<(u32, f32)> {
        TRAY_SCALES
            .iter()
            .flat_map(|scale| TRAY_SIZES.iter().map(move |size| (*size, *scale)))
            .collect()
    }

    #[test]
    fn a_logo_fills_the_square_at_every_tray_size_and_scale() {
        for (size, scale) in every_picture() {
            let image = square(BLUE).render(size, scale).unwrap();
            let side = pixels(size, scale);
            assert_eq!((image.width(), image.height()), (side, side));
            for chunk in image.rgba().as_chunks::<4>().0 {
                assert_eq!(*chunk, [0x00, 0xa0, 0xd0, 0xff], "{size}@{scale}x");
            }
        }
    }

    #[test]
    fn render_all_gives_the_four_sizes_at_1x_then_2x() {
        let sides: Vec<u32> = square(BLUE)
            .render_all()
            .unwrap()
            .iter()
            .map(|image| image.width())
            .collect();
        assert_eq!(sides, [16, 20, 24, 32, 32, 40, 48, 64]);
        let image = square(BLUE).tray_image(2.0).unwrap();
        assert_eq!(image.width(), platform_tray_size() * 2);
    }

    #[test]
    fn a_wide_logo_is_fitted_and_centred() {
        let wide = TrayPicture::svg(
            &br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><rect width="20" height="10" fill="#fff"/></svg>"##[..],
        );
        let image = wide.render(16, 1.0).unwrap();
        // 16 by 8 in the middle: rows 0 to 3 and 12 to 15 stay transparent.
        for x in 0..16 {
            assert_eq!(pixel(&image, x, 1)[3], 0);
            assert_eq!(pixel(&image, x, 14)[3], 0);
            assert_eq!(pixel(&image, x, 8), [0xff; 4]);
        }
    }

    #[test]
    fn a_tint_recolours_an_icon_and_keeps_its_shape() {
        // Core's `success`: a filled circle with a check cut out of it, in currentColor.
        let picture = TrayPicture::icon("success").unwrap().tint(gpui::rgb(GREEN));
        for (size, scale) in every_picture() {
            let image = picture.render(size, scale).unwrap();
            let side = image.width();
            assert_eq!(
                pixel(&image, 0, 0)[3],
                0,
                "{size}@{scale}x: a corner stays clear"
            );
            // The circle's left side, inside it and away from the check.
            let inside = pixel(&image, side * 7 / 24, side / 2);
            assert_eq!(inside, [0x64, 0xaf, 0x4c, 0xff], "{size}@{scale}x");
            let mut covered = 0;
            for chunk in image.rgba().as_chunks::<4>().0 {
                if chunk[3] >= 128 {
                    covered += 1;
                    for (got, want) in chunk[..3].iter().zip(rgb_of(GREEN)) {
                        assert!(got.abs_diff(want) <= 2, "{size}@{scale}x: {chunk:?}");
                    }
                }
            }
            assert!(covered > (side * side) as usize / 4, "the circle is drawn");
        }
    }

    #[test]
    fn a_lucide_icon_draws_black_until_tinted() {
        let plain = TrayPicture::icon("triangle-alert")
            .unwrap()
            .render(24, 1.0)
            .unwrap();
        let tinted = TrayPicture::icon("icons/lucide/triangle-alert.svg")
            .unwrap()
            .tint(gpui::rgb(AMBER))
            .render(24, 1.0)
            .unwrap();
        let strokes: Vec<usize> = (0..24 * 24)
            .filter(|index| plain.rgba()[index * 4 + 3] == 255)
            .collect();
        assert!(!strokes.is_empty());
        for index in strokes {
            assert_eq!(&plain.rgba()[index * 4..index * 4 + 3], [0, 0, 0]);
            assert_eq!(
                &tinted.rgba()[index * 4..index * 4 + 4],
                [0xff, 0xce, 0x2f, 0xff]
            );
        }
    }

    /// Checks a badged square at every size: the dot in its colour, the gap round it (cut out,
    /// or in the ring's colour) and the picture untouched past it.
    fn check_badge(badge: StatusBadge, dot: u32, gap: Option<[u8; 4]>) {
        for (size, scale) in every_picture() {
            let image = square(BLUE)
                .status_badge(badge)
                .render(size, scale)
                .unwrap();
            let side = image.width();
            let BadgeGeometry {
                center: (cx, cy),
                radius,
                outer,
            } = badge.geometry(side);
            let (mut dots, mut gaps) = (0, 0);
            for y in 0..side {
                for x in 0..side {
                    let distance =
                        ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    let got = pixel(&image, x, y);
                    if distance < radius - 0.75 {
                        dots += 1;
                        assert_eq!(got, [rgb_of(dot)[0], rgb_of(dot)[1], rgb_of(dot)[2], 255]);
                    } else if distance > radius + 0.75 && distance < outer - 0.75 {
                        gaps += 1;
                        match gap {
                            None => assert_eq!(got[3], 0, "{size}@{scale}x: cut out"),
                            Some(ring) => assert_eq!(got, ring, "{size}@{scale}x: the ring"),
                        }
                    } else if distance > outer + 0.75 {
                        assert_eq!(got, [0x00, 0xa0, 0xd0, 0xff], "{size}@{scale}x: the logo");
                    }
                }
            }
            assert!(dots >= 9, "{size}@{scale}x: the dot covers pixels ({dots})");
            if side >= 32 {
                assert!(gaps > 0, "{size}@{scale}x: the gap shows");
            }
        }
    }

    #[test]
    fn a_status_badge_sits_in_the_corner_in_its_token_colour() {
        for colour in [GREEN, AMBER, RED] {
            check_badge(StatusBadge::new(gpui::rgb(colour)), colour, None);
        }
    }

    #[test]
    fn a_ring_paints_the_gap_and_corners_move_the_dot() {
        let ring = StatusBadge::new(gpui::rgb(RED)).ring(gpui::rgb(0x0b0d0f));
        check_badge(ring, RED, Some([0x0b, 0x0d, 0x0f, 0xff]));
        let top_left = StatusBadge::new(gpui::rgb(GREEN)).corner(BadgeCorner::TopLeft);
        check_badge(top_left, GREEN, None);
        let image = square(BLUE).status_badge(top_left).render(32, 1.0).unwrap();
        assert_eq!(rgb(pixel(&image, 8, 8)), rgb_of(GREEN));
        assert_eq!(rgb(pixel(&image, 24, 24)), rgb_of(BLUE));
        let geometry = StatusBadge::new(gpui::rgb(GREEN)).geometry(16);
        assert!((geometry.radius - 3.52).abs() < 0.01 && (geometry.outer - 4.52).abs() < 0.01);
    }

    #[test]
    fn a_tint_and_a_badge_together() {
        let image = TrayPicture::icon("success")
            .unwrap()
            .tint(gpui::white())
            .badge(gpui::rgb(RED))
            .render(32, 1.0)
            .unwrap();
        let geometry = StatusBadge::new(gpui::rgb(RED)).geometry(32);
        let (cx, cy) = geometry.center;
        assert_eq!(
            pixel(&image, cx as u32, cy as u32),
            [0xff, 0x70, 0x5d, 0xff]
        );
        assert_eq!(pixel(&image, 9, 16), [0xff; 4], "the icon is white");
    }

    #[test]
    fn unknown_icons_and_broken_svgs_are_errors() {
        assert!(TrayPicture::icon("no-such-icon").is_err());
        assert!(TrayPicture::svg(&b"<svg"[..]).render(16, 1.0).is_err());
        assert!(TrayPicture::icon("warning").is_ok(), "a core name");
        assert!(TrayPicture::icon("x").is_ok(), "a Lucide name");
    }
}
