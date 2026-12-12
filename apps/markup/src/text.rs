//! Markup's text: six fonts, a line or more of centred text in one colour,
//! placed on the picture and moved, sized and turned there. A placed text is
//! drawn from its font's outlines with tiny-skia, the same way on screen and
//! into the saved file; the field it is typed in is GPUI's.

use std::borrow::Cow;
use std::sync::Arc;

use gpui::{App, Font, FontWeight, RenderImage, font};
use image::{Frame, RgbaImage};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Point, Transform};

pub struct Face {
    family: &'static str,
    weight: FontWeight,
    data: &'static [u8],
}

/// Markup's fonts, in its order.
pub const FACES: [Face; 6] = [
    Face {
        // Modern
        family: "Roboto",
        weight: FontWeight::MEDIUM,
        data: include_bytes!("../fonts/Roboto-Medium.ttf"),
    },
    Face {
        // Bold
        family: "Anton",
        weight: FontWeight::NORMAL,
        data: include_bytes!("../fonts/Anton-Regular.ttf"),
    },
    Face {
        // Bubbly
        family: "Bungee",
        weight: FontWeight::NORMAL,
        data: include_bytes!("../fonts/Bungee-Regular.ttf"),
    },
    Face {
        // Soft
        family: "Pacifico",
        weight: FontWeight::NORMAL,
        data: include_bytes!("../fonts/Pacifico-Regular.ttf"),
    },
    Face {
        // Script
        family: "Petit Formal Script",
        weight: FontWeight::NORMAL,
        data: include_bytes!("../fonts/PetitFormalScript-Regular.ttf"),
    },
    Face {
        // Classic
        family: "Playfair Display SC",
        weight: FontWeight::NORMAL,
        data: include_bytes!("../fonts/PlayfairDisplaySC-Regular.ttf"),
    },
];

impl Face {
    pub fn font(&self) -> Font {
        Font {
            weight: self.weight,
            ..font(self.family)
        }
    }
}

/// Hands the fonts to GPUI, for the field and the font buttons.
pub fn register(cx: &mut App) {
    let fonts = FACES.iter().map(|face| Cow::Borrowed(face.data)).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("denial-markup: fonts: {error}");
    }
}

/// Markup's text size on screen at the fitted view, dp (measured: caps of
/// Playfair Display SC 64 px tall at 2.925 px/dp).
pub const SIZE: f32 = 32.0;

/// A placed text. Sizes and places are in picture pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub content: String,
    pub face: usize,
    pub color: u32,
    /// The centre of the text.
    pub x: f32,
    pub y: f32,
    /// The font size.
    pub size: f32,
    /// Turned clockwise, radians.
    pub angle: f32,
}

/// One laid-out line: its glyphs and their pen positions, in font units.
struct Line {
    glyphs: Vec<(ttf_parser::GlyphId, f32)>,
    width: f32,
}

struct Layout {
    lines: Vec<Line>,
    /// Font units per line.
    line_height: f32,
    ascender: f32,
    units: f32,
}

fn layout(face: &ttf_parser::Face, content: &str) -> Layout {
    let lines = content
        .split('\n')
        .map(|line| {
            let mut x = 0.0;
            let mut glyphs = Vec::new();
            for c in line.chars() {
                let id = face.glyph_index(c).unwrap_or(ttf_parser::GlyphId(0));
                glyphs.push((id, x));
                x += face.glyph_hor_advance(id).unwrap_or(0) as f32;
            }
            Line { glyphs, width: x }
        })
        .collect();
    let ascender = face.ascender() as f32;
    let line_height = ascender - face.descender() as f32 + face.line_gap() as f32;
    Layout {
        lines,
        line_height,
        ascender,
        units: face.units_per_em() as f32,
    }
}

struct Outline<'a>(&'a mut PathBuilder);

impl ttf_parser::OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, -y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, -y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, -y1, x, -y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, -y1, x2, -y2, x, -y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

