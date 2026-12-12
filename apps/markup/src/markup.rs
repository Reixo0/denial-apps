//! The editor window, laid out as Android's Markup measured on the Android
//! 17 emulator at the phone's size: a Save pill and undo, redo, delete and
//! share along the top; the screenshot in the middle; Crop, Text, Pen,
//! Highlighter and Eraser along the bottom, with a colour row over them for
//! the pen and highlighter. One finger draws or crops, two pinch to zoom.
//! Save writes an edited copy beside the screenshot; Back drops the edits.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use denial_look::Look;
use denial_look::mobile::GESTURE_INSET;
use denial_look_gpui::input::TextInput;
use denial_look_gpui::{Icon, color, dp, icon, solid};
use gpui::{
    ClickEvent, Context, DispatchPhase, Entity, FocusHandle, Focusable, FontWeight, Hsla,
    PathBuilder, Pixels, RenderImage, Stateful, Subscription, TextRun, TouchEvent, TouchId,
    TouchPhase, Window, actions, canvas, div, img, point, prelude::*, px, relative,
};
use image::{Frame, RgbaImage};
use tiny_skia::{Pixmap, PixmapPaint, Point, Transform};

use crate::icons::{Glyph, glyph};
use crate::ink::{Kind, Layer, Line, TILE};
use crate::text::{self, FACES, Text};

actions!(markup, [Back]);

/// The phone theme's Monet roles the editor wears, as Denial's shell passes
/// them; the defaults are Markup's own dark colours on the emulator.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    surface: u32,
    container: u32,
    on_surface: u32,
    primary: u32,
    on_primary: u32,
    selected: u32,
    on_selected: u32,
    outline: u32,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            surface: 0x17191F,
            container: 0x23262E,
            on_surface: 0xE2E2E9,
            primary: 0xB8C6EE,
            on_primary: 0x213058,
            selected: 0xCED4EB,
            on_selected: 0x171C2B,
            outline: 0x8E9099,
        }
    }
}

impl Colors {
    /// `role=rrggbb` pairs, comma separated, with Material role names.
    pub fn parse(&mut self, list: &str) {
        for pair in list.split(',') {
            let Some((role, hex)) = pair.split_once('=') else {
                continue;
            };
            let Ok(value) = u32::from_str_radix(hex.trim_start_matches('#'), 16) else {
                continue;
            };
            let value = value & 0xFFFFFF;
            match role {
                "surface" => self.surface = value,
                "surfaceContainer" => self.container = value,
                "onSurface" => self.on_surface = value,
                "primary" => self.primary = value,
                "onPrimary" => self.on_primary = value,
                "secondaryFixed" => self.selected = value,
                "onSecondaryFixed" => self.on_selected = value,
                "outline" => self.outline = value,
                _ => {}
            }
        }
    }
}

/// Markup's colours, in its order (measured from the swatches).
const PALETTE: [(&str, u32); 7] = [
    ("Black", 0x000000),
    ("Red", 0xFF5252),
    ("Yellow", 0xFFC400),
    ("Green", 0x00E676),
    ("Blue", 0x00B0FF),
    ("Purple", 0xD500F9),
    ("White", 0xFAFAFA),
];

/// The top bar: 48 dp buttons and 4 dp under them.
const TOP_BAR: f32 = 52.0;
/// The tool buttons' row, over the gesture zone.
const TOOL_ROW: f32 = 48.0;
/// Room around the picture, dp.
const MARGIN: f32 = 16.0;
/// Pinch zooms up to this many times the fitted size.
const MAX_ZOOM: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Crop,
    Text,
    Pen,
    Highlighter,
    Eraser,
}

/// A rectangle in picture pixels: left, top, right, bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Crop {
    l: f32,
    t: f32,
    r: f32,
    b: f32,
}

impl Crop {
    fn width(&self) -> f32 {
        self.r - self.l
    }
    fn height(&self) -> f32 {
        self.b - self.t
    }
    fn contains(&self, p: Point) -> bool {
        p.x >= self.l && p.x <= self.r && p.y >= self.t && p.y <= self.b
    }
}

/// One step of the undo history.
#[derive(Clone)]
struct Edit {
    lines: Vec<Arc<Line>>,
    texts: Vec<Arc<Text>>,
    crop: Crop,
}

/// Picture pixels to window: `window = offset + picture * scale`.
#[derive(Clone, Copy, Debug)]
struct View {
    scale: f32,
    x: f32,
    y: f32,
}

impl View {
    fn to_window(&self, p: Point) -> (f32, f32) {
        (self.x + p.x * self.scale, self.y + p.y * self.scale)
    }
    fn to_picture(&self, x: f32, y: f32) -> Point {
        Point::from_xy((x - self.x) / self.scale, (y - self.y) / self.scale)
    }
}

struct Pinch {
    from: View,
    mid: (f32, f32),
    distance: f32,
    /// The fingers' angle when it started.
    angle: f32,
    /// A text being sized and turned (its index, as it was), instead of
    /// the view.
    text: Option<(usize, Text)>,
}

/// A text the finger holds: its index and where it is now.
struct Held {
    index: usize,
    text: Text,
    start: Point,
    from: (f32, f32),
    moved: bool,
}

/// The text being typed: which placed text it edits, or where a new one
/// goes, and its font and colour.
struct Typing {
    index: Option<usize>,
    face: usize,
    color: u32,
    x: f32,
    y: f32,
    size: f32,
    angle: f32,
}

/// Picture text drawn for the screen, kept while it stays the same.
struct Drawn {
    text: Text,
    pixels: f32,
    image: Arc<RenderImage>,
    rect: [f32; 4],
}

/// Markup's text panel: the font row and the colour row, dp.
const FONT_ROW: f32 = 60.0;
const COLOR_ROW: f32 = 48.0;
/// The typed line's centre sits this far above the keyboard, dp (Markup).
const TYPING_LIFT: f32 = 168.0;
/// The keyboard's height before it has said, dp (Gboard on the emulator).
const KEYBOARD_GUESS: f32 = 334.0;

/// Opening: the preview's picture grows into place while the editor fades
/// in over what was on screen (Android's shared-element launch from the
/// screenshot preview, measured ~300 ms at the phone's 0.75 animator scale).
const OPEN_MS: f32 = 300.0;
/// Closing: the window slides down off the screen (measured ~150 ms).
const CLOSE_MS: f32 = 150.0;
/// A text flies to the typing spot and back.
const FLIGHT_MS: f32 = 250.0;
/// A moved text keeps its frame this long after the finger lifts, then
/// fades it out, ms.
const FRAME_HOLD_MS: f32 = 800.0;
const FRAME_FADE_MS: f32 = 150.0;
/// The frame around a held text: room around the text, its corner radius
/// and the close button's diameter, dp (measured on the emulator).
const FRAME_PAD_X: f32 = 16.0;
const FRAME_PAD_Y: f32 = 14.0;
const FRAME_RADIUS: f32 = 5.5;
const CLOSE_SIZE: f32 = 20.0;

