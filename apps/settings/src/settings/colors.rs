//! Colour settings, as EvolutionX's ColorPickerPreference has them: the row
//! shows the colour at its end, and a tap opens a dialog with a hex field,
//! a square (saturation across, value down) over a hue bar, six preset
//! colours, and the old colour beside the new one; a tap on the new one
//! keeps it.

use std::rc::Rc;

use denial_look::mobile::TOUCH;
use denial_look_gpui::{Icon, control_radius, dp, icon, say, solid};
use gpui::{
    Context, Div, FontWeight, Stateful, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use serde_json::{Value, json};

use super::lights::{BAR, KNOB, SQUARE, clear, to_hsv, to_rgb};
use super::parts::ROW_GAP;
use super::{Dialog, Settings};
use crate::catalog::{Item, Kind, Source};
use crate::denial;

/// ColorPickerDialog's preset panels: white, black, cyan, red, green and
/// yellow (android.graphics.Color's).
const PRESETS: [u32; 6] = [
    0xffffffff, 0xff000000, 0xff00ffff, 0xffff0000, 0xff00ff00, 0xffffff00,
];

/// `#AARRGGBB`, `#RRGGBB` or the same without `#`, as 0xAARRGGBB (opaque
/// when no alpha is given).
pub(super) fn parse_hex(typed: &str) -> Option<u32> {
    let hex = typed.trim().trim_start_matches('#');
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(0xff00_0000 | value),
        8 => Some(value),
        _ => None,
    }
}

fn hex(argb: u32) -> String {
    format!("#{argb:08X}")
}

/// 0xAARRGGBB as gpui's colour.
fn paint(argb: u32) -> gpui::Hsla {
    let mut ink: gpui::Hsla = solid(argb & 0x00ff_ffff);
    ink.a = (argb >> 24) as f32 / 255.0;
    ink
}

impl Settings {
    /// A colour setting's colour, 0xAARRGGBB.
    pub(super) fn color_of(&self, item: &Item) -> u32 {
        let Kind::Color(start) = item.kind else {
            return 0;
        };
        match item.source {
            Source::Color(path) => self
                .kept(path)
                .and_then(Value::as_i64)
                .map_or(start, |value| (value as u64 & 0xffff_ffff) as u32),
            _ => start,
        }
    }

    /// A colour row: its title, and the colour at its end in a small
    /// rounded square (ColorPickerPreference's preview).
    pub(super) fn color_row(
        &self,
        item: &'static Item,
        row: Stateful<Div>,
        live: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let swatch = div()
            .flex_none()
            .size(dp(30.))
            .rounded(dp(8.))
            .border(dp(1.))
            .border_color(solid(self.look.palette.secondary))
            .bg(paint(self.color_of(item)));
        let row = row.child(
            self.line(item.icon, item.title.into(), self.detail(item))
                .child(swatch),
        );
        self.live(row, live, cx, move |this, window, cx| {
            this.ask_color(item, window, cx)
        })
    }

    /// Opens the colour dialog on `item`'s colour.
    pub(super) fn ask_color(
        &mut self,
        item: &'static Item,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = self.color_of(item);
        self.hex_field
            .update(cx, |input, cx| input.set_text(hex(old), cx));
        self.show(
            Dialog::Color {
                item,
                old,
                hsv: to_hsv(old & 0x00ff_ffff),
                alpha: old >> 24,
            },
            cx,
        );
    }

    /// The colour being picked, 0xAARRGGBB.
    fn picking(&self) -> Option<(&'static Item, u32)> {
        match self.dialog.as_ref()? {
            (
                Dialog::Color {
                    item, hsv, alpha, ..
                },
                _,
            ) => Some((item, alpha << 24 | to_rgb(*hsv))),
            _ => None,
        }
    }