impl Text {
    fn face(&self) -> ttf_parser::Face<'static> {
        ttf_parser::Face::parse(FACES[self.face].data, 0).expect("bundled font")
    }

    /// Half the width and height of the text block, unturned.
    pub fn half_extent(&self) -> (f32, f32) {
        let face = self.face();
        let layout = layout(&face, &self.content);
        let scale = self.size / layout.units;
        let width = layout.lines.iter().map(|l| l.width).fold(0.0, f32::max);
        (
            width * scale / 2.0,
            layout.line_height * layout.lines.len() as f32 * scale / 2.0,
        )
    }

    /// Whether picture point `p` is on the text, with `slop` to spare.
    pub fn contains(&self, p: Point, slop: f32) -> bool {
        let (dx, dy) = (p.x - self.x, p.y - self.y);
        let (sin, cos) = self.angle.sin_cos();
        // Turn the point back by the text's angle.
        let (u, v) = (dx * cos + dy * sin, -dx * sin + dy * cos);
        let (w, h) = self.half_extent();
        u.abs() <= w + slop && v.abs() <= h + slop
    }

    /// Fills the text into `pixmap`, whose (0, 0) is picture point `origin`.
    pub fn draw(&self, pixmap: &mut Pixmap, origin: (f32, f32)) {
        let face = self.face();
        let layout = layout(&face, &self.content);
        let scale = self.size / layout.units;
        let block = layout.line_height * layout.lines.len() as f32;
        let mut builder = PathBuilder::new();
        for (row, line) in layout.lines.iter().enumerate() {
            // Each line centred; font units, y down, the block's centre at 0.
            let left = -line.width / 2.0;
            let baseline = -block / 2.0 + row as f32 * layout.line_height + layout.ascender;
            for &(id, x) in &line.glyphs {
                let mut glyph = PathBuilder::new();
                if face.outline_glyph(id, &mut Outline(&mut glyph)).is_some()
                    && let Some(path) = glyph.finish()
                    && let Some(path) =
                        path.transform(Transform::from_translate(left + x, baseline))
                {
                    builder.push_path(&path);
                }
            }
        }
        let Some(path) = builder.finish() else { return };
        let [r, g, b] = [
            (self.color >> 16) as u8,
            (self.color >> 8) as u8,
            self.color as u8,
        ];
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, 255);
        paint.anti_alias = true;
        let transform = Transform::from_scale(scale, scale)
            .post_rotate(self.angle.to_degrees())
            .post_translate(self.x - origin.0, self.y - origin.1);
        pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
    }

    /// The text drawn at `pixels` per picture pixel, as an image, and the
    /// picture rectangle it covers (left, top, width, height).
    pub fn image(&self, pixels: f32) -> Option<(Arc<RenderImage>, [f32; 4])> {
        let (w, h) = self.half_extent();
        let (sin, cos) = self.angle.sin_cos();
        // The turned block's bounds, with room for overhangs (script
        // swashes run past their advances).
        let pad = self.size * 0.4;
        let half_w = w * cos.abs() + h * sin.abs() + pad;
        let half_h = w * sin.abs() + h * cos.abs() + pad;
        let (left, top) = (self.x - half_w, self.y - half_h);
        let width = ((half_w * 2.0 * pixels).ceil() as u32).clamp(1, 8192);
        let height = ((half_h * 2.0 * pixels).ceil() as u32).clamp(1, 8192);
        let mut pixmap = Pixmap::new(width, height)?;
        let mut scaled = self.clone();
        scaled.x = (self.x - left) * pixels;
        scaled.y = (self.y - top) * pixels;
        scaled.size = self.size * pixels;
        scaled.draw(&mut pixmap, (0.0, 0.0));
        let mut bgra = Vec::with_capacity((width * height * 4) as usize);
        for pixel in pixmap.pixels() {
            let c = pixel.demultiply();
            bgra.extend_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
        }
        let image = Arc::new(RenderImage::new([Frame::new(RgbaImage::from_raw(
            width, height, bgra,
        )?)]));
        Some((image, [left, top, half_w * 2.0, half_h * 2.0]))
    }
}
