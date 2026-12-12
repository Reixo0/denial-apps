//! What the user draws, kept as lines in picture pixels and painted onto a
//! layer of its own the size of the screenshot, so the eraser clears only
//! the drawing and the saved file is the same pixels as the screen. The
//! layer is shown as tiles; a stroke re-uploads only the tiles it touched.

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{RenderImage, Window};
use image::{Frame, RgbaImage};
use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, Point, Rect, Stroke, Transform,
};

/// Tile side in picture pixels.
pub const TILE: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pen,
    Highlighter,
    Eraser,
}

/// One line: its points and, for the pen, the width at each.
#[derive(Clone, Debug)]
pub struct Line {
    pub kind: Kind,
    pub color: [u8; 3],
    pub points: Vec<Point>,
    pub widths: Vec<f32>,
}

/// Markup's highlighter: its colour at this alpha.
const HIGHLIGHTER_ALPHA: f32 = 0.2;

impl Line {
    pub fn new(kind: Kind, color: [u8; 3], at: Point, width: f32) -> Self {
        Self {
            kind,
            color,
            points: vec![at],
            widths: vec![width],
        }
    }

    fn paint(&self) -> Paint<'static> {
        let [r, g, b] = self.color;
        let mut paint = Paint::default();
        match self.kind {
            Kind::Pen => {
                paint.set_color_rgba8(r, g, b, 255);
                paint.anti_alias = true;
            }
            Kind::Eraser => {
                paint.set_color_rgba8(0, 0, 0, 255);
                paint.blend_mode = BlendMode::Clear;
                paint.anti_alias = true;
            }
            Kind::Highlighter => {
                paint.set_color_rgba8(r, g, b, (HIGHLIGHTER_ALPHA * 255.0).round() as u8);
                // Neighbouring pieces share edges: without smoothing no
                // pixel is covered twice, so only where the line crosses
                // itself does it get stronger (Ink's accumulating overlap).
                paint.anti_alias = false;
            }
        }
        paint
    }
}

fn direction(a: Point, b: Point) -> Point {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = (dx * dx + dy * dy).sqrt();
    if length == 0.0 {
        Point::from_xy(1.0, 0.0)
    } else {
        Point::from_xy(dx / length, dy / length)
    }
}

/// The drawing layer and its tiles.
pub struct Layer {
    pub pixmap: Pixmap,
    tiles: Vec<Option<Arc<RenderImage>>>,
    dirty: HashSet<usize>,
    columns: u32,
    rows: u32,
    /// How many points of the live line are painted.
    painted: usize,
}

impl Layer {
    pub fn new(width: u32, height: u32) -> Self {
        let columns = width.div_ceil(TILE);
        let rows = height.div_ceil(TILE);
        Self {
            pixmap: Pixmap::new(width, height).expect("layer size"),
            tiles: vec![None; (columns * rows) as usize],
            dirty: HashSet::new(),
            columns,
            rows,
            painted: 0,
        }
    }

    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    fn mark(&mut self, left: f32, top: f32, right: f32, bottom: f32) {
        let clamp = |v: f32, max: u32| (v.max(0.0) as u32 / TILE).min(max - 1);
        let (c0, c1) = (clamp(left, self.columns), clamp(right, self.columns));
        let (r0, r1) = (clamp(top, self.rows), clamp(bottom, self.rows));
        for row in r0..=r1 {
            for column in c0..=c1 {
                self.dirty.insert((row * self.columns + column) as usize);
            }
        }
    }

    fn mark_all(&mut self) {
        self.dirty.extend(0..self.tiles.len());
    }

    /// Paints every line again, as after an undo.
    pub fn repaint(&mut self, lines: &[Arc<Line>]) {
        self.pixmap.fill(Color::TRANSPARENT);
        for line in lines {
            self.painted = 0;
            self.extend(line);
            self.finish(line);
        }
        self.painted = 0;
        self.mark_all();
    }

    /// Starts a live line.
    pub fn begin(&mut self) {
        self.painted = 0;
    }

    /// Paints what is new in the live line. The highlighter waits one point,
    /// so each piece is painted once with its final edges.
    pub fn extend(&mut self, line: &Line) {
        let n = line.points.len();
        match line.kind {
            Kind::Pen | Kind::Eraser => {
                let paint = line.paint();
                if self.painted == 0 {
                    self.dot(line, &paint);
                    self.painted = 1;
                }
                while self.painted < n {
                    let i = self.painted;
                    let width = (line.widths[i - 1] + line.widths[i]) / 2.0;
                    self.segment(line.points[i - 1], line.points[i], width, &paint);
                    self.painted += 1;
                }
            }
            Kind::Highlighter => {
                // `painted` counts pieces here. Piece i (point i-1 to i)
                // needs point i+1 for the edge at its end.
                while self.painted + 2 < n {
                    self.highlighter_piece(line, self.painted + 1);
                    self.painted += 1;
                }
            }
        }
    }