    /// Moves the picker to `argb`, and the hex field with it when `field`.
    fn pick_argb(&mut self, argb: u32, field: bool, cx: &mut Context<Self>) {
        if let Some((Dialog::Color { hsv, alpha, .. }, _)) = self.dialog.as_mut() {
            *hsv = to_hsv(argb & 0x00ff_ffff);
            *alpha = argb >> 24;
        }
        if field {
            self.hex_field
                .update(cx, |input, cx| input.set_text(hex(argb), cx));
        }
        cx.notify();
    }

    fn pick_hsv(&mut self, change: impl FnOnce(&mut [f32; 3]), cx: &mut Context<Self>) {
        if let Some((Dialog::Color { hsv, .. }, _)) = self.dialog.as_mut() {
            change(hsv);
        }
        if let Some((_, argb)) = self.picking() {
            self.hex_field
                .update(cx, |input, cx| input.set_text(hex(argb), cx));
        }
        cx.notify();
    }

    /// Enter in the hex field: the picker takes the typed colour.
    pub(super) fn submit_hex(&mut self, cx: &mut Context<Self>) {
        if let Some(argb) = parse_hex(self.hex_field.read(cx).text()) {
            self.pick_argb(argb, true, cx);
        }
    }

    /// Keeps the picked colour and closes the dialog.
    fn keep_color(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((item, argb)) = self.picking() else {
            return;
        };
        self.dismiss(window, cx);
        if let Source::Color(path) = item.source {
            self.change(
                item.title,
                move |document| {
                    denial::put(document, path, json!(argb as i64));
                    if path == "appearance.customAccentColor" {
                        denial::put(document, "appearance.accentSource", json!("custom"));
                    }
                },
                cx,
            );
        }
    }

    /// The dialog's body, under `island`.
    pub(super) fn color_dialog(
        &self,
        island: Stateful<Div>,
        item: &'static Item,
        old: u32,
        hsv: [f32; 3],
        alpha: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let new = alpha << 24 | to_rgb(hsv);
        let radius = control_radius(&self.look);
        let set = div()
            .id("hex-set")
            .flex_none()
            .size(dp(TOUCH))
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius)
            .child(icon(Icon::Check, dp(22.), solid(self.look.accent_text)));
        let set = self.pressable(set, cx, |this, _, cx| this.submit_hex(cx));
        let hex_row = div()
            .flex()
            .items_center()
            .gap(dp(10.))
            .child(div().text_size(dp(20.)).child(say("Hex:")))
            .child(div().flex_1().child(self.color_field(cx)))
            .child(set);

        let presets = PRESETS
            .iter()
            .enumerate()
            .map(|(ix, &argb)| {
                let panel = div()
                    .id(("color-preset", ix))
                    .flex_1()
                    .h(dp(30.))
                    .rounded(dp(6.))
                    .border(dp(1.))
                    .border_color(solid(self.look.palette.secondary))
                    .bg(paint(argb));
                self.pressable(panel, cx, move |this, _, cx| this.pick_argb(argb, true, cx))
            })
            .collect::<Vec<_>>();

