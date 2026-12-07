//! EvolutionX's clock background chip picker (ClockBackgroundChipPreference):
//! a list of the chips, each a 100 dp tile with the time on the chip and
//! the chip's name beside it; the applied one is outlined, and a tap
//! applies one and closes the list. Its logo style picker
//! (StatusBarLogoStylePreference) is the same list with each logo at 24 dp
//! in the tile, tinted as the dialog's icons; the custom image has none.
//! A picture picked for the custom image is copied to Denial's data folder,
//! as EvolutionX copies it into Settings' own.

use denial_look_gpui::{control_radius, dp, say, solid};
use gpui::{
    AnyElement, Context, Div, Stateful, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px,
};

use super::{Dialog, Settings};
use crate::catalog::{self, CLOCK_CHIPS, Item, LOGO_STYLES, Source};
use crate::clock;
use crate::logos::LOGOS;

/// statusbar_clock_chip's custom gradient.
const CUSTOM_GRADIENT: usize = 13;

/// SystemUI's holo_blue_light and holo_green_light.
const BLUE: u32 = 0xff33b5e5;
const GREEN: u32 = 0xff99cc00;
/// Black at 25 %, the darkening layer of chips 7 and 9.
const SHADE: u32 = 0x40000000;

fn paint(argb: u32) -> gpui::Hsla {
    let mut ink: gpui::Hsla = solid(argb & 0x00ff_ffff);
    ink.a = (argb >> 24) as f32 / 255.0;
    ink
}

/// A layer-list item of sb_date_bgN, sizes in dp: its inset (the bottom's
/// apart), corner radii (top left, top right, bottom left, bottom right),
/// and a fill, a stroke or a gradient at GradientDrawable's angle (0 left
/// to right, 90 bottom to top).
struct Layer {
    inset: f32,
    bottom: f32,
    corners: [f32; 4],
    look: Paint,
}

enum Paint {
    Fill(u32),
    Stroke(u32, f32),
    Gradient(u32, u32, f32),
}

const fn layer(inset: f32, corners: [f32; 4], look: Paint) -> Layer {
    Layer {
        inset,
        bottom: inset,
        corners,
        look,
    }
}

const PILL: [f32; 4] = [28.; 4];
const LEAF: [f32; 4] = [28., 8., 8., 28.];

/// sRGB from CIE L*, a*, b* (D65), opaque.
fn from_lab(l: f32, a: f32, b: f32) -> u32 {
    let fy = (l + 16.) / 116.;
    let (fx, fz) = (fy + a / 500., fy - b / 200.);
    let inv = |t: f32| {
        if t > 6. / 29. {
            t * t * t
        } else {
            3. * (6f32 / 29.).powi(2) * (t - 4. / 29.)
        }
    };
    let (x, y, z) = (0.950_47 * inv(fx), inv(fy), 1.088_83 * inv(fz));
    let channel = |v: f32| {
        let v = if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        };
        (v.clamp(0., 1.) * 255.).round() as u32
    };
    let r = channel(3.240_97 * x - 1.537_38 * y - 0.498_61 * z);
    let g = channel(-0.969_24 * x + 1.875_97 * y + 0.041_56 * z);
    let bl = channel(0.055_63 * x - 0.203_98 * y + 1.056_97 * z);
    0xff00_0000 | r << 16 | g << 8 | bl
}

/// The hue of an RGB colour in CIE LCh, degrees.
fn hue_of(rgb: u32) -> f32 {
    let lin = |c: u32| {
        let c = c as f32 / 255.;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(rgb >> 16 & 0xff), lin(rgb >> 8 & 0xff), lin(rgb & 0xff));
    let x = (0.412_46 * r + 0.357_58 * g + 0.180_44 * b) / 0.950_47;
    let y = 0.212_67 * r + 0.715_16 * g + 0.072_17 * b;
    let z = (0.019_33 * r + 0.119_19 * g + 0.950_23 * b) / 1.088_83;
    let f = |t: f32| {
        if t > (6f32 / 29.).powi(3) {
            t.cbrt()
        } else {
            t / (3. * (6f32 / 29.).powi(2)) + 4. / 29.
        }
    };
    let (a, b) = (500. * (f(x) - f(y)), 200. * (f(y) - f(z)));
    b.atan2(a).to_degrees()
}