fn decelerate(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn accelerate(t: f32) -> f32 {
    t.clamp(0.0, 1.0).powi(2)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn since_ms(start: Instant) -> f32 {
    start.elapsed().as_secs_f32() * 1000.0
}

/// A text image flying between two window rectangles.
struct Flight {
    image: Arc<RenderImage>,
    from: [f32; 4],
    to: [f32; 4],
    start: Instant,
    /// The placed text it lands on, hidden until it has.
    landing: Option<usize>,
}

/// A held or just moved text, framed, with its close button.
struct Selection {
    index: usize,
    /// When the finger lifted; None while it holds the text.
    released: Option<Instant>,
}

const LEFT: u8 = 1;
const TOP: u8 = 2;
const RIGHT: u8 = 4;
const BOTTOM: u8 = 8;
const WHOLE: u8 = 15;

pub struct Markup {
    path: PathBuf,
    focus_handle: FocusHandle,
    colors: Colors,
    picture: Pixmap,
    picture_image: Arc<RenderImage>,
    layer: Layer,
    history: Vec<Edit>,
    at: usize,
    tool: Tool,
    palette_open: bool,
    pen_color: u32,
    highlighter_color: u32,
    /// The line being drawn and when its last point came.
    live: Option<Line>,
    last_time: Instant,
    fingers: HashMap<TouchId, (f32, f32)>,
    drawing_finger: Option<TouchId>,
    pinch: Option<Pinch>,
    /// A pinched view; None fits the picture.
    zoom: Option<View>,
    cropping: Option<Crop>,
    crop_edges: u8,
    crop_start: Point,
    crop_from: Crop,
    /// The window's size at the last frame, logical pixels.
    viewport: (f32, f32),
    saving: bool,
    font: gpui::Font,
    field: Entity<TextInput>,
    typing: Option<Typing>,
    text_face: usize,
    text_color: u32,
    held: Option<Held>,
    /// A tap on the picture with the Text tool, not yet a drag.
    tap_new: Option<(f32, f32)>,
    drawn: Vec<Drawn>,
    keyboard: f32,
    /// The preview's picture rectangle in the window, while opening.
    opening: Option<([f32; 4], Instant)>,
    closing: Option<Instant>,
    flight: Option<Flight>,
    selection: Option<Selection>,
    _subscriptions: Vec<Subscription>,
}

impl Markup {
    pub fn new(
        path: PathBuf,
        picture: Pixmap,
        colors: Colors,
        from: Option<[f32; 4]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let look = Look::load();
        let field = cx.new(|cx| {
            let mut field = TextInput::new("", &look, 6, cx);
            field.set_size(dp(text::SIZE), dp(text::SIZE * 1.25), cx);
            // Android's cursor: colorControlActivated, the theme's primary.
            field.set_accent(colors.primary, cx);
            field
        });
        let mut subscriptions = Vec::new();
        // Denial reports the keyboard instead of lifting the window.
        if window.handle_keyboard_inset() {
            subscriptions.push(cx.observe_keyboard_inset(window, |this, window, cx| {
                let height = f32::from(window.keyboard_inset().height);
                // The keyboard put away (Back) ends the typing, as in Markup.
                if height == 0.0 && this.keyboard > 0.0 && this.typing.is_some() {
                    this.finish_typing(window, cx);
                }
                this.keyboard = height;
                cx.notify();
            }));
        }
        let (width, height) = (picture.width(), picture.height());
        let mut bgra = Vec::with_capacity((width * height * 4) as usize);
        for pixel in picture.pixels() {
            let c = pixel.demultiply();
            bgra.extend_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
        }
        let picture_image = Arc::new(RenderImage::new([Frame::new(
            RgbaImage::from_raw(width, height, bgra).expect("picture size"),
        )]));
        let full = Crop {
            l: 0.0,
            t: 0.0,
            r: width as f32,
            b: height as f32,
        };
        Self {
            path,
            focus_handle: cx.focus_handle(),
            colors,
            layer: Layer::new(width, height),
            picture,
            picture_image,
            history: vec![Edit {
                lines: Vec::new(),
                texts: Vec::new(),
                crop: full,
            }],
            at: 0,
            tool: Tool::Crop,
            palette_open: false,
            pen_color: PALETTE[4].1,
            highlighter_color: PALETTE[2].1,
            live: None,
            last_time: Instant::now(),
            fingers: HashMap::new(),
            drawing_finger: None,
            pinch: None,
            zoom: None,
            cropping: None,
            crop_edges: 0,
            crop_start: Point::zero(),
            crop_from: full,
            viewport: (540.0, 1100.0),
            saving: false,
            font: gpui::font(look.font_family(&cx.text_system().all_font_names())),
            field,
            typing: None,
            text_face: 0,
            text_color: PALETTE[6].1,
            held: None,
            tap_new: None,
            drawn: Vec::new(),
            keyboard: 0.0,
            opening: from.map(|rect| (rect, Instant::now())),
            closing: None,
            flight: None,
            selection: None,
            _subscriptions: subscriptions,
        }
    }

    fn current(&self) -> &Edit {
        &self.history[self.at]
    }

    fn full(&self) -> Crop {
        Crop {
            l: 0.0,
            t: 0.0,
            r: self.picture.width() as f32,
            b: self.picture.height() as f32,
        }
    }

    fn dp1() -> f32 {
        f32::from(dp(1.0))
    }

    // ---- Where things sit. ----

    /// Where the picture may sit, in window pixels.
    fn area(&self) -> (f32, f32, f32, f32) {
        let d = Self::dp1();
        let top = TOP_BAR * d;
        let bottom = self.viewport.1 - TOOL_ROW * d - GESTURE_INSET;
        let m = MARGIN * d;
        (m, top + m, self.viewport.0 - m, bottom - m)
    }

    /// The fitted view: the crop (or, while cropping, the whole picture)
    /// fitted into the area and centred.
    fn fitted(&self) -> View {
        let shown = if self.tool == Tool::Crop {
            self.full()
        } else {
            self.current().crop
        };
        let (l, t, r, b) = self.area();
        let scale = ((r - l) / shown.width())
            .min((b - t) / shown.height())
            .max(0.001);
        let x = l + ((r - l) - shown.width() * scale) / 2.0 - shown.l * scale;
        let y = t + ((b - t) - shown.height() * scale) / 2.0 - shown.t * scale;
        View { scale, x, y }
    }

    fn view(&self) -> View {
        let view = self.zoom.unwrap_or_else(|| self.fitted());
        match self.opening {
            Some((from, start)) => {
                // From the preview's rectangle, which shows the whole
                // picture, to the fitted view.
                let t = decelerate(since_ms(start) / OPEN_MS);
                let scale = from[2] / self.picture.width() as f32;
                View {
                    scale: lerp(scale, view.scale, t),
                    x: lerp(from[0], view.x, t),
                    y: lerp(from[1], view.y, t),
                }
            }
            None => view,
        }
    }

    /// How far the opening has come, 1 when open.
    fn opened(&self) -> f32 {
        self.opening
            .map_or(1.0, |(_, start)| decelerate(since_ms(start) / OPEN_MS))
    }

    /// The window rectangle of picture rectangle `rect`.
    fn on_screen(&self, rect: [f32; 4]) -> [f32; 4] {
        let view = self.view();
        let (x, y) = view.to_window(Point::from_xy(rect[0], rect[1]));
        [x, y, rect[2] * view.scale, rect[3] * view.scale]
    }

    /// Where the typed line's centre sits: Markup's distance above the
    /// keyboard, under the text panel.
    fn typing_centre(&self) -> f32 {
        let d = Self::dp1();
        let keyboard = if self.keyboard > 0.0 {
            self.keyboard
        } else {
            KEYBOARD_GUESS * d
        };
        (self.viewport.1 - keyboard - TYPING_LIFT * d).max((FONT_ROW + COLOR_ROW + 40.0) * d)
    }

    /// Where text `text`'s image (covering picture rect `rect`) shows while
    /// it is typed: centred on the typing spot at Markup's typing size.
    fn typing_rect(&self, text: &Text, rect: [f32; 4]) -> [f32; 4] {
        let k = f32::from(dp(text::SIZE)) / text.size;
        let (w, h) = (rect[2] * k, rect[3] * k);
        // The image's centre is the text's centre.
        let (cx, cy) = ((text.x - rect[0]) * k, (text.y - rect[1]) * k);
        [self.viewport.0 / 2.0 - cx, self.typing_centre() - cy, w, h]
    }

    fn inside(&self, x: f32, y: f32) -> bool {
        let d = Self::dp1();
        let top = TOP_BAR * d;
        let mut bottom = self.viewport.1 - TOOL_ROW * d - GESTURE_INSET;
        if self.palette_open && self.drawing_tool() {
            bottom -= 65.0 * d;
        }
        x >= 0.0 && x <= self.viewport.0 && y >= top && y <= bottom
    }

    fn drawing_tool(&self) -> bool {
        matches!(self.tool, Tool::Pen | Tool::Highlighter)
    }

    // ---- Touch. ----

    fn touch(&mut self, event: &TouchEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = (f32::from(event.position.x), f32::from(event.position.y));
        match event.phase {
            TouchPhase::Started => {
                if self.saving
                    || self.closing.is_some()
                    || self.opening.is_some()
                    || self.typing.is_some()
                    || !self.inside(at.0, at.1)
                {
                    return;
                }
                if let Some(index) = self.close_button_hit(at) {
                    // The frame's close button removes the text.
                    self.held = None;
                    self.selection = None;
                    if self
                        .pinch
                        .as_ref()
                        .is_some_and(|pinch| pinch.text.is_some())
                    {
                        self.pinch = None;
                    }
                    self.drawing_finger = None;
                    self.replace_text(index, None);
                    cx.notify();
                    return;
                }
                self.fingers.insert(event.id, at);
                match self.fingers.len() {
                    1 => {
                        self.drawing_finger = Some(event.id);
                        self.down(at);
                    }
                    2 => {
                        // A second finger: not a line but a pinch, of the
                        // text the first finger holds or else of the view.
                        let text = self.held.take().map(|held| (held.index, held.text));
                        self.cancel();
                        self.tap_new = None;
                        self.drawing_finger = None;
                        let mut points = self.fingers.values().copied();
                        let (a, b) = (points.next().unwrap(), points.next().unwrap());
                        self.pinch = Some(Pinch {
                            from: self.view(),
                            mid: ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
                            distance: ((a.0 - b.0).hypot(a.1 - b.1)).max(1.0),
                            angle: (b.1 - a.1).atan2(b.0 - a.0),
                            text,
                        });
                    }
                    _ => {}
                }
            }
            TouchPhase::Moved => {
                if !self.fingers.contains_key(&event.id) {
                    return;
                }
                self.fingers.insert(event.id, at);
                if let Some(pinch) = &self.pinch {
                    if self.fingers.len() >= 2 {
                        let mut points = self.fingers.values().copied();
                        let (a, b) = (points.next().unwrap(), points.next().unwrap());
                        let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                        let distance = (a.0 - b.0).hypot(a.1 - b.1).max(1.0);
                        if let Some((index, from)) = &pinch.text {
                            let view = self.view();
                            let mut text = from.clone();
                            let d = Self::dp1() / view.scale;
                            text.size =
                                (from.size * distance / pinch.distance).clamp(10.0 * d, 400.0 * d);
                            let turn = (b.1 - a.1).atan2(b.0 - a.0) - pinch.angle;
                            text.angle = from.angle + turn;
                            text.x = from.x + (mid.0 - pinch.mid.0) / view.scale;
                            text.y = from.y + (mid.1 - pinch.mid.1) / view.scale;
                            self.selection = Some(Selection {
                                index: *index,
                                released: None,
                            });
                            self.held = Some(Held {
                                index: *index,
                                start: Point::zero(),
                                from: (text.x, text.y),
                                text,
                                moved: true,
                            });
                            cx.notify();
                            return;
                        }
                        let fitted = self.fitted().scale;
                        let scale = (pinch.from.scale * distance / pinch.distance)
                            .clamp(fitted, fitted * MAX_ZOOM);
                        let ratio = scale / pinch.from.scale;
                        self.zoom = Some(View {
                            scale,
                            x: mid.0 - (pinch.mid.0 - pinch.from.x) * ratio,
                            y: mid.1 - (pinch.mid.1 - pinch.from.y) * ratio,
                        });
                    }
                } else if self.drawing_finger == Some(event.id) {
                    self.drag(at);
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self.fingers.remove(&event.id).is_none() {
                    return;
                }
                if self.drawing_finger == Some(event.id) {
                    self.drawing_finger = None;
                    if event.phase == TouchPhase::Ended {
                        self.up(window, cx);
                    } else {
                        self.cancel();
                    }
                }
                if self.fingers.len() < 2
                    && let Some(pinch) = &self.pinch
                    && pinch.text.is_some()
                {
                    self.pinch = None;
                    self.commit_live_text();
                    // The finger left down neither draws nor drags.
                    self.drawing_finger = None;
                }
                if self.fingers.len() < 2 && self.pinch.take().is_some() {
                    // Back to the fitted view when it is nearly fitted.
                    if let Some(zoom) = self.zoom
                        && zoom.scale <= self.fitted().scale * 1.02
                    {
                        self.zoom = None;
                    }
                }
            }
        }
        cx.notify();
    }

    /// Markup's lines measure 7 dp (pen) and 12 dp (highlighter) on
    /// screen; the eraser rubs out about 24 dp.
    fn base_width(kind: Kind) -> f32 {
        match kind {
            Kind::Pen => 7.0,
            Kind::Highlighter => 12.0,
            Kind::Eraser => 24.0,
        }
    }

    fn down(&mut self, at: (f32, f32)) {
        let view = self.view();
        let p = view.to_picture(at.0, at.1);
        let kind = match self.tool {
            Tool::Pen => Kind::Pen,
            Tool::Highlighter => Kind::Highlighter,
            Tool::Eraser => Kind::Eraser,
            Tool::Crop => {
                let crop = self.current().crop;
                let grab = 28.0 * Self::dp1() / view.scale;
                let mut edges = 0;
                if (p.x - crop.l).abs() <= grab {
                    edges |= LEFT;
                }
                if (p.x - crop.r).abs() <= grab {
                    edges |= RIGHT;
                }
                if (p.y - crop.t).abs() <= grab {
                    edges |= TOP;
                }
                if (p.y - crop.b).abs() <= grab {
                    edges |= BOTTOM;
                }
                // Inside the frame, away from its edges, it moves whole.
                if edges == 0 && crop.contains(p) {
                    edges = WHOLE;
                }
                self.crop_edges = edges;
                self.crop_start = p;
                self.crop_from = crop;
                if edges != 0 {
                    self.cropping = Some(crop);
                }
                return;
            }
            Tool::Text => {
                let slop = 12.0 * Self::dp1() / view.scale;
                let hit = self
                    .current()
                    .texts
                    .iter()
                    .rposition(|text| text.contains(p, slop));
                if let Some(index) = hit {
                    let text = (*self.current().texts[index]).clone();
                    self.held = Some(Held {
                        index,
                        from: (text.x, text.y),
                        text,
                        start: p,
                        moved: false,
                    });
                } else {
                    self.tap_new = Some(at);
                }
                return;
            }
        };
        self.palette_open = false;
        let color = match kind {
            Kind::Highlighter => self.highlighter_color,
            _ => self.pen_color,
        };
        let width = Self::base_width(kind) * Self::dp1() / view.scale;
        let line = Line::new(kind, rgb(color), self.clamp(p), width);
        self.layer.begin();
        self.layer.extend(&line);
        self.live = Some(line);
        self.last_time = Instant::now();
    }

    fn clamp(&self, p: Point) -> Point {
        Point::from_xy(
            p.x.clamp(0.0, self.picture.width() as f32),
            p.y.clamp(0.0, self.picture.height() as f32),
        )
    }

    fn drag(&mut self, at: (f32, f32)) {
        let view = self.view();
        if let Some(held) = &mut self.held {
            let p = view.to_picture(at.0, at.1);
            let (dx, dy) = (p.x - held.start.x, p.y - held.start.y);
            if !held.moved && dx.hypot(dy) * view.scale < 8.0 * Self::dp1() {
                return;
            }
            held.moved = true;
            self.selection = Some(Selection {
                index: held.index,
                released: None,
            });
            held.text.x = held.from.0 + dx;
            held.text.y = held.from.1 + dy;
            return;
        }
        if let Some(start) = self.tap_new
            && (at.0 - start.0).hypot(at.1 - start.1) > 8.0 * Self::dp1()
        {
            self.tap_new = None;
        }
        let p = self.clamp(view.to_picture(at.0, at.1));
        if let Some(mut line) = self.live.take() {
            let last = *line.points.last().unwrap();
            let step = (p.x - last.x).hypot(p.y - last.y) * view.scale;
            let min = if line.kind == Kind::Highlighter {
                4.0
            } else {
                1.5
            };
            if step >= min {
                let base = Self::base_width(line.kind) * Self::dp1() / view.scale;
                let now = Instant::now();
                let width = if line.kind == Kind::Pen {
                    // The pen thins as the finger speeds up and thickens as
                    // it slows.
                    let ms = (now - self.last_time).as_secs_f32() * 1000.0;
                    let speed = step / Self::dp1() / ms.max(1.0);
                    let target = base * (1.3 - 0.35 * speed).clamp(0.5, 1.3);
                    line.widths.last().unwrap() * 0.7 + target * 0.3
                } else {
                    base
                };
                self.last_time = now;
                line.points.push(p);
                line.widths.push(width);
                self.layer.extend(&line);
            }
            self.live = Some(line);
        } else if self.cropping.is_some() {
            let full = self.full();
            let min = 48.0 * Self::dp1() / view.scale;
            let (dx, dy) = (p.x - self.crop_start.x, p.y - self.crop_start.y);
            let r = self.crop_from;
            let crop = if self.crop_edges == WHOLE {
                let dx = dx.clamp(full.l - r.l, full.r - r.r);
                let dy = dy.clamp(full.t - r.t, full.b - r.b);
                Crop {
                    l: r.l + dx,
                    t: r.t + dy,
                    r: r.r + dx,
                    b: r.b + dy,
                }
            } else {
                let mut c = r;
                if self.crop_edges & LEFT != 0 {
                    c.l = (r.l + dx).clamp(full.l, c.r - min);
                }
                if self.crop_edges & RIGHT != 0 {
                    c.r = (r.r + dx).clamp(c.l + min, full.r);
                }
                if self.crop_edges & TOP != 0 {
                    c.t = (r.t + dy).clamp(full.t, c.b - min);
                }
                if self.crop_edges & BOTTOM != 0 {
                    c.b = (r.b + dy).clamp(c.t + min, full.b);
                }
                c
            };
            self.cropping = Some(crop);
        }
    }

    fn up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(held) = self.held.take() {
            if held.moved {
                self.replace_text(held.index, Some(held.text));
                self.selection = Some(Selection {
                    index: held.index,
                    released: Some(Instant::now()),
                });
            } else {
                // A tap on a text edits it.
                self.start_typing(Some(held.index), window, cx);
            }
        } else if self.tap_new.take().is_some() {
            self.start_typing(None, window, cx);
        } else if let Some(line) = self.live.take() {
            self.layer.finish(&line);
            let mut edit = self.current().clone();
            edit.lines.push(Arc::new(line));
            self.push(edit);
        } else if let Some(crop) = self.cropping.take()
            && crop != self.current().crop
        {
            let mut edit = self.current().clone();
            edit.crop = crop;
            self.push(edit);
        }
    }

    // ---- Text. ----

    /// Replaces (or, with None, removes) placed text `index` as a new step.
    fn replace_text(&mut self, index: usize, text: Option<Text>) {
        let mut edit = self.current().clone();
        match text {
            Some(text) if *edit.texts[index] == text => return,
            Some(text) => edit.texts[index] = Arc::new(text),
            None => {
                edit.texts.remove(index);
            }
        }
        self.push(edit);
    }

    fn commit_live_text(&mut self) {
        if let Some(held) = self.held.take() {
            self.replace_text(held.index, Some(held.text));
            self.selection = Some(Selection {
                index: held.index,
                released: Some(Instant::now()),
            });
        }
    }

    /// The framed text and how much of its frame shows (0 to 1).
    fn framed(&self) -> Option<(usize, Text, f32)> {
        let selection = self.selection.as_ref()?;
        let alpha = match selection.released {
            None => 1.0,
            Some(at) => 1.0 - ((since_ms(at) - FRAME_HOLD_MS) / FRAME_FADE_MS).clamp(0.0, 1.0),
        };
        if alpha <= 0.0 {
            return None;
        }
        let text = match &self.held {
            Some(held) if held.index == selection.index => held.text.clone(),
            _ => (**self.current().texts.get(selection.index)?).clone(),
        };
        Some((selection.index, text, alpha))
    }

    /// The framed text's frame corners in the window, clockwise from the
    /// top left.
    fn frame_corners(&self, text: &Text) -> [(f32, f32); 4] {
        let view = self.view();
        let d = Self::dp1() / view.scale;
        let (w, h) = text.half_extent();
        let (w, h) = (w + FRAME_PAD_X * d, h + FRAME_PAD_Y * d);
        let (sin, cos) = text.angle.sin_cos();
        [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(u, v)| {
            let p = Point::from_xy(text.x + u * cos - v * sin, text.y + u * sin + v * cos);
            view.to_window(p)
        })
    }

    fn close_button_hit(&self, at: (f32, f32)) -> Option<usize> {
        let (index, text, _) = self.framed()?;
        let (x, y) = self.frame_corners(&text)[0];
        ((at.0 - x).hypot(at.1 - y) <= CLOSE_SIZE * Self::dp1()).then_some(index)
    }

    fn start_typing(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = false;
        let typing = match index {
            Some(index) => {
                let text = self.current().texts[index].clone();
                self.text_face = text.face;
                self.text_color = text.color;
                let content = text.content.clone();
                self.field
                    .update(cx, |field, cx| field.set_text(content, cx));
                Typing {
                    index: Some(index),
                    face: text.face,
                    color: text.color,
                    x: text.x,
                    y: text.y,
                    size: text.size,
                    angle: text.angle,
                }
            }
            None => {
                // Markup puts a new text a third of the way down the screen.
                let view = self.view();
                let p = view.to_picture(self.viewport.0 / 2.0, self.viewport.1 * 0.36);
                self.field.update(cx, |field, cx| field.clear(cx));
                Typing {
                    index: None,
                    face: self.text_face,
                    color: self.text_color,
                    x: p.x,
                    y: p.y,
                    size: text::SIZE * Self::dp1() / view.scale,
                    angle: 0.0,
                }
            }
        };
        // The placed text flies to the typing spot, at the typing size.
        self.flight = index.and_then(|index| {
            let text = (*self.current().texts[index]).clone();
            let drawn = self.drawn.iter().find(|drawn| drawn.text == text)?;
            Some(Flight {
                image: drawn.image.clone(),
                from: self.on_screen(drawn.rect),
                to: self.typing_rect(&text, drawn.rect),
                start: Instant::now(),
                landing: None,
            })
        });
        self.selection = None;
        self.typing = Some(typing);
        // Focused after this frame: GPUI's own handling of the tap that
        // started the typing would take the focus back to the window.
        let field = self.field.clone();
        window.on_next_frame(move |window, cx| {
            window.focus(&field.focus_handle(cx), cx);
        });
        cx.notify();
    }

    /// Places what was typed and puts the keyboard away.
    fn finish_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        let content = self.field.read(cx).text().trim_end().to_string();
        let text = (!content.trim().is_empty()).then(|| Text {
            content,
            face: typing.face,
            color: typing.color,
            x: typing.x,
            y: typing.y,
            size: typing.size,
            angle: typing.angle,
        });
        // The text flies from the typing spot to its place.
        let pixels = self.view().scale * window.scale_factor();
        self.flight = text.as_ref().and_then(|text| {
            let (image, rect) = text.image(pixels)?;
            Some(Flight {
                image,
                from: self.typing_rect(text, rect),
                to: self.on_screen(rect),
                start: Instant::now(),
                landing: None,
            })
        });
        let landing = match (typing.index, text) {
            (Some(index), text) => {
                let kept = text.is_some();
                self.replace_text(index, text);
                kept.then_some(index)
            }
            (None, Some(text)) => {
                let mut edit = self.current().clone();
                edit.texts.push(Arc::new(text));
                self.push(edit);
                Some(self.current().texts.len() - 1)
            }
            (None, None) => None,
        };
        if let Some(flight) = &mut self.flight {
            flight.landing = landing;
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn pick_face(&mut self, face: usize, cx: &mut Context<Self>) {
        self.text_face = face;
        if let Some(typing) = &mut self.typing {
            typing.face = face;
        }
        cx.notify();
    }

    fn pick_text_color(&mut self, value: u32, cx: &mut Context<Self>) {
        self.text_color = value;
        if let Some(typing) = &mut self.typing {
            typing.color = value;
        }
        cx.notify();
    }

    /// Drops the live line (a second finger landed) or the crop drag.
    fn cancel(&mut self) {
        self.held = None;
        if self.live.take().is_some() {
            let lines = self.current().lines.clone();
            self.layer.repaint(&lines);
        }
        self.cropping = None;
    }

    fn push(&mut self, edit: Edit) {
        self.history.truncate(self.at + 1);
        self.history.push(edit);
        self.at = self.history.len() - 1;
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        if self.at == 0 || self.live.is_some() || self.typing.is_some() {
            return;
        }
        self.at -= 1;
        let lines = self.current().lines.clone();
        self.layer.repaint(&lines);
        cx.notify();
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        if self.at + 1 >= self.history.len() || self.live.is_some() || self.typing.is_some() {
            return;
        }
        self.at += 1;
        let lines = self.current().lines.clone();
        self.layer.repaint(&lines);
        cx.notify();
    }

    fn pick_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        if tool == Tool::Text && self.tool != Tool::Text {
            // Markup's Text button starts a new text at once.
            self.tool = tool;
            self.zoom = None;
            self.start_typing(None, window, cx);
            return;
        }
        let drawing = matches!(tool, Tool::Pen | Tool::Highlighter);
        // Markup: picking the pen or highlighter shows its colours; picking
        // it again hides them.
        self.palette_open = drawing && (self.tool != tool || !self.palette_open);
        if (self.tool == Tool::Crop) != (tool == Tool::Crop) {
            self.zoom = None;
        }
        self.tool = tool;
        cx.notify();
    }

    fn pick_color(&mut self, value: u32, cx: &mut Context<Self>) {
        if self.tool == Tool::Highlighter {
            self.highlighter_color = value;
        } else {
            self.pen_color = value;
        }
        cx.notify();
    }

    // ---- Save, delete, back. ----

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        if self.typing.is_some() {
            self.finish_typing(window, cx);
        }
        if self.at == 0 {
            // Nothing changed: the screenshot is already saved.
            self.close(window, cx);
            return;
        }
        self.saving = true;
        let edit = self.current().clone();
        let mut whole = self.picture.clone();
        whole.draw_pixmap(
            0,
            0,
            self.layer.pixmap.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        for text in &edit.texts {
            text.draw(&mut whole, (0.0, 0.0));
        }
        let (l, t) = (edit.crop.l.round() as i32, edit.crop.t.round() as i32);
        let (w, h) = (
            edit.crop.width().round().max(1.0) as u32,
            edit.crop.height().round().max(1.0) as u32,
        );
        let written = Pixmap::new(w, h)
            .and_then(|mut out| {
                out.draw_pixmap(
                    -l,
                    -t,
                    whole.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
                out.encode_png().ok()
            })
            .map(|png| std::fs::write(edited_path(&self.path), png));
        match written {
            Some(Ok(())) => self.close(window, cx),
            Some(Err(error)) => {
                eprintln!("denial-markup: saving failed: {error}");
                self.saving = false;
            }
            None => {
                eprintln!("denial-markup: saving failed: could not encode");
                self.saving = false;
            }
        }
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = std::fs::remove_file(&self.path) {
            eprintln!("denial-markup: deleting failed: {error}");
        }
        self.close(window, cx);
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_some() {
            return;
        }
        if self.typing.is_some() {
            self.finish_typing(window, cx);
            return;
        }
        // Markup closes without asking and drops the edits.
        self.close(window, cx);
    }

    /// Slides the window down off the screen, then quits.
    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_none() {
            self.closing = Some(Instant::now());
            cx.notify();
        }
    }

    fn quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layer.release(window);
        for drawn in self.drawn.drain(..) {
            let _ = window.drop_image(drawn.image);
        }
        let _ = window.drop_image(self.picture_image.clone());
        cx.quit();
    }

    // ---- Drawing the window. ----

    /// The placed texts as images, with the picture rectangles they cover:
    /// the one a finger holds where it is now, the one being typed left out.
    fn text_images(&mut self, window: &mut Window) -> Vec<(Arc<RenderImage>, [f32; 4])> {
        let pixels = self.view().scale * window.scale_factor();
        let typed = self
            .typing
            .as_ref()
            .and_then(|typing| typing.index)
            .or(self.flight.as_ref().and_then(|flight| flight.landing));
        let held = self
            .held
            .as_ref()
            .map(|held| (held.index, held.text.clone()));
        let shown: Vec<Text> = self
            .current()
            .texts
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != typed)
            .map(|(index, text)| match &held {
                Some((at, moved)) if *at == index => moved.clone(),
                _ => (**text).clone(),
            })
            .collect();
        let mut old = std::mem::take(&mut self.drawn);
        let mut out = Vec::new();
        for text in shown {
            // Drawn again when it changes or the zoom moves it far from the
            // pixels it was drawn for.
            let kept = old
                .iter()
                .position(|drawn| drawn.text == text && (drawn.pixels / pixels - 1.0).abs() < 0.15);
            let drawn = match kept {
                Some(index) => old.swap_remove(index),
                None => {
                    let Some((image, rect)) = text.image(pixels) else {
                        continue;
                    };
                    Drawn {
                        text,
                        pixels,
                        image,
                        rect,
                    }
                }
            };
            out.push((drawn.image.clone(), drawn.rect));
            self.drawn.push(drawn);
        }
        for drawn in old {
            let _ = window.drop_image(drawn.image);
        }
        out
    }

    /// The moved text's frame: a rounded outline turned with the text and
    /// the close button on its top left corner (Markup's).
    fn frame(&self, _cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (_, text, alpha) = self.framed()?;
        let corners = self.frame_corners(&text);
        let d = Self::dp1();
        let outline = color(self.colors.outline, alpha);
        let stroke = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let r = FRAME_RADIUS * d;
                let mut path = PathBuilder::stroke(px(1.0 * d));
                // Each side, shortened by the radius, joined by a curve
                // through the corner.
                let at = |p: (f32, f32)| point(px(p.0), px(p.1));
                let toward = |a: (f32, f32), b: (f32, f32), by: f32| {
                    let length = (b.0 - a.0).hypot(b.1 - a.1).max(1.0);
                    (
                        a.0 + (b.0 - a.0) * by / length,
                        a.1 + (b.1 - a.1) * by / length,
                    )
                };
                for i in 0..4 {
                    let corner = corners[i];
                    let previous = corners[(i + 3) % 4];
                    let next = corners[(i + 1) % 4];
                    let start = toward(corner, previous, r);
                    let end = toward(corner, next, r);
                    if i == 0 {
                        path.move_to(at(start));
                    } else {
                        path.line_to(at(start));
                    }
                    path.curve_to(at(end), at(corner));
                }
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, outline);
                }
            },
        )
        .absolute()
        .size_full();
        let (x, y) = corners[0];
        let size = CLOSE_SIZE * d;
        let close = div()
            .absolute()
            .left(px(x - size / 2.0))
            .top(px(y - size / 2.0))
            .size(px(size))
            .rounded_full()
            .bg(color(0xFAFBFF, alpha))
            .border(dp(1.0))
            .border_color(color(0xBDC1C6, alpha))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Icon::Close, dp(13.0), color(0x60636D, alpha)));
        Some(
            div()
                .absolute()
                .inset_0()
                .child(stroke)
                .child(close)
                .into_any_element(),
        )
    }

    /// Markup's typing screen: the picture dimmed, the font and colour
    /// panel at the top, the text centred over the keyboard.
    fn typing_overlay(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(typing) = &self.typing else {
            return div().into_any_element();
        };
        let colors = self.colors;
        let d = Self::dp1();
        let face = &FACES[typing.face];
        let size = dp(text::SIZE);
        // As wide as the longest line, so the line sits centred.
        let content = self.field.read(cx).text().to_string();
        let ink = solid(typing.color);
        let widest = content
            .split('\n')
            .map(|line| {
                let run = TextRun {
                    len: line.len(),
                    font: face.font(),
                    color: ink,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                f32::from(
                    window
                        .text_system()
                        .shape_line(line.to_string().into(), size, &[run], None)
                        .width,
                )
            })
            .fold(0.0, f32::max);
        let width = (widest + 3.0 * d).clamp(8.0 * d, self.viewport.0 - 80.0 * d);
        let panel_bottom = (FONT_ROW + COLOR_ROW) * d;
        let centre = self.typing_centre();
        // Hidden while the text flies in.
        let arriving = self.flight.is_some();

        let fonts = div()
            .h(dp(FONT_ROW))
            .px(dp(4.0))
            .flex()
            .items_center()
            .children(FACES.iter().enumerate().map(|(index, face)| {
                let chosen = index == typing.face;
                div()
                    .id(("face", index))
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(dp(62.0))
                            .h(dp(50.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(chosen, |pill| pill.bg(solid(colors.selected)))
                            .font(face.font())
                            .text_size(dp(20.0))
                            .text_color(solid(if chosen {
                                colors.on_selected
                            } else {
                                colors.on_surface
                            }))
                            .child("Aa"),
                    )
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_face(index, cx)),
                    )
            }));
        let swatches = div()
            .h(dp(COLOR_ROW))
            .px(dp(4.0))
            .flex()
            .items_center()
            // Markup's text colours put White first.
            .children(
                std::iter::once(PALETTE[6])
                    .chain(PALETTE[..6].iter().copied())
                    .enumerate()
                    .map(|(index, (_, value))| {
                        let chosen = value == typing.color;
                        let side = if chosen { dp(31.0) } else { dp(19.0) };
                        div()
                            .id(("text-color", index))
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(side)
                                    .rounded_full()
                                    .bg(solid(value))
                                    .when(value == 0, |dot| {
                                        dot.border(dp(1.0)).border_color(solid(colors.outline))
                                    }),
                            )
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.pick_text_color(value, cx)
                            }))
                    }),
            );
        let panel = div()
            .id("text-panel")
            .absolute()
            .top_0()
            .left(dp(8.0))
            .right(dp(8.0))
            .rounded(dp(28.0))
            .bg(solid(colors.container))
            .occlude()
            .flex()
            .flex_col()
            .child(fonts)
            .child(swatches);
        let line = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(panel_bottom))
            .h(px((centre - panel_bottom) * 2.0))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("typing-text")
                    // Taps on the text place the cursor; elsewhere the
                    // scrim ends the typing.
                    .occlude()
                    .w(px(width))
                    .font(face.font())
                    .text_size(size)
                    .line_height(relative(1.25))
                    .text_color(ink)
                    .when(arriving, |line| line.opacity(0.0))
                    .child(self.field.clone()),
            );
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("text-scrim")
                    .absolute()
                    .inset_0()
                    .bg(color(0x000000, 0.55))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.finish_typing(window, cx)
                    })),
            )
            .child(line)
            .child(panel)
            .into_any_element()
    }

    fn icon_button(
        &self,
        id: &'static str,
        g: Glyph,
        enabled: bool,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<gpui::Div> {
        let ink = color(self.colors.on_surface, if enabled { 1.0 } else { 0.38 });
        let button = div()
            .id(id)
            .size(dp(48.0))
            .flex()
            .items_center()
            .justify_center()
            .child(glyph(g, dp(24.0), ink));
        if enabled {
            button.on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| on_click(this, window, cx)),
            )
        } else {
            button
        }
    }

    fn tool_button(&self, tool: Tool, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let selected = self.tool == tool;
        let enabled = true;
        let ink = if selected {
            solid(self.colors.on_selected)
        } else {
            solid(self.colors.on_surface)
        };
        let size = dp(24.0);
        let face = match tool {
            Tool::Crop => glyph(Glyph::Crop, size, ink).into_any_element(),
            Tool::Text => glyph(Glyph::Text, size, ink).into_any_element(),
            Tool::Pen => two_tone(Glyph::Pen, Glyph::PenTip, size, ink, solid(self.pen_color)),
            Tool::Highlighter => two_tone(
                Glyph::Highlighter,
                Glyph::HighlighterTip,
                size,
                ink,
                solid(self.highlighter_color),
            ),
            Tool::Eraser => glyph(Glyph::Eraser, size, ink).into_any_element(),
        };
        let pill = div()
            .w(dp(74.0))
            .h(dp(38.0))
            .rounded(dp(12.0))
            .flex()
            .items_center()
            .justify_center()
            .when(selected, |pill| pill.bg(solid(self.colors.selected)))
            .opacity(if enabled { 1.0 } else { 0.38 })
            .child(face);
        let button = div()
            .id(match tool {
                Tool::Crop => "crop",
                Tool::Text => "text",
                Tool::Pen => "pen",
                Tool::Highlighter => "highlighter",
                Tool::Eraser => "eraser",
            })
            .flex_1()
            .h(dp(TOOL_ROW))
            .flex()
            .items_center()
            .justify_center()
            .child(pill);
        if enabled {
            button.on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.pick_tool(tool, window, cx)
                }),
            )
        } else {
            button
        }
    }

    fn palette(&self, cx: &mut Context<Self>) -> gpui::Div {
        let current = if self.tool == Tool::Highlighter {
            self.highlighter_color
        } else {
            self.pen_color
        };
        div()
            .absolute()
            .left(dp(8.0))
            .right(dp(8.0))
            .bottom(px(GESTURE_INSET) + dp(TOOL_ROW) + dp(5.0))
            .h(dp(60.0))
            .px(dp(4.0))
            .rounded(dp(30.0))
            .bg(solid(self.colors.container))
            .flex()
            .items_center()
            .children(PALETTE.iter().map(|&(name, value)| {
                let chosen = value == current;
                let side = if chosen { dp(31.0) } else { dp(19.0) };
                div()
                    .id(name)
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(side)
                            .rounded_full()
                            .bg(solid(value))
                            // Black on the dark row needs an edge to be seen.
                            .when(value == 0, |dot| {
                                dot.border(dp(1.0)).border_color(solid(self.colors.outline))
                            }),
                    )
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_color(value, cx)),
                    )
            }))
    }

    /// The picture, the drawing tiles over it, and in crop mode the dimmed
    /// outside, the frame and its handles.
    fn picture(&mut self, window: &mut Window) -> gpui::Div {
        let view = self.view();
        let scale_factor = window.scale_factor();
        // Edges on whole device pixels: neighbouring tiles meet exactly.
        let snap = |v: f32| (v * scale_factor).round() / scale_factor;
        let crop = self.cropping.unwrap_or(self.current().crop);
        let full = self.full();
        let clip = if self.tool == Tool::Crop { full } else { crop };
        let (cl, ct) = view.to_window(Point::from_xy(clip.l, clip.t));
        let (cr, cb) = view.to_window(Point::from_xy(clip.r, clip.b));
        let (cl, ct, cr, cb) = (snap(cl), snap(ct), snap(cr), snap(cb));
        let (px0, py0) = view.to_window(Point::zero());
        let place = |x0: f32, y0: f32, x1: f32, y1: f32| {
            let (l, t) = (snap(px0 + x0 * view.scale), snap(py0 + y0 * view.scale));
            let (r, b) = (snap(px0 + x1 * view.scale), snap(py0 + y1 * view.scale));
            (l - cl, t - ct, r - l, b - t)
        };
        let (w, h) = (self.picture.width() as f32, self.picture.height() as f32);
        let (bl, bt, bw, bh) = place(0.0, 0.0, w, h);
        let mut inner = div()
            .absolute()
            .left(px(cl))
            .top(px(ct))
            .w(px(cr - cl))
            .h(px(cb - ct))
            .overflow_hidden()
            .child(
                img(self.picture_image.clone())
                    .absolute()
                    .left(px(bl))
                    .top(px(bt))
                    .w(px(bw))
                    .h(px(bh)),
            );
        for (column, row, tile) in self.layer.tiles(window) {
            let x0 = (column * TILE) as f32;
            let y0 = (row * TILE) as f32;
            let x1 = (x0 + TILE as f32).min(w);
            let y1 = (y0 + TILE as f32).min(h);
            let (l, t, tw, th) = place(x0, y0, x1, y1);
            inner = inner.child(
                img(tile)
                    .absolute()
                    .left(px(l))
                    .top(px(t))
                    .w(px(tw))
                    .h(px(th)),
            );
        }
        inner = inner.children(self.text_images(window).into_iter().map(|(image, rect)| {
            let (l, t, w, h) = place(rect[0], rect[1], rect[0] + rect[2], rect[1] + rect[3]);
            img(image)
                .absolute()
                .left(px(l))
                .top(px(t))
                .w(px(w))
                .h(px(h))
        }));
        let mut layer = div().absolute().inset_0().child(inner);
        if self.tool == Tool::Crop && self.opening.is_none() {
            let (fl, ft) = view.to_window(Point::from_xy(crop.l, crop.t));
            let (fr, fb) = view.to_window(Point::from_xy(crop.r, crop.b));
            let (fl, ft, fr, fb) = (snap(fl), snap(ft), snap(fr), snap(fb));
            let dim = color(0x000000, 0.55);
            let shade = |l: f32, t: f32, r: f32, b: f32| {
                div()
                    .absolute()
                    .left(px(l))
                    .top(px(t))
                    .w(px((r - l).max(0.0)))
                    .h(px((b - t).max(0.0)))
                    .bg(dim)
            };
            layer = layer
                .child(shade(cl, ct, cr, ft))
                .child(shade(cl, fb, cr, cb))
                .child(shade(cl, ft, fl, fb))
                .child(shade(fr, ft, cr, fb))
                .child(
                    div()
                        .absolute()
                        .left(px(fl))
                        .top(px(ft))
                        .w(px(fr - fl))
                        .h(px(fb - ft))
                        .border(dp(1.5))
                        .border_color(solid(self.colors.selected)),
                );
            let handle = f32::from(dp(8.0));
            for (x, y) in [
                (fl, (ft + fb) / 2.0),
                ((fl + fr) / 2.0, ft),
                (fr, (ft + fb) / 2.0),
                ((fl + fr) / 2.0, fb),
            ] {
                layer = layer.child(
                    div()
                        .absolute()
                        .left(px(x - handle / 2.0))
                        .top(px(y - handle / 2.0))
                        .size(px(handle))
                        .rounded_full()
                        .bg(solid(self.colors.selected)),
                );
            }
        }
        layer
    }
}

