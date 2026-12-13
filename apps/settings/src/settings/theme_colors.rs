//! Android 17 "Colors" picker (Wallpaper colors + Other colors) and EvolutionX
//! Evolver Monet customization (custom seed, theme style, color fidelity,
//! contrast level).

use std::collections::HashMap;
use std::path::PathBuf;

use denial_look_gpui::{Icon, dp, island, say, solid};
use gpui::{Context, Div, FontWeight, Stateful, div, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Layer, Settings};
use crate::catalog::{Item, Kind, Source};
use crate::denial;

/// Android's GOOGLE_BLUE fallback when no wallpaper seed is available yet.
const GOOGLE_BLUE: u32 = 0xff1b_6ef3;

/// Static item used by EvolutionX's ColorPickerDialog for Custom Seed Color.
static CUSTOM_SEED_ITEM: Item = Item {
    key: "colors.custom_seed",
    title: "Custom seed color",
    detail: Some("Pick any seed color for Material You theming"),
    icon: Some(Icon::Palette),
    kind: Kind::Color(GOOGLE_BLUE),
    source: Source::Color("appearance.customAccentColor"),
    only: None,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::settings) enum ColorTab {
    #[default]
    Wallpaper,
    Other,
}

#[derive(Clone, Default)]
pub(in crate::settings) struct ThemeColors {
    pub(in crate::settings) tab: ColorTab,
    pub(in crate::settings) use_lock: bool,
    pub(in crate::settings) seeds: WallpaperSeeds,
}

#[derive(Clone, Default, Deserialize)]
pub(in crate::settings) struct WallpaperSeeds {
    #[serde(default)]
    pub(in crate::settings) home: Vec<WallpaperSeedEntry>,
    #[serde(default)]
    pub(in crate::settings) lock: Vec<WallpaperSeedEntry>,
}

#[derive(Clone, Deserialize)]
pub(in crate::settings) struct WallpaperSeedEntry {
    pub(in crate::settings) seed: u32,
    #[serde(default)]
    pub(in crate::settings) dark: HashMap<String, [u32; 3]>,
    #[serde(default)]
    pub(in crate::settings) light: HashMap<String, [u32; 3]>,
}

/// One preset circle in Android 17's "Other colors" tab (PixelThemesStub
/// `color_bundles` order).
struct OtherBundle {
    name: &'static str,
    seed: u32,
    style: &'static str,
    /// Top half (primary), bottom-left (secondary), bottom-right (tertiary).
    swatch: [u32; 3],
}

const OTHER_BUNDLES: &[OtherBundle] = &[
    OtherBundle {
        name: "Monochromatic",
        seed: 0xff66_6666,
        style: "monochromatic",
        swatch: [0xffc6_c6c6, 0xff91_9191, 0xff47_4747],
    },
    OtherBundle {
        name: "Red",
        seed: 0xffff_b2b5,
        style: "rainbow",
        swatch: [0xffff_b2b5, 0xffe0_8b8f, 0xffc8_a27a],
    },
    OtherBundle {
        name: "Orange",
        seed: 0xffff_b868,
        style: "rainbow",
        swatch: [0xffff_b868, 0xffe0_a066, 0xffb8_b87a],
    },
    OtherBundle {
        name: "Sun",
        seed: 0xffa6_6800,
        style: "tonalSpot",
        swatch: [0xffff_ba4c, 0xffd9_c2a3, 0xffb3_cc9e],
    },
    OtherBundle {
        name: "Yellow",
        seed: 0xffe9_c44a,
        style: "rainbow",
        swatch: [0xffe9_c44a, 0xffc9_b875, 0xff9d_c691],
    },
    OtherBundle {
        name: "Green",
        seed: 0xffba_f293,
        style: "rainbow",
        swatch: [0xffba_f293, 0xff95_c984, 0xff81_c5b5],
    },
    OtherBundle {
        name: "Carbon",
        seed: 0xff0a_8758,
        style: "tonalSpot",
        swatch: [0xff7c_daa8, 0xffb5_ccb9, 0xffa2_cedb],
    },
    OtherBundle {
        name: "Blue",
        seed: 0xff96_cbff,
        style: "rainbow",
        swatch: [0xff96_cbff, 0xff8c_b0d8, 0xffb8_a8df],
    },
    OtherBundle {
        name: "Classic",
        seed: 0xff1a_73e8,
        style: "tonalSpot",
        swatch: [0xffff_ffff, 0xff1a_73e8, 0xffa8_c7fa],
    },
    OtherBundle {
        name: "Indigo",
        seed: 0xffcb_bfff,
        style: "rainbow",
        swatch: [0xffcb_bfff, 0xffb0_a6d9, 0xffd8_a5c8],
    },
    OtherBundle {
        name: "Paper",
        seed: 0xff74_6bc1,
        style: "tonalSpot",
        swatch: [0xffc8_bfff, 0xffc8_c3dc, 0xffeb_b8cf],
    },
    OtherBundle {
        name: "Violet",
        seed: 0xfff5_acfb,
        style: "rainbow",
        swatch: [0xfff5_acfb, 0xffd4_9bd8, 0xffe6_9e9c],
    },
    // FRUIT_SALAD two-colour bundles
    OtherBundle {
        name: "Yellow & red",
        seed: 0xffff_eeb2,
        style: "fruitSalad",
        swatch: [0xffff_d97d, 0xffff_b4ab, 0xffe2_c28a],
    },
    OtherBundle {
        name: "Green & orange",
        seed: 0xffcc_ee99,
        style: "fruitSalad",
        swatch: [0xffb4_df7c, 0xffff_b868, 0xff9e_cc8c],
    },
    OtherBundle {
        name: "Blue & green",
        seed: 0xffb1_ebff,
        style: "fruitSalad",
        swatch: [0xff89_d5f5, 0xff9a_df9e, 0xff8f_c8d9],
    },
    OtherBundle {
        name: "Purple & blue",
        seed: 0xffeb_dcff,
        style: "fruitSalad",
        swatch: [0xffd2_bcff, 0xff96_cbff, 0xffb7_b8e8],
    },
    OtherBundle {
        name: "Pink & indigo",
        seed: 0xffff_d8eb,
        style: "fruitSalad",
        swatch: [0xffff_b1d8, 0xffbb_b0ff, 0xffe0_a8d0],
    },
];