impl Settings {
    /// Shows the chip picker for the clock background chip row, or the
    /// logo picker for the logo style row.
    pub(super) fn choose_chip(&mut self, item: &'static Item, cx: &mut Context<Self>) {
        self.show(
            Dialog::Chips {
                title: item.title.into(),
                picked: self.picked(item).unwrap_or(0),
                pick: std::rc::Rc::new(move |this, option, window, cx| {
                    this.pick_option(item, option, window, cx)
                }),
                logos: item.key == "statusbar.logo.style",
            },
            cx,
        );
    }

    /// Logo `style` at 24 dp, centred in the tile.
    fn logo_preview(&self, style: usize) -> AnyElement {
        let mut tile = div().h(dp(24.)).flex().justify_center().items_center();
        if let Some((name, ..)) = LOGOS.get(style) {
            tile = tile.child(
                gpui::svg()
                    .path(format!("logos/{name}.svg"))
                    .size(dp(24.))
                    .text_color(solid(self.look.palette.secondary)),
            );
        }
        tile.into_any_element()
    }

    /// Copies `file` for the status bar logo, keeps its path, and goes
    /// back to the status bar page.
    pub(super) fn take_logo(
        &mut self,
        file: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let copied = cx.background_spawn(async move { copy_logo(&file) }).await;
            let _ = this.update_in(cx, |view, window, cx| {
                match copied {
                    Ok(path) => {
                        let path = path.to_string_lossy().into_owned();
                        view.change(
                            "Select custom logo image",
                            move |document| {
                                crate::denial::put(
                                    document,
                                    "statusBar.logoImage",
                                    serde_json::json!(path),
                                )
                            },
                            cx,
                        );
                        let back = Self::parent(&view.screen);
                        view.open_at(back, true, window, cx);
                    }
                    Err(why) => view.note(format!("Could not use the picture: {why}"), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Copies `file` for the QS header image, keeps its path, and goes back.
    pub(super) fn take_qs_header(
        &mut self,
        file: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let copied = cx
                .background_spawn(async move { copy_image(&file, "denial/qs-header") })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                match copied {
                    Ok(path) => {
                        let path = path.to_string_lossy().into_owned();
                        view.change(
                            "Select custom QS header image",
                            move |document| {
                                crate::denial::put(
                                    document,
                                    "quickSettings.headerImagePath",
                                    serde_json::json!(path),
                                )
                            },
                            cx,
                        );
                        let back = Self::parent(&view.screen);
                        view.open_at(back, true, window, cx);
                    }
                    Err(why) => view.note(format!("Could not use the picture: {why}"), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Android's system_accent palette at a tone, near enough for a
    /// preview: Tonal spot's chroma at that tone of L*, around the accent's
    /// hue (the tertiary 60 degrees on). The status bar's chip has the
    /// exact palette.
    fn accent_tone(&self, palette: u8, tone: f32) -> u32 {
        let (turn, chroma) = match palette {
            1 => (0., if self.dark() { 26. } else { 32. }),
            2 => (0., 16.),
            _ => (60., 24.),
        };
        let hue = (hue_of(self.look.accent) + turn).to_radians();
        from_lab(tone, chroma * hue.cos(), chroma * hue.sin())
    }

    fn dark(&self) -> bool {
        matches!(self.look.appearance, denial_look::Appearance::Dark)
    }

    /// sb_date_bg`style`'s layers.
    fn chip_layers(&self, style: usize) -> Vec<Layer> {
        let accent1 = self.accent_tone(1, 70.);
        let accent2 = self.accent_tone(2, 70.);
        let accent3 = self.accent_tone(3, 70.);
        // ?android:attr/colorAccent: accent1 100 dark, 600 light.
        let color_accent = self.accent_tone(1, if self.dark() { 90. } else { 40. });
        let (white, clear) = (0xffff_ffff, 0x00ff_ffff);
        match style {
            1 => vec![layer(0., PILL, Paint::Fill(accent1))],
            2 => vec![layer(0., PILL, Paint::Stroke(accent1, 1.))],
            3 => vec![layer(0., PILL, Paint::Gradient(accent1, accent3, 90.))],
            4 => vec![layer(0., [16.; 4], Paint::Gradient(BLUE, GREEN, 0.))],
            5 => vec![
                layer(0., [24.; 4], Paint::Gradient(BLUE, GREEN, 0.)),
                layer(2., [22.; 4], Paint::Gradient(white, clear, 270.)),
                layer(4., [20.; 4], Paint::Gradient(white, clear, 90.)),
            ],
            6 => vec![
                layer(0., [24.; 4], Paint::Gradient(BLUE, GREEN, 270.)),
                layer(2., [22.; 4], Paint::Gradient(BLUE, GREEN, 90.)),
            ],
            7 => vec![
                layer(0., [24.; 4], Paint::Gradient(BLUE, GREEN, 0.)),
                layer(0., [24.; 4], Paint::Fill(SHADE)),
                layer(2., [22.; 4], Paint::Gradient(BLUE, GREEN, 0.)),
            ],
            8 => vec![layer(0., LEAF, Paint::Stroke(BLUE, 2.))],
            9 => vec![
                layer(0., PILL, Paint::Fill(color_accent)),
                layer(0., PILL, Paint::Fill(SHADE)),
            ],
            10 => vec![layer(0., PILL, Paint::Gradient(accent2, accent1, 0.))],
            11 => vec![layer(0., LEAF, Paint::Gradient(accent2, accent1, 0.))],
            12 => vec![
                layer(0., [24.; 4], Paint::Gradient(accent2, accent1, 270.)),
                Layer {
                    bottom: 12.,
                    ..layer(2., [22.; 4], Paint::Gradient(accent2, accent1, 90.))
                },
            ],
            _ => Vec::new(),
        }
    }

    /// The custom gradient chip as the row's colours and angle set it.
    fn custom_layer(&self) -> Layer {
        let color = |key: &str, fallback: u32| {
            catalog::find(key)
                .filter(|item| matches!(item.source, Source::Color(_)))
                .map_or(fallback, |item| self.color_of(item))
        };
        let start = color("statusbar.clockchip.start", 0xffff_6b6b);
        let end = color("statusbar.clockchip.end", 0xff4e_cdc4);
        let angle =
            catalog::find("statusbar.clockchip.angle").map_or(0., |item| self.level(item) * 360.);
        // Settings' angle turns clockwise (90 top to bottom): as
        // GradientDrawable's, anticlockwise, that is minus the angle.
        layer(0., PILL, Paint::Gradient(start, end, -angle))
    }

    /// The time in the chip's text colour on chip `style`, 84 dp wide.
    fn chip_preview(&self, style: usize) -> AnyElement {
        let tm = clock::now();
        let twenty_four = catalog::find("time.24").is_some_and(|item| self.on(item));
        // TextClock's hh:mm, or kk:mm (1 to 24) with the 24-hour clock.
        let hour = if twenty_four {
            if tm.tm_hour == 0 { 24 } else { tm.tm_hour }
        } else if tm.tm_hour % 12 == 0 {
            12
        } else {
            tm.tm_hour % 12
        };
        let time = format!("{hour:02}:{:02}", tm.tm_min);
        let layers = if style == CUSTOM_GRADIENT {
            vec![self.custom_layer()]
        } else {
            self.chip_layers(style)
        };
        let mask = style == CUSTOM_GRADIENT
            && catalog::find("statusbar.clockchip.mask").and_then(|item| self.picked(item))
                == Some(1);
        let text = match style {
            0 | 2 | 8 => solid(self.look.palette.secondary),
            5 => paint(0xff1b_1b1f),
            // The mask's cut-out shows the dialog through the chip.
            CUSTOM_GRADIENT if mask => solid(self.look.palette.raised),
            CUSTOM_GRADIENT => {
                let (start, end) = match layers.first().map(|layer| &layer.look) {
                    Some(Paint::Gradient(start, end, _)) => (*start, *end),
                    _ => (0, 0),
                };
                paint(contrasting(start, end))
            }
            _ => paint(0xffff_ffff),
        };
        let mut chip = div()
            .relative()
            .w_full()
            .px(px(8.))
            .py(px(2.))
            .flex()
            .justify_center()
            .text_size(dp(15.))
            .line_height(dp(15.) * 1.2);
        for each in &layers {
            let [tl, tr, bl, br] = each.corners;
            let mut shape = div()
                .absolute()
                .top(dp(each.inset))
                .left(dp(each.inset))
                .right(dp(each.inset))
                .bottom(dp(each.bottom))
                .rounded_tl(dp(tl))
                .rounded_tr(dp(tr))
                .rounded_bl(dp(bl))
                .rounded_br(dp(br));
            shape = match each.look {
                Paint::Fill(argb) => shape.bg(paint(argb)),
                Paint::Stroke(argb, width) => shape.border(dp(width)).border_color(paint(argb)),
                // CSS angles start at the top and turn clockwise.
                Paint::Gradient(start, end, angle) => shape.bg(linear_gradient(
                    (90. - angle).rem_euclid(360.),
                    linear_color_stop(paint(start), 0.),
                    linear_color_stop(paint(end), 1.),
                )),
            };
            chip = chip.child(shape);
        }
        chip.child(div().relative().text_color(text).child(time))
            .into_any_element()
    }

    /// The picker's body, under `island`.
    pub(super) fn chips_dialog(
        &self,
        island: Stateful<Div>,
        title: &gpui::SharedString,
        picked: usize,
        logos: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let labels = if logos { LOGO_STYLES } else { CLOCK_CHIPS };
        let rows = (0..labels.len())
            .map(|ix| {
                let row = div()
                    .id(("clock-chip", ix))
                    .flex()
                    .items_center()
                    .m(dp(4.))
                    .rounded(control_radius(&self.look))
                    .border(dp(2.))
                    .border_color(if ix == picked {
                        solid(self.look.accent_text)
                    } else {
                        gpui::transparent_black()
                    })
                    .child(div().flex_none().w(dp(100.)).p(dp(8.)).child(if logos {
                        self.logo_preview(ix)
                    } else {
                        self.chip_preview(ix)
                    }))
                    .child(
                        div()
                            .py(dp(8.))
                            .text_size(dp(15.))
                            .text_color(solid(self.look.palette.secondary))
                            .child(say(labels[ix])),
                    );
                self.pressable(row, cx, move |this, window, cx| this.pick(ix, window, cx))
            })
            .collect::<Vec<_>>();
        island
            .p(dp(6.))
            .child(
                self.dialog_title(title.clone())
                    .px(dp(12.))
                    .pt(dp(12.))
                    .pb(dp(8.)),
            )
            .child(
                div()
                    .id("clock-chips")
                    .max_h(dp(460.))
                    .overflow_y_scroll()
                    .children(rows),
            )
    }
}

/// Copies `file` into `~/.local/share/denial/statusbar-logo/` (under
/// `$XDG_DATA_HOME` when set), keeping its name; the folder holds the
/// latest picture only.
fn copy_logo(file: &std::path::Path) -> Result<std::path::PathBuf, String> {
    copy_image(file, "denial/statusbar-logo")
}

fn copy_image(file: &std::path::Path, subdir: &str) -> Result<std::path::PathBuf, String> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::Path::new(&home).join(".local/share"))
        })
        .ok_or("no home folder")?;
    let folder = data.join(subdir);
    let name = file.file_name().ok_or("no file name")?;
    let target = folder.join(name);
    if file == target {
        return Ok(target);
    }
    if let Ok(old) = std::fs::read_dir(&folder) {
        for each in old.flatten().filter(|each| each.path() != file) {
            let _ = std::fs::remove_file(each.path());
        }
    }
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    std::fs::copy(file, &target).map_err(|error| error.to_string())?;
    Ok(target)
}

/// White or black, whichever stands out more from the middle of `start`
/// and `end` (ColorUtils.calculateContrast).
fn contrasting(start: u32, end: u32) -> u32 {
    let channel = |shift: u32| {
        let mix = ((start >> shift & 0xff) + (end >> shift & 0xff)) as f32 / 2. / 255.;
        if mix <= 0.039_28 {
            mix / 12.92
        } else {
            ((mix + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0);
    if 1.05 / (l + 0.05) >= (l + 0.05) / 0.05 {
        0xffff_ffff
    } else {
        0xff00_0000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab_round_trip_keeps_the_hue() {
        let red = from_lab(54., 80., 67.);
        assert!((hue_of(red & 0xff_ffff) - 40.).abs() < 2.);
    }

    #[test]
    fn text_stands_out() {
        assert_eq!(contrasting(0xff000000, 0xff202020), 0xffffffff);
        assert_eq!(contrasting(0xffffffff, 0xffeeeeee), 0xff000000);
    }
}
