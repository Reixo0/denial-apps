//! Markup's own icons, filled as Android's (Material icons, Apache 2.0),
//! served under `markup/`; everything else comes from the apps' shared set.
//! The pen and highlighter come in two parts, body and tip, so the tip can
//! wear the colour the tool draws with.

use std::borrow::Cow;

use gpui::{AssetSource, Hsla, Pixels, Result, SharedString, Svg, prelude::*, svg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Undo,
    Redo,
    Delete,
    Share,
    Crop,
    Text,
    Pen,
    PenTip,
    Highlighter,
    HighlighterTip,
    Eraser,
}

const ALL: [Glyph; 11] = [
    Glyph::Undo,
    Glyph::Redo,
    Glyph::Delete,
    Glyph::Share,
    Glyph::Crop,
    Glyph::Text,
    Glyph::Pen,
    Glyph::PenTip,
    Glyph::Highlighter,
    Glyph::HighlighterTip,
    Glyph::Eraser,
];

impl Glyph {
    fn name(self) -> &'static str {
        match self {
            Glyph::Undo => "undo",
            Glyph::Redo => "redo",
            Glyph::Delete => "delete",
            Glyph::Share => "share",
            Glyph::Crop => "crop",
            Glyph::Text => "text",
            Glyph::Pen => "pen",
            Glyph::PenTip => "pen-tip",
            Glyph::Highlighter => "highlighter",
            Glyph::HighlighterTip => "highlighter-tip",
            Glyph::Eraser => "eraser",
        }
    }

    fn path(self) -> String {
        format!("markup/{}.svg", self.name())
    }

    fn shape(self) -> &'static str {
        match self {
            Glyph::Undo => {
                "M12.5 8c-2.65 0-5.05.99-6.9 2.6L2 7v9h9l-3.62-3.62c1.39-1.16 3.16-1.88 5.12-1.88 3.54 0 6.55 2.31 7.6 5.5l2.37-.78C21.08 11.03 17.15 8 12.5 8z"
            }
            Glyph::Redo => {
                "M18.4 10.6C16.55 8.99 14.15 8 11.5 8c-4.65 0-8.58 3.03-9.96 7.22L3.9 16c1.05-3.19 4.05-5.5 7.6-5.5 1.95 0 3.73.72 5.12 1.88L13 16h9V7l-3.6 3.6z"
            }
            Glyph::Delete => {
                "M16 9v10H8V9h8m-1.5-6h-5l-1 1H5v2h14V4h-3.5l-1-1zM18 7H6v12c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7z"
            }
            Glyph::Share => {
                "M18 16.08c-.76 0-1.44.3-1.96.77L8.91 12.7c.05-.23.09-.46.09-.7s-.04-.47-.09-.7l7.05-4.11c.54.5 1.25.81 2.04.81 1.66 0 3-1.34 3-3s-1.34-3-3-3-3 1.34-3 3c0 .24.04.47.09.7L8.04 9.81C7.5 9.31 6.79 9 6 9c-1.66 0-3 1.34-3 3s1.34 3 3 3c.79 0 1.5-.31 2.04-.81l7.12 4.16c-.05.21-.08.43-.08.65 0 1.61 1.31 2.92 2.92 2.92s2.92-1.31 2.92-2.92-1.31-2.92-2.92-2.92z"
            }
            Glyph::Crop => {
                "M17 15h2V7c0-1.1-.9-2-2-2H9v2h8v8zM7 17V1H5v4H1v2h4v10c0 1.1.9 2 2 2h10v4h2v-4h4v-2H7z"
            }
            Glyph::Text => "M9 4v3h5v12h3V7h5V4H9zm-6 8h3v7h3v-7h3V9H3v3z",
            Glyph::Pen => "M14.6 4.2a2 2 0 0 1 2.8 0l2.4 2.4a2 2 0 0 1 0 2.8L10 19.2 4.8 14z",
            Glyph::PenTip => "M4.1 15.1 8.9 19.9 4.4 21.2a1.1 1.1 0 0 1-1.6-1.3z",
            Glyph::Highlighter => {
                "M15.5 2.5a1.6 1.6 0 0 1 2.3 0l3.7 3.7a1.6 1.6 0 0 1 0 2.3l-8 8-6-6z"
            }
            Glyph::HighlighterTip => {
                "M6.6 11.4l6 6-2.4 2.4H6.4l-2.6-2.6v-3.4zM3 20.6 5 18.6 6.4 20 5.8 21.4H3.4z"
            }
            Glyph::Eraser => {
                "M14.1 3.6a2 2 0 0 1 2.8 0l4.5 4.5a2 2 0 0 1 0 2.8L13 19.3h7v2H8.2l-4.7-4.7a2 2 0 0 1 0-2.8zM9 17.3h1.2l4.2-4.2-4.5-4.5-5 5z"
            }
        }
    }
}

/// `glyph`, `size` square, in `color` (GPUI paints an svg in its text color).
pub fn glyph(glyph: Glyph, size: Pixels, color: Hsla) -> Svg {
    svg()
        .path(glyph.path())
        .flex_none()
        .size(size)
        .text_color(color)
}

/// Markup's glyphs, then the shared icons.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(name) = path
            .strip_prefix("markup/")
            .and_then(|file| file.strip_suffix(".svg"))
        {
            return Ok(ALL.iter().find(|g| g.name() == name).map(|g| {
                Cow::Owned(
                    format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="black" d="{}"/></svg>"#,
                        g.shape()
                    )
                    .into_bytes(),
                )
            }));
        }
        denial_look_gpui::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut all: Vec<SharedString> = ALL
            .iter()
            .map(|g| SharedString::from(g.path()))
            .filter(|p| p.starts_with(path))
            .collect();
        all.extend(denial_look_gpui::Assets.list(path)?);
        Ok(all)
    }
}
