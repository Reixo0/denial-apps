//! Markup: the screenshot editor, as the app Android's screenshot preview
//! opens (Google Markup, EvolutionX's config_screenshotEditor), so it is a
//! window of its own: in Recents, left with Home, back from Recents.
//!
//! `denial-markup [--colors role=rrggbb,...] [--from x,y,w,h] SCREENSHOT.png`:
//! Denial's shell passes the Monet roles of its phone theme, so the editor
//! wears the same colours as the rest of the phone, and where the preview's
//! picture is, so the editor grows out of it.

mod icons;
mod ink;
mod markup;
mod text;

use std::path::PathBuf;

use gpui::{
    App, Bounds, Focusable, KeyBinding, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, prelude::*, px, size,
};
use gpui_platform::application;

use crate::markup::{Back, Colors, Markup};

const APP_ID: &str = "org.denialwm.Markup";

fn main() {
    let mut colors = Colors::default();
    let mut from = None;
    let mut path = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--colors" {
            if let Some(list) = args.next() {
                colors.parse(&list);
            }
        } else if arg == "--from" {
            // The preview's picture on the screen, logical pixels: the
            // window starts under Denial's status strip.
            let rect: Vec<f32> = args
                .next()
                .unwrap_or_default()
                .split(',')
                .filter_map(|v| v.parse().ok())
                .collect();
            if let [x, y, w, h] = rect[..] {
                from = Some([x, y - denial_look::mobile::STATUS_STRIP, w, h]);
            }
        } else {
            path = Some(PathBuf::from(arg));
        }
    }
    let Some(path) = path else {
        eprintln!(
            "usage: denial-markup [--colors role=rrggbb,...] [--from x,y,w,h] SCREENSHOT.png"
        );
        std::process::exit(2);
    };
    let picture = match tiny_skia::Pixmap::load_png(&path) {
        Ok(picture) => picture,
        Err(error) => {
            eprintln!("denial-markup: cannot read {}: {error}", path.display());
            std::process::exit(1);
        }
    };
    application()
        .with_assets(icons::Assets)
        .run(move |cx: &mut App| {
            text::register(cx);
            denial_look_gpui::input::bind_keys(cx);
            // Denial's Back gesture arrives as KEY_BACK, which GPUI names `back`.
            cx.bind_keys([
                KeyBinding::new("back", Back, None),
                KeyBinding::new("escape", Back, None),
            ]);
            let bounds = Bounds::centered(None, size(px(540.), px(1100.)), cx);
            let window = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_background: WindowBackgroundAppearance::Transparent,
                    titlebar: Some(TitlebarOptions {
                        title: Some("Markup".into()),
                        ..Default::default()
                    }),
                    app_id: Some(APP_ID.into()),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| Markup::new(path, picture, colors, from, window, cx)),
            );
            // GPUI opens windows asynchronously.
            cx.spawn(async move |cx| {
                let window = match window.await {
                    Ok(window) => window,
                    Err(error) => {
                        eprintln!("markup: opening the window failed: {error}");
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                cx.update(|cx| {
                    window
                        .update(cx, |view, window, cx| {
                            window.set_rem_size(denial_look_gpui::dp(16.));
                            window.focus(&view.focus_handle(cx), cx);
                        })
                        .unwrap();
                    cx.on_window_closed(|cx, _| cx.quit()).detach();
                    cx.activate(true);
                });
            })
            .detach();
        });
}