/// Evolver Monet theme styles (matches SDK `ShellPaletteStyle`).
pub(super) const PALETTE_STYLES: &[(&str, &str)] = &[
    ("tonalSpot", "Tonal spot"),
    ("vibrant", "Vibrant"),
    ("expressive", "Expressive"),
    ("spritz", "Neutral (Spritz)"),
    ("rainbow", "Rainbow"),
    ("fruitSalad", "Fruit salad"),
    ("content", "Content"),
    ("monochromatic", "Monochromatic"),
];

const CONTRAST_STEPS: &[(f64, &str)] = &[
    (-0.5, "Low"),
    (0.0, "Standard"),
    (0.5, "Medium"),
    (1.0, "High"),
];

fn seeds_state_path() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_STATE_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("denial/wallpaper-seeds-v1.json"));
        }
    }
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".local/state/denial/wallpaper-seeds-v1.json"))
}

fn read_wallpaper_seeds() -> WallpaperSeeds {
    let Some(path) = seeds_state_path() else {
        return WallpaperSeeds::default();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return WallpaperSeeds::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn style_title(name: &str) -> &'static str {
    PALETTE_STYLES
        .iter()
        .find(|&&(id, _)| id == name)
        .map_or("Tonal spot", |&(_, label)| label)
}

/// 3-tone Android 17 Monet circle: top half primary, bottom-left secondary,
/// bottom-right tertiary, with a rounded-square ring when selected.
fn monet_circle(
    id: impl Into<gpui::ElementId>,
    swatch: [u32; 3],
    selected: bool,
    ring_color: u32,
) -> Stateful<Div> {
    let top = div()
        .w(dp(42.))
        .h(dp(21.))
        .bg(solid(swatch[0] & 0x00ff_ffff));
    let bottom = div()
        .w(dp(42.))
        .h(dp(21.))
        .flex()
        .child(div().w(dp(21.)).h(dp(21.)).bg(solid(swatch[1] & 0x00ff_ffff)))
        .child(div().w(dp(21.)).h(dp(21.)).bg(solid(swatch[2] & 0x00ff_ffff)));
    let disc = div()
        .size(dp(42.))
        .rounded_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(top)
        .child(bottom);

    let mut frame = div()
        .id(id)
        .flex_none()
        .size(dp(56.))
        .rounded(dp(18.))
        .flex()
        .items_center()
        .justify_center()
        .border(dp(2.5))
        .child(disc);
    if selected {
        frame = frame.border_color(solid(ring_color & 0x00ff_ffff));
    } else {
        frame = frame.border_color(gpui::transparent_black());
    }
    frame
}

impl Settings {
    pub(super) fn read_theme_colors(&mut self) {
        self.theme_colors.seeds = read_wallpaper_seeds();
        let source = self
            .kept("appearance.accentSource")
            .and_then(Value::as_str)
            .unwrap_or("wallpaper");
        self.theme_colors.use_lock = source == "lockWallpaper" && !self.theme_colors.seeds.lock.is_empty();
    }

    /// Summary shown under "Colors" on the Wallpaper and style page.
    pub(super) fn colors_summary(&self) -> gpui::SharedString {
        let source = self
            .kept("appearance.accentSource")
            .and_then(Value::as_str)
            .unwrap_or("wallpaper");
        let style = self
            .kept("appearance.paletteStyle")
            .and_then(Value::as_str)
            .unwrap_or("tonalSpot");
        let fidelity = self
            .kept("appearance.paletteFidelity")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let style_name = if fidelity {
            "Fidelity"
        } else {
            style_title(style)
        };
        match source {
            "wallpaper" => format!("Wallpaper colors · {style_name}").into(),
            "lockWallpaper" => format!("Lock wallpaper · {style_name}").into(),
            "custom" => {
                let argb = self
                    .kept("appearance.customAccentColor")
                    .and_then(Value::as_u64)
                    .map(|v| v as u32);
                if let Some(argb) = argb {
                    if let Some(bundle) = OTHER_BUNDLES
                        .iter()
                        .find(|b| b.seed == argb && b.style == style)
                    {
                        return bundle.name.into();
                    }
                }
                format!("Custom · {style_name}").into()
            }
            _ => style_name.into(),
        }
    }

    fn apply_wallpaper_palette(
        &mut self,
        source: &'static str,
        seed: Option<u32>,
        style: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.change(
            "Colors",
            move |document| {
                denial::put(document, "appearance.accentSource", json!(source));
                if let Some(argb) = seed {
                    denial::put(document, "appearance.customAccentColor", json!(argb as i64));
                }
                denial::put(document, "appearance.paletteStyle", json!(style));
                denial::put(document, "appearance.paletteFidelity", json!(false));
            },
            cx,
        );
    }

    pub(super) fn colors_screen(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let live = layer.live();
        let mut parts = Vec::new();

        let source = self
            .kept("appearance.accentSource")
            .and_then(Value::as_str)
            .unwrap_or("wallpaper");
        let current_style = self
            .kept("appearance.paletteStyle")
            .and_then(Value::as_str)
            .unwrap_or("tonalSpot");
        let current_custom = self
            .kept("appearance.customAccentColor")
            .and_then(Value::as_u64)
            .map(|v| v as u32)
            .unwrap_or(GOOGLE_BLUE);
        let dark_mode = self
            .kept("appearance.colorSchemePreference")
            .and_then(Value::as_str)
            .unwrap_or("preferDark")
            != "preferLight";
        let fidelity = self
            .kept("appearance.paletteFidelity")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let contrast = self
            .kept("appearance.paletteContrast")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);

        let ring_color = self.look.accent;
        let tab = self.theme_colors.tab;

        // Tab switcher ("Wallpaper colors" | "Other colors")
        let mut tab_pill = |id: &'static str, label: &'static str, target: ColorTab| {
            let active = tab == target;
            let pill = div()
                .id(id)
                .flex_1()
                .h(dp(40.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(if active {
                    solid(self.look.accent)
                } else {
                    gpui::transparent_black()
                })
                .child(
                    div()
                        .text_size(dp(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(solid(if active {
                            self.look.on_accent
                        } else {
                            self.look.palette.secondary
                        }))
                        .child(say(label)),
                );
            if live && !active {
                self.tappable(pill, cx, move |this, _, cx| {
                    this.theme_colors.tab = target;
                    cx.notify();
                })
            } else {
                pill
            }
        };
        parts.push(
            island(&self.look).p(dp(4.)).child(
                div()
                    .flex()
                    .gap(dp(4.))
                    .child(tab_pill("colors.tab.wall", "Wallpaper colors", ColorTab::Wallpaper))
                    .child(tab_pill("colors.tab.other", "Other colors", ColorTab::Other)),
            ),
        );

        // Main Android 17 Colors card
        let caption = match tab {
            ColorTab::Wallpaper => "Icons, text, and more match colors in your wallpaper",
            ColorTab::Other => "Choose any color for your icons, clock, and more",
        };
        let mut card = island(&self.look)
            .p(dp(16.))
            .flex()
            .flex_col()
            .gap(dp(14.))
            .child(
                div()
                    .text_size(dp(13.5))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say(caption)),
            );

        match tab {
            ColorTab::Wallpaper => {
                if !self.theme_colors.seeds.lock.is_empty() {
                    let use_lock = self.theme_colors.use_lock;
                    let mut src_pill = |id: &'static str, label: &'static str, lock: bool| {
                        let active = use_lock == lock;
                        let pill = div()
                            .id(id)
                            .px(dp(14.))
                            .h(dp(32.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .bg(if active {
                                solid(self.look.accent)
                            } else {
                                solid(self.look.palette.control)
                            })
                            .child(
                                div()
                                    .text_size(dp(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(solid(if active {
                                        self.look.on_accent
                                    } else {
                                        self.look.palette.secondary
                                    }))
                                    .child(say(label)),
                            );
                        if live && !active {
                            self.tappable(pill, cx, move |this, _, cx| {
                                this.theme_colors.use_lock = lock;
                                cx.notify();
                            })
                        } else {
                            pill
                        }
                    };
                    card = card.child(
                        div()
                            .flex()
                            .gap(dp(8.))
                            .child(src_pill("colors.src.home", "Home wallpaper", false))
                            .child(src_pill("colors.src.lock", "Lock wallpaper", true)),
                    );
                }

                let active_source = if self.theme_colors.use_lock {
                    "lockWallpaper"
                } else {
                    "wallpaper"
                };
                let seed_list = if self.theme_colors.use_lock {
                    &self.theme_colors.seeds.lock
                } else {
                    &self.theme_colors.seeds.home
                };

                const WALL_STYLES: &[&str] = &[
                    "tonalSpot",
                    "monochromatic",
                    "spritz",
                    "vibrant",
                    "expressive",
                ];

                let mut circles: Vec<Stateful<Div>> = Vec::new();
                if let Some(primary_entry) = seed_list.first() {
                    let map = if dark_mode {
                        &primary_entry.dark
                    } else {
                        &primary_entry.light
                    };
                    for (ix, &style_id) in WALL_STYLES.iter().enumerate() {
                        let swatch = map
                            .get(style_id)
                            .copied()
                            .unwrap_or([primary_entry.seed, primary_entry.seed, primary_entry.seed]);
                        let selected =
                            !fidelity && source == active_source && current_style == style_id;
                        let circle = monet_circle(
                            ("colors.wall.primary", ix),
                            swatch,
                            selected,
                            ring_color,
                        );
                        let circle = if live {
                            self.tappable(circle, cx, move |this, _, cx| {
                                this.apply_wallpaper_palette(active_source, None, style_id, cx);
                            })
                        } else {
                            circle
                        };
                        circles.push(circle);
                    }
                    // Additional extracted wallpaper seeds (2..4) as dynamic options
                    for (ix, entry) in seed_list.iter().skip(1).enumerate() {
                        let map = if dark_mode { &entry.dark } else { &entry.light };
                        let swatch = map
                            .get("tonalSpot")
                            .copied()
                            .unwrap_or([entry.seed, entry.seed, entry.seed]);
                        let selected = !fidelity
                            && source == "custom"
                            && current_custom == entry.seed
                            && current_style == "tonalSpot";
                        let seed = entry.seed;
                        let circle = monet_circle(
                            ("colors.wall.extra", ix),
                            swatch,
                            selected,
                            ring_color,
                        );
                        let circle = if live {
                            self.tappable(circle, cx, move |this, _, cx| {
                                this.apply_wallpaper_palette("custom", Some(seed), "tonalSpot", cx);
                            })
                        } else {
                            circle
                        };
                        circles.push(circle);
                    }
                } else {
                    // Fallback before shell has written wallpaper-seeds-v1.json
                    let selected = source == active_source && current_style == "tonalSpot";
                    let circle = monet_circle(
                        "colors.wall.fallback",
                        [GOOGLE_BLUE, 0xff56_5e71, 0xff70_5575],
                        selected,
                        ring_color,
                    );
                    let circle = if live {
                        self.tappable(circle, cx, move |this, _, cx| {
                            this.apply_wallpaper_palette(active_source, None, "tonalSpot", cx);
                        })
                    } else {
                        circle
                    };
                    circles.push(circle);
                }

                card = card.child(div().flex().flex_wrap().gap(dp(8.)).children(circles));
            }
            ColorTab::Other => {
                let circles = OTHER_BUNDLES.iter().enumerate().map(|(ix, bundle)| {
                    let selected = !fidelity
                        && source == "custom"
                        && current_custom == bundle.seed
                        && current_style == bundle.style;
                    let circle =
                        monet_circle(("colors.other", ix), bundle.swatch, selected, ring_color);
                    if live {
                        let seed = bundle.seed;
                        let style = bundle.style;
                        self.tappable(circle, cx, move |this, _, cx| {
                            this.apply_wallpaper_palette("custom", Some(seed), style, cx);
                        })
                    } else {
                        circle
                    }
                });
                card = card.child(div().flex().flex_wrap().gap(dp(8.)).children(circles));
            }
        }
        parts.push(card);

        // Dark theme switch (right under the palette card, as in Android 17)
        let dark_row = self
            .row("colors.dark", None, "Dark theme", None, (true, true))
            .child(self.toggle(dark_mode));
        parts.push(island(&self.look).child(self.live(dark_row, live, cx, move |this, _, cx| {
            let next = if dark_mode { "preferLight" } else { "preferDark" };
            this.change(
                "Dark theme",
                move |document| {
                    denial::put(document, "appearance.colorSchemePreference", json!(next));
                },
                cx,
            );
        })));

        // EvolutionX Evolver > Monet customization extras
        parts.push(self.chip_row("Monet customization"));

        // Custom seed color (opens EvolutionX ColorPickerDialog)
        let custom_row = self.color_row(
            &CUSTOM_SEED_ITEM,
            div().id("colors.custom_seed").px(dp(16.)).py(dp(12.)),
            live,
            cx,
        );

        // Theme style selector pills
        let style_pills = PALETTE_STYLES.iter().enumerate().map(|(ix, &(id, label))| {
            let active = !fidelity && current_style == id;
            let pill = div()
                .id(("colors.style", ix))
                .px(dp(12.))
                .h(dp(34.))
                .rounded_full()
                .flex()
                .items_center()
                .bg(if active {
                    solid(self.look.accent)
                } else {
                    solid(self.look.palette.control)
                })
                .child(
                    div()
                        .text_size(dp(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(solid(if active {
                            self.look.on_accent
                        } else {
                            self.look.palette.foreground
                        }))
                        .child(say(label)),
                );
            if live && !active {
                self.tappable(pill, cx, move |this, _, cx| {
                    this.change(
                        "Theme style",
                        move |document| {
                            denial::put(document, "appearance.paletteStyle", json!(id));
                            denial::put(document, "appearance.paletteFidelity", json!(false));
                        },
                        cx,
                    );
                })
            } else {
                pill
            }
        });
        let style_block = div()
            .px(dp(16.))
            .py(dp(12.))
            .flex()
            .flex_col()
            .gap(dp(10.))
            .child(
                div()
                    .text_size(dp(15.))
                    .text_color(solid(self.look.palette.foreground))
                    .child(say("Theme style")),
            )
            .child(div().flex().flex_wrap().gap(dp(8.)).children(style_pills));

        // Color fidelity switch
        let fidelity_row = self
            .row(
                "colors.fidelity",
                None,
                "Color fidelity",
                Some("Preserve the original seed color more accurately".into()),
                (false, false),
            )
            .child(self.toggle(fidelity));
        let fidelity_row = self.live(fidelity_row, live, cx, move |this, _, cx| {
            let next = !fidelity;
            this.change(
                "Color fidelity",
                move |document| {
                    denial::put(document, "appearance.paletteFidelity", json!(next));
                },
                cx,
            );
        });

        // Contrast level selector
        let contrast_pills = CONTRAST_STEPS.iter().enumerate().map(|(ix, &(value, label))| {
            let active = (contrast - value).abs() < 0.15;
            let pill = div()
                .id(("colors.contrast", ix))
                .flex_1()
                .h(dp(34.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(if active {
                    solid(self.look.accent)
                } else {
                    solid(self.look.palette.control)
                })
                .child(
                    div()
                        .text_size(dp(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(solid(if active {
                            self.look.on_accent
                        } else {
                            self.look.palette.foreground
                        }))
                        .child(say(label)),
                );
            if live && !active {
                self.tappable(pill, cx, move |this, _, cx| {
                    this.change(
                        "Contrast level",
                        move |document| {
                            denial::put(document, "appearance.paletteContrast", json!(value));
                        },
                        cx,
                    );
                })
            } else {
                pill
            }
        });
        let contrast_block = div()
            .px(dp(16.))
            .py(dp(12.))
            .flex()
            .flex_col()
            .gap(dp(10.))
            .child(
                div()
                    .text_size(dp(15.))
                    .text_color(solid(self.look.palette.foreground))
                    .child(say("Contrast level")),
            )
            .child(div().flex().gap(dp(6.)).children(contrast_pills));

        parts.push(
            island(&self.look)
                .flex()
                .flex_col()
                .child(custom_row)
                .child(self.separator(0.))
                .child(style_block)
                .child(self.separator(0.))
                .child(fidelity_row)
                .child(self.separator(0.))
                .child(contrast_block),
        );

        parts
    }
}