fn rgb(value: u32) -> [u8; 3] {
    [(value >> 16) as u8, (value >> 8) as u8, value as u8]
}

/// A drawing tool's icon: its body in the bar's colour, its tip in the
/// colour it draws with.
fn two_tone(body: Glyph, tip: Glyph, size: Pixels, ink: Hsla, tint: Hsla) -> gpui::AnyElement {
    div()
        .relative()
        .size(size)
        .child(glyph(body, size, ink).absolute().top_0().left_0())
        .child(glyph(tip, size, tint).absolute().top_0().left_0())
        .into_any_element()
}

/// `Screenshot-<s>-<ms>.png` → `Screenshot-<s>-<ms>-edited.png`, then
/// `-edited-2` and on if that exists.
fn edited_path(path: &Path) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Screenshot".into());
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut candidate = dir.join(format!("{stem}-edited.png"));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{stem}-edited-{n}.png"));
        n += 1;
    }
    candidate
}

impl Focusable for Markup {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Markup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        self.viewport = (f32::from(size.width), f32::from(size.height));
        if let Some(start) = self.closing
            && since_ms(start) >= CLOSE_MS
        {
            self.quit(window, cx);
            return div().into_any_element();
        }
        if self
            .opening
            .is_some_and(|(_, start)| since_ms(start) >= OPEN_MS)
        {
            self.opening = None;
        }
        if self
            .flight
            .as_ref()
            .is_some_and(|f| since_ms(f.start) >= FLIGHT_MS)
        {
            self.flight = None;
        }
        if self.selection.is_some() && self.framed().is_none() {
            self.selection = None;
        }
        let framing = self
            .selection
            .as_ref()
            .is_some_and(|selection| selection.released.is_some());
        if self.opening.is_some() || self.closing.is_some() || self.flight.is_some() || framing {
            window.request_animation_frame();
        }
        let opened = self.opened();
        let slid = self.closing.map_or(0.0, |start| {
            accelerate(since_ms(start) / CLOSE_MS) * self.viewport.1
        });
        let colors = self.colors;
        let can_undo = self.at > 0 && self.live.is_none();
        let can_redo = self.at + 1 < self.history.len() && self.live.is_none();