        let panel = |id: &'static str, argb: u32| {
            div()
                .id(id)
                .flex_1()
                .h(dp(40.))
                .rounded(dp(8.))
                .border(dp(1.))
                .border_color(solid(self.look.palette.secondary))
                .bg(paint(argb))
        };
        let old_panel = self.pressable(panel("color-old", old), cx, |this, window, cx| {
            this.dismiss(window, cx)
        });
        let new_panel = self.pressable(panel("color-new", new), cx, |this, window, cx| {
            this.keep_color(window, cx)
        });
        let _ = item;

        island
            .gap(dp(10.))
            .px(dp(20.))
            .pt(dp(21.))
            .pb(dp(16.))
            .child(
                div()
                    .text_size(dp(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(say(item.title)),
            )
            .child(hex_row)
            .child(self.color_square(hsv, cx))
            .child(self.hue_bar(hsv, cx))
            .child(div().flex().gap(dp(6.)).children(presets))
            .child(
                div()
                    .flex()
                    .justify_center()
                    .text_color(solid(self.look.palette.secondary))
                    .child(say("Tap a color below to apply")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(ROW_GAP))
                    .child(old_panel)
                    .child(div().text_size(dp(20.)).child("\u{2192}"))
                    .child(new_panel),
            )
    }

    fn color_field(&self, cx: &mut Context<Self>) -> Div {
        let _ = cx;
        div()
            .h(dp(TOUCH))
            .px(dp(12.))
            .flex()
            .items_center()
            .rounded(control_radius(&self.look))
            .bg(denial_look_gpui::control_fill(&self.look))
            .child(self.hex_field.clone())
    }

    /// Saturation across and value down at the picked hue.
    fn color_square(&self, [h, s, v]: [f32; 3], cx: &mut Context<Self>) -> Div {
        let pure = to_rgb([h, 1.0, 1.0]);
        let radius = px(self.look.group_radius() / 2.0);
        div()
            .relative()
            .h(dp(SQUARE))
            .rounded(radius)
            .bg(solid(pure))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius)
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(solid(0xffffff), 0.),
                        linear_color_stop(clear(0xffffff), 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius)
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(clear(0x000000), 0.),
                        linear_color_stop(solid(0x000000), 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(s))
                    .top(relative(1.0 - v))
                    .ml(-dp(KNOB / 2.))
                    .mt(-dp(KNOB / 2.))
                    .size(dp(KNOB))
                    .rounded_full()
                    .border(dp(3.))
                    .border_color(solid(0xffffff))
                    .bg(solid(to_rgb([h, s, v]))),
            )
            .child(self.color_drag(
                "color.square",
                0.0,
                cx,
                Rc::new(|this, x, y, _, cx| {
                    this.pick_hsv(
                        |hsv| {
                            hsv[1] = x;
                            hsv[2] = 1.0 - y;
                        },
                        cx,
                    )
                }),
            ))
    }

    /// The rainbow of hues, its knob at the picked one.
    fn hue_bar(&self, [h, _, _]: [f32; 3], cx: &mut Context<Self>) -> Div {
        let stops = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0].map(|n| to_rgb([n / 6.0, 1.0, 1.0]));
        let rainbow = div()
            .absolute()
            .left(dp(KNOB / 2.))
            .right(dp(KNOB / 2.))
            .top(dp((TOUCH - BAR) / 2.))
            .h(dp(BAR))
            .flex()
            .rounded_full()
            .children(stops.windows(2).enumerate().map(|(ix, pair)| {
                div()
                    .flex_1()
                    .h_full()
                    .when(ix == 0, |part| part.rounded_l_full())
                    .when(ix == 5, |part| part.rounded_r_full())
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(solid(pair[0]), 0.),
                        linear_color_stop(solid(pair[1]), 1.),
                    ))
            }));
        let knob = div()
            .absolute()
            .left(dp(KNOB / 2.))
            .right(dp(KNOB / 2.))
            .top_0()
            .bottom_0()
            .child(
                div()
                    .absolute()
                    .left(relative(h))
                    .ml(-dp(KNOB / 2.))
                    .top(dp((TOUCH - KNOB) / 2.))
                    .size(dp(KNOB))
                    .rounded_full()
                    .border(dp(3.))
                    .border_color(solid(0xffffff))
                    .bg(solid(to_rgb([h, 1.0, 1.0]))),
            );
        div()
            .relative()
            .h(dp(TOUCH))
            .child(rainbow)
            .child(knob)
            .child(self.color_drag(
                "color.hue",
                KNOB / 2.,
                cx,
                Rc::new(|this, x, _, _, cx| this.pick_hsv(|hsv| hsv[0] = x, cx)),
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_reads_both_lengths() {
        assert_eq!(parse_hex("#ff76c124"), Some(0xff76_c124));
        assert_eq!(parse_hex("76C124"), Some(0xff76_c124));
        assert_eq!(parse_hex("#80000000"), Some(0x8000_0000));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("#gg0000"), None);
        assert_eq!(hex(0xff76_c124), "#FF76C124");
    }
}