    /// Paints the live line's last piece, when the finger lifts.
    pub fn finish(&mut self, line: &Line) {
        if line.kind != Kind::Highlighter {
            self.extend(line);
            return;
        }
        let n = line.points.len();
        if n == 1 {
            let half = line.widths[0] / 2.0;
            let at = line.points[0];
            if let Some(rect) = Rect::from_xywh(at.x - half, at.y - half, half * 2.0, half * 2.0) {
                self.pixmap
                    .fill_rect(rect, &line.paint(), Transform::identity(), None);
                self.mark(at.x - half, at.y - half, at.x + half, at.y + half);
            }
            return;
        }
        while self.painted + 1 < n {
            self.highlighter_piece(line, self.painted + 1);
            self.painted += 1;
        }
    }

    fn dot(&mut self, line: &Line, paint: &Paint) {
        let at = line.points[0];
        let radius = line.widths[0] / 2.0;
        if let Some(path) = PathBuilder::from_circle(at.x, at.y, radius.max(0.5)) {
            self.pixmap
                .fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
            self.mark(at.x - radius, at.y - radius, at.x + radius, at.y + radius);
        }
    }

    fn segment(&mut self, a: Point, b: Point, width: f32, paint: &Paint) {
        let mut builder = PathBuilder::new();
        builder.move_to(a.x, a.y);
        builder.line_to(b.x, b.y);
        let Some(path) = builder.finish() else { return };
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, paint, &stroke, Transform::identity(), None);
        let half = width / 2.0 + 1.0;
        self.mark(
            a.x.min(b.x) - half,
            a.y.min(b.y) - half,
            a.x.max(b.x) + half,
            a.y.max(b.y) + half,
        );
    }

    /// The edge points at point `i`: across the line, half the width each
    /// way, the ends pushed half the width out (square ends).
    fn edges(line: &Line, i: usize) -> (Point, Point) {
        let points = &line.points;
        let n = points.len();
        let half = line.widths[0] / 2.0;
        let d = if i == 0 {
            direction(points[0], points[1])
        } else if i == n - 1 {
            direction(points[n - 2], points[n - 1])
        } else {
            direction(points[i - 1], points[i + 1])
        };
        let mut p = points[i];
        if i == 0 {
            p = Point::from_xy(p.x - d.x * half, p.y - d.y * half);
        } else if i == n - 1 {
            p = Point::from_xy(p.x + d.x * half, p.y + d.y * half);
        }
        let normal = Point::from_xy(-d.y * half, d.x * half);
        (
            Point::from_xy(p.x + normal.x, p.y + normal.y),
            Point::from_xy(p.x - normal.x, p.y - normal.y),
        )
    }

    /// The piece from point i-1 to point i.
    fn highlighter_piece(&mut self, line: &Line, i: usize) {
        let (l0, r0) = Self::edges(line, i - 1);
        let (l1, r1) = Self::edges(line, i);
        let mut builder = PathBuilder::new();
        builder.move_to(l0.x, l0.y);
        builder.line_to(r0.x, r0.y);
        builder.line_to(r1.x, r1.y);
        builder.line_to(l1.x, l1.y);
        builder.close();
        let Some(path) = builder.finish() else { return };
        self.pixmap.fill_path(
            &path,
            &line.paint(),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        let xs = [l0.x, r0.x, l1.x, r1.x];
        let ys = [l0.y, r0.y, l1.y, r1.y];
        let min = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min);
        let max = |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max);
        self.mark(min(xs) - 1.0, min(ys) - 1.0, max(xs) + 1.0, max(ys) + 1.0);
    }

    /// The tiles as images, rebuilding the dirty ones: (column, row, image),
    /// empty tiles left out.
    pub fn tiles(&mut self, window: &mut Window) -> Vec<(u32, u32, Arc<RenderImage>)> {
        for index in std::mem::take(&mut self.dirty) {
            let column = index as u32 % self.columns;
            let row = index as u32 / self.columns;
            let image = self.tile_image(column, row);
            if let Some(old) = std::mem::replace(&mut self.tiles[index], image) {
                let _ = window.drop_image(old);
            }
        }
        self.tiles
            .iter()
            .enumerate()
            .filter_map(|(index, tile)| {
                let tile = tile.clone()?;
                Some((
                    index as u32 % self.columns,
                    index as u32 / self.columns,
                    tile,
                ))
            })
            .collect()
    }

    /// A tile as GPUI's straight-alpha BGRA, or None when it is empty.
    fn tile_image(&self, column: u32, row: u32) -> Option<Arc<RenderImage>> {
        let x0 = column * TILE;
        let y0 = row * TILE;
        let width = TILE.min(self.width() - x0);
        let height = TILE.min(self.height() - y0);
        let mut bgra = Vec::with_capacity((width * height * 4) as usize);
        let mut any = false;
        let pixels = self.pixmap.pixels();
        for y in y0..y0 + height {
            for x in x0..x0 + width {
                let pixel = pixels[(y * self.width() + x) as usize];
                if pixel.alpha() == 0 {
                    bgra.extend_from_slice(&[0, 0, 0, 0]);
                    continue;
                }
                any = true;
                let c = pixel.demultiply();
                bgra.extend_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
            }
        }
        any.then(|| {
            Arc::new(RenderImage::new([Frame::new(
                RgbaImage::from_raw(width, height, bgra).expect("tile size"),
            )]))
        })
    }

    /// Drops every tile image, when the window closes.
    pub fn release(&mut self, window: &mut Window) {
        for tile in self.tiles.iter_mut() {
            if let Some(old) = tile.take() {
                let _ = window.drop_image(old);
            }
        }
    }
}