        let save = div()
            .id("save")
            .h(dp(48.0))
            .flex()
            .items_center()
            .child(
                div()
                    .w(dp(88.0))
                    .h(dp(40.0))
                    .rounded(dp(20.0))
                    .bg(solid(colors.primary))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(dp(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(solid(colors.on_primary))
                    .child("Save"),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.save(window, cx)));
        let top = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(dp(TOP_BAR))
            .px(dp(8.0))
            .pb(dp(4.0))
            .flex()
            .items_center()
            .child(save)
            .child(div().flex_1())
            .child(
                self.icon_button("undo", Glyph::Undo, can_undo, cx, |this, _, cx| {
                    this.undo(cx)
                }),
            )
            .child(
                self.icon_button("redo", Glyph::Redo, can_redo, cx, |this, _, cx| {
                    this.redo(cx)
                }),
            )
            .child(
                self.icon_button("delete", Glyph::Delete, true, cx, |this, window, cx| {
                    this.delete(window, cx)
                }),
            )
            // Sharing a picture needs Droidloom to hand it to Android.
            .child(self.icon_button("share", Glyph::Share, false, cx, |_, _, _| {}));

        let tools = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .pb(px(GESTURE_INSET))
            .bg(solid(colors.container))
            .flex()
            .child(self.tool_button(Tool::Crop, cx))
            .child(self.tool_button(Tool::Text, cx))
            .child(self.tool_button(Tool::Pen, cx))
            .child(self.tool_button(Tool::Highlighter, cx))
            .child(self.tool_button(Tool::Eraser, cx));

        let this = cx.entity().downgrade();
        // Raw touches: one finger draws or crops, two pinch.
        let touches = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let this = this.clone();
                window.on_mouse_event(move |event: &TouchEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let _ = this.update(cx, |view, cx| view.touch(event, window, cx));
                });
            },
        )
        .absolute()
        .size_full();

        let picture = self.picture(window);
        let palette = (self.palette_open && self.drawing_tool()).then(|| self.palette(cx));

        let frame = self.frame(cx);
        let flight = self.flight.as_ref().map(|flight| {
            let t = decelerate(since_ms(flight.start) / FLIGHT_MS);
            let r: Vec<f32> = (0..4)
                .map(|i| lerp(flight.from[i], flight.to[i], t))
                .collect();
            img(flight.image.clone())
                .absolute()
                .left(px(r[0]))
                .top(px(r[1]))
                .w(px(r[2]))
                .h(px(r[3]))
        });

        // Closing slides the window's contents down (the root itself never
        // moves, so they sit in a layer of their own).
        let contents = div()
            .absolute()
            .left_0()
            .top(px(slid))
            .size_full()
            .key_context("Markup")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            // Opening fades the editor in over what was on screen.
            .bg(color(colors.surface, opened))
            .font(self.font.clone())
            .text_color(solid(colors.on_surface))
            .line_height(relative(1.3))
            .child(touches)
            .child(picture)
            .children(frame)
            .child(top.opacity(opened))
            .child(tools.opacity(opened))
            .children(palette)
            .children(
                self.typing
                    .is_some()
                    .then(|| self.typing_overlay(window, cx)),
            )
            .children(flight);
        div()
            .size_full()
            .relative()
            .child(contents)
            .into_any_element()
    }
}
