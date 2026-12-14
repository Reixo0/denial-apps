//! What Settings lists: its pages, in groups on the home screen, and the
//! settings on each page, in sections. Wi-Fi, the mobile network,
//! Bluetooth, the display and the battery are real and have screens of
//! their own. A setting on a page says where its value lives (`Source`):
//! in Denial's settings document, in Denial's volume, worked out by
//! Settings itself, or made up for now, kept by the app (`values`) and
//! reaching nothing on the phone.

use denial_look_gpui::Icon;
use std::sync::atomic::{AtomicBool, Ordering};

/// Pages of one kind, one island on the home screen.
pub struct Group {
    pub title: &'static str,
    pub pages: &'static [Page],
}

pub struct Page {
    /// For `settings <page>`, and the start of its items' keys.
    pub id: &'static str,
    pub title: &'static str,
    pub icon: Icon,
    /// What the page holds, under its title on the home screen.
    pub summary: &'static str,
    pub content: Content,
}

pub enum Content {
    /// Settings in sections, kept by the app.
    Settings(&'static [Section]),
    /// The phone's Wi-Fi, through its manager: screens of their own.
    Wifi,
    /// The modem, through dmail.
    Mobile,
    /// Bluetooth, through BlueZ.
    Bluetooth,
    /// Wi-Fi hotspot, through NetworkManager.
    Hotspot,
    /// WireGuard and VPN profiles, through NetworkManager.
    Vpn,
    /// The battery, through UPower.
    Battery,
    /// The display, through deniald.
    Display,
    /// The RGB lights, through their LEDs. Listed only on a phone with them.
    Lights,
    /// What the game mode slider does, for nx809j-slider. Listed only with
    /// it.
    Slider,
    /// The keyboard's languages: on, off, and downloads.
    KeyboardLanguages,
    /// Gaming: controller emulation and custom performance profile.
    Gaming,
    /// What the phone is, from the kernel, BlueZ, dmail and deniald.
    About,
    /// The storage: used and free, and what uses it.
    Storage,
    /// The camera, the microphone and location, for every app and each,
    /// through the phone's privacy service; then settings in sections.
    Privacy(&'static [Section]),
    /// Settings in sections, then the apps installed.
    Apps(&'static [Section]),
    /// Android through Droidloom: the switch in sections, then how it runs
    /// and its apps.
    Android(&'static [Section]),
    /// The monitor beside the phone: its scale, then settings in sections.
    /// Listed only while one is plugged in.
    Monitor(&'static [Section]),
    /// Written, but shown nowhere until the phone has it.
    Hidden(#[expect(dead_code, reason = "shown once the phone has it")] &'static [Section]),
    /// Listed, but not on the phone yet: its row shows faint and opens
    /// nothing.
    Unavailable,
}

/// Settings that belong together: one island, under a chip when titled.
pub struct Section {
    pub title: Option<&'static str>,
    pub items: &'static [Item],
    /// Not on the phone yet: the island says this instead of its items,
    /// which stay here for when it is.
    pub pending: Option<&'static str>,
}

pub struct Item {
    /// Unique in the app: the page's id, a dot, the setting's name.
    pub key: &'static str,
    pub title: &'static str,
    pub detail: Option<&'static str>,
    pub icon: Option<Icon>,
    pub kind: Kind,
    pub source: Source,
    /// Shown only while another row, by its key, has one of these options
    /// picked.
    pub only: Option<(&'static str, &'static [usize])>,
}

/// Where a setting's value lives.
#[derive(Clone, Copy)]
pub enum Source {
    /// Made up: kept by Settings, reaching nothing.
    Made,
    /// Not on the phone yet: the row shows faint on its kind's start and
    /// cannot be changed.
    Fixed,
    /// A key in Denial's settings document, by its path
    /// (`notifications.doNotDisturb`): a toggle's on or off.
    Denial(&'static str),
    /// A choice in Denial's document: the words its options are kept as.
    Words(&'static str, &'static [&'static str]),
    /// A number in Denial's document, from the first to the second, on a
    /// slider.
    Range(&'static str, f32, f32),
    /// A choice in Denial's document kept as a whole number: the numbers
    /// its options are kept as.
    Numbers(&'static str, &'static [i64]),
    /// A colour in Denial's document, kept as the whole number 0xAARRGGBB.
    Color(&'static str),
    /// The media volume, through Denial.
    Volume,
    /// Faint, showing the media volume: the phone has one volume for now.
    SameAsVolume,
    /// Worked out by Settings by the item's key: the screen lock, the
    /// lock's delay, the accent, the wallpaper.
    Own,
}

impl Source {
    /// Whether the row can be changed.
    pub fn changes(self) -> bool {
        !matches!(self, Source::Fixed | Source::SameAsVolume)
    }
}

pub enum Kind {
    /// On or off, and which it starts as.
    Toggle(bool),
    /// A level from 0 to 1, and where it starts.
    Slider(f32),
    /// A few short options side by side, and the one it starts on.
    Segmented(&'static [&'static str], usize),
    /// Options picked in a dialog, and the one it starts on.
    Choice(&'static [&'static str], usize),
    /// A value to read, not to change.
    Info(&'static str),
    /// A button; the chip it shows says what it did.
    Action(&'static str),
    /// A row that opens a screen of its own, its value at its end.
    Opens,
    /// A colour, 0xAARRGGBB, and the one it starts as: picked in a dialog
    /// (EvolutionX's ColorPickerPreference), shown at the row's end.
    Color(u32),
}

const fn item(key: &'static str, title: &'static str, kind: Kind) -> Item {
    Item {
        key,
        title,
        detail: None,
        icon: None,
        kind,
        source: Source::Made,
        only: None,
    }
}

impl Item {
    const fn detail(mut self, detail: &'static str) -> Self {
        self.detail = Some(detail);
        self
    }

    const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    const fn from(mut self, source: Source) -> Self {
        self.source = source;
        self
    }

    const fn fixed(self) -> Self {
        self.from(Source::Fixed)
    }

    const fn denial(self, path: &'static str) -> Self {
        self.from(Source::Denial(path))
    }

    const fn only(mut self, key: &'static str, options: &'static [usize]) -> Self {
        self.only = Some((key, options));
        self
    }
}

const fn section(title: &'static str, items: &'static [Item]) -> Section {
    Section {
        title: Some(title),
        items,
        pending: None,
    }
}

/// A section with no chip over it: a page's first, main switch.
const fn lead(items: &'static [Item]) -> Section {
    Section {
        title: None,
        items,
        pending: None,
    }
}

impl Section {
    const fn pending(mut self, said: &'static str) -> Self {
        self.pending = Some(said);
        self
    }
}

/// The switch on the fingerprint screen, over the fingers.
pub static FINGERPRINT_UNLOCK: Item = item(
    "fingerprint.unlock",
    "Unlock with a fingerprint",
    Kind::Toggle(true),
)
.icon(Icon::Fingerprint)
.denial("lockScreen.fingerprintUnlock");

pub static FINGERPRINT_SCREEN_OFF: Item = item(
    "fingerprint.screenoff",
    "Screen-off fingerprint unlock",
    Kind::Toggle(true),
)
.detail("Unlock using fingerprint when the screen is off")
.denial("lockScreen.screenOffFingerprintUnlock");

/// The accent colours to pick besides the wallpaper's, as Denial keeps
/// them: ARGB.
pub const ACCENTS: [(&str, u32); 6] = [
    ("Lavender", 0xFFD0BCFF),
    ("Blue", 0xFF8AB4F8),
    ("Teal", 0xFF5EC4C0),
    ("Green", 0xFF8FD9A8),
    ("Amber", 0xFFF2B35E),
    ("Rose", 0xFFF28AA8),
];

/// How long the session stays open once the screen goes dark, in seconds;
/// "Never" follows them in the choice.
pub const LOCK_DELAYS: [(&str, u32); 6] = [
    ("Instantly", 0),
    ("5 seconds", 5),
    ("30 seconds", 30),
    ("1 minute", 60),
    ("5 minutes", 5 * 60),
    ("10 minutes", 10 * 60),
];

/// EvolutionX's status bar date formats (status_bar_date_format_entries_values),
/// java.text.SimpleDateFormat patterns; its "Custom" entry is not here yet.
pub const DATE_FORMATS: &[&str] = &[
    "dd/MM/yy",
    "MM/dd/yy",
    "yyyy-MM-dd",
    "yyyy-dd-MM",
    "dd-MM-yyyy",
    "MM-dd-yyyy",
    "MMM dd",
    "MMM dd, yyyy",
    "MMMM dd, yyyy",
    "EEE",
    "EEE dd",
    "EEE dd/MM",
    "EEE MM/dd",
    "EEE dd MMM",
    "EEE MMM dd",
    "EEE MMMM dd",
    "EEEE dd/MM",
    "EEEE MM/dd",
];

pub static GROUPS: &[Group] = &[
    Group {
        title: "Connections",
        pages: &[
            Page {
                id: "wifi",
                title: "Wi-Fi",
                icon: Icon::Wifi,
                summary: "Networks, scanning, saved passwords",
                content: Content::Wifi,
            },
            Page {
                id: "mobile",
                title: "Mobile network",
                icon: Icon::Network,
                summary: "Data, SIM, network",
                content: Content::Mobile,
            },
            Page {
                id: "bluetooth",
                title: "Bluetooth",
                icon: Icon::Bluetooth,
                summary: "Paired devices, visibility",
                content: Content::Bluetooth,
            },
            Page {
                id: "hotspot",
                title: "Hotspot",
                icon: Icon::Hotspot,
                summary: "Share this phone's connection",
                content: Content::Hotspot,
            },
            Page {
                id: "vpn",
                title: "VPN",
                icon: Icon::Shield,
                summary: "WireGuard and VPN profiles",
                content: Content::Vpn,
            },
        ],
    },
    Group {
        title: "Device",
        pages: &[
            Page {
                id: "display",
                title: "Display",
                icon: Icon::Display,
                summary: "Brightness, appearance, timeout",
                content: Content::Display,
            },
            Page {
                id: "lights",
                title: "Lights",
                icon: Icon::Light,
                summary: "Logo, triggers, fan",
                content: Content::Lights,
            },
            Page {
                id: "slider",
                title: "Slider",
                icon: Icon::Slider,
                summary: "What the game mode slider does",
                content: Content::Slider,
            },
            Page {
                id: "gamemode",
                title: "Game Mode",
                icon: Icon::Gamepad,
                summary: "Controller emulator, clocks, cooling",
                content: Content::Gaming,
            },
            Page {
                id: "monitor",
                title: "Monitor",
                icon: Icon::Computer,
                summary: "Scale, windows, wallpaper",
                content: Content::Monitor(&[section(
                    "Desktop",
                    &[
                        item(
                            "monitor.layout",
                            "Windows",
                            Kind::Segmented(&["Stacking", "Tiling", "Scrolling"], 0),
                        )
                        .from(Source::Words(
                            "layout.windowLayout",
                            &["stacking", "dwindle", "scrolling"],
                        )),
                        item("monitor.corners", "Roundness", Kind::Slider(0.25)).from(
                            Source::Range("appearance.monitorCornerRadiusScale", 0.0, 2.0),
                        ),
                        item("monitor.wallpaper", "Wallpaper", Kind::Opens)
                            .icon(Icon::Photos)
                            .from(Source::Own),
                    ],
                )]),
            },
            Page {
                id: "sound",
                title: "Sound and vibration",
                icon: Icon::Speaker,
                summary: "Volume, ringtone, vibration",
                content: Content::Settings(&[
                    section(
                        "Volume",
                        &[
                            item("sound.media", "Media", Kind::Slider(0.5)).from(Source::Volume),
                            item("sound.ring", "Ring", Kind::Slider(0.7))
                                .from(Source::SameAsVolume),
                            item("sound.alarm", "Alarms", Kind::Slider(0.8))
                                .from(Source::SameAsVolume),
                            item(
                                "sound.alarmOutput",
                                "Alarm output",
                                Kind::Choice(
                                    &["Speaker and headphones", "Speaker only", "Current output"],
                                    0,
                                ),
                            )
                            .detail("Where alarms play when headphones are connected")
                            .from(Source::Words(
                                "sound.alarmOutput",
                                &["both", "speaker", "output"],
                            )),
                            item("sound.appvolume", "Per-app volume", Kind::Toggle(true))
                                .detail("Show per-app volume control in the volume dialog when apps play audio")
                                .denial("sound.appVolume"),
                        ],
                    ),
                    section(
                        "Calls",
                        &[
                            item(
                                "sound.ringtone",
                                "Ringtone",
                                Kind::Choice(&["Denial", "Glass", "Pulse", "Morning", "Silent"], 0),
                            )
                            .fixed(),
                            item("sound.vibrate", "Vibrate for calls", Kind::Toggle(true))
                                .icon(Icon::Vibrate)
                                .fixed(),
                        ],
                    ),
                    section(
                        "Feedback",
                        &[
                            item("sound.touch", "Touch sounds", Kind::Toggle(false)).fixed(),
                            item("sound.keys", "Keyboard vibration", Kind::Toggle(true))
                                .denial("sound.keyboardVibration"),
                        ],
                    ),
                ]),
            },
            Page {
                id: "notifications",
                title: "Notifications",
                icon: Icon::Bell,
                summary: "Do not disturb, lock screen",
                content: Content::Settings(&[
                    lead(&[
                        item("notifications.dnd", "Do not disturb", Kind::Toggle(false))
                            .detail("No popups, sounds or vibration")
                            .icon(Icon::Moon)
                            .denial("notifications.doNotDisturb"),
                    ]),
                    section(
                        "Lock screen",
                        &[
                            item(
                                "notifications.lock",
                                "On the lock screen",
                                Kind::Choice(&["Show all", "Show none"], 0),
                            )
                            .from(Source::Words(
                                "notifications.lockPreview",
                                &["full", "hidden"],
                            )),
                            item("notifications.wake", "Wake the screen", Kind::Toggle(true))
                                .detail("When a notification arrives")
                                .denial("notifications.wakeScreen"),
                        ],
                    ),
                    section(
                        "Recently sent",
                        &[
                            item(
                                "notifications.messages",
                                "Messages",
                                Kind::Info("2 min ago"),
                            )
                            .icon(Icon::Message),
                            item("notifications.calls", "Calls", Kind::Info("1 h ago"))
                                .icon(Icon::Phone),
                        ],
                    )
                    .pending("Not available yet"),
                ]),
            },
            Page {
                id: "battery",
                title: "Battery",
                icon: Icon::Battery,
                summary: "Level, health",
                content: Content::Battery,
            },
            Page {
                id: "storage",
                title: "Storage",
                icon: Icon::Storage,
                summary: "Used and free space",
                content: Content::Storage,
            },
        ],
    },
    Group {
        title: "Personal",
        pages: &[
            Page {
                id: "style",
                title: "Wallpaper and style",
                icon: Icon::Palette,
                summary: "Wallpaper, accent, glass",
                content: Content::Settings(&[
                    lead(&[
                        item("style.wallpaper", "Wallpaper", Kind::Opens)
                            .icon(Icon::Photos)
                            .from(Source::Own),
                        item("style.accent", "Colors", Kind::Opens)
                            .icon(Icon::Palette)
                            .from(Source::Own),
                    ]),
                    // EvolutionX's Display > Allow window-level blurs.
                    section(
                        "Blur",
                        &[
                            item(
                                "style.blurs",
                                "Allow window-level blurs",
                                Kind::Toggle(true),
                            )
                            .denial("home.windowBlurs"),
                            item("style.blurstrength", "Blur strength", Kind::Slider(1.0))
                                .from(Source::Range("home.blurStrength", 0.0, 1.0))
                                .only("style.blurs", &[1]),
                        ],
                    ),
                    section(
                        "Shape",
                        &[item("style.corners", "Roundness", Kind::Slider(0.5))
                            .from(Source::Range("appearance.cornerRadiusScale", 0.0, 2.0))],
                    ),
                    section(
                        "Lock screen",
                        &[
                            item("style.clock", "Clock size", Kind::Slider(0.5))
                                .from(Source::Range("lockScreen.clockScale", 0.65, 1.4)),
                            item("style.dim", "Dim the wallpaper", Kind::Slider(0.0))
                                .from(Source::Range("lockScreen.dimAmount", 0.0, 0.85)),
                            item("style.blur", "Blur the wallpaper", Kind::Slider(0.0))
                                .from(Source::Range("lockScreen.blurRadius", 0.0, 32.0)),
                        ],
                    ),
                ]),
            },
            Page {
                id: "homescreen",
                title: "Home",
                icon: Icon::Home,
                summary: "Home screen",
                content: Content::Settings(&[
                    lead(&[item(
                        "homescreen.rotate",
                        "Rotate the home and lock screens",
                        Kind::Toggle(true),
                    )
                    .detail("Turn with the phone when auto-rotate is on; apps always do")
                    .denial("home.rotate")]),
                    // Lawnchair's Home screen, Dock and At a Glance settings.
                    section(
                        "Home screen",
                        &[
                            item(
                                "homescreen.columns",
                                "Columns",
                                Kind::Segmented(&["3", "4", "5", "6", "7"], 2),
                            )
                            .from(Source::Numbers("home.columns", &[3, 4, 5, 6, 7])),
                            item(
                                "homescreen.rows",
                                "Rows",
                                Kind::Choice(&["3", "4", "5", "6", "7", "8", "9"], 3),
                            )
                            .from(Source::Numbers("home.rows", &[3, 4, 5, 6, 7, 8, 9])),
                            item("homescreen.iconsize", "Icon size", Kind::Slider(0.5))
                                .from(Source::Range("home.iconSizeFactor", 0.5, 1.5)),
                            item("homescreen.labels", "Show icon labels", Kind::Toggle(true))
                                .denial("home.showLabels"),
                            item("homescreen.labelsize", "Label size", Kind::Slider(0.5))
                                .from(Source::Range("home.labelSizeFactor", 0.5, 1.5))
                                .only("homescreen.labels", &[1]),
                            item("homescreen.wrap", "Auto-adapt icons", Kind::Toggle(false))
                                .detail("Put icons without an Android shape on a white circle")
                                .denial("home.wrapIcons"),
                        ],
                    ),
                    section(
                        "Dock",
                        &[
                            item("homescreen.dock", "Show dock", Kind::Toggle(true))
                                .denial("home.showDock"),
                            item(
                                "homescreen.dockicons",
                                "Number of icons",
                                Kind::Segmented(&["3", "4", "5", "6", "7"], 2),
                            )
                            .from(Source::Numbers("home.dockIcons", &[3, 4, 5, 6, 7]))
                            .only("homescreen.dock", &[1]),
                        ],
                    ),
                    section(
                        "At a Glance",
                        &[
                            item("homescreen.glancetime", "Show the time", Kind::Toggle(true))
                                .denial("home.glanceShowsTime"),
                        ],
                    ),
                ]),
            },
            Page {
                id: "security",
                title: "Lock screen and security",
                icon: Icon::Lock,
                summary: "Screen lock, fingerprint",
                content: Content::Settings(&[
                    section(
                        "Unlocking",
                        &[
                            item(
                                "security.lock",
                                "Screen lock",
                                Kind::Choice(&["PIN", "Password"], 1),
                            )
                            .icon(Icon::Lock)
                            .from(Source::Own),
                            item("security.pin", "Change PIN", Kind::Opens)
                                .from(Source::Own)
                                .only("security.lock", &[0]),
                            item(
                                "security.pin.autoconfirm",
                                "Auto-confirm unlock",
                                Kind::Toggle(false),
                            )
                            .detail("Unlock automatically if you input a correct PIN. This is slightly less secure than tapping Enter to confirm.")
                            .denial("lockScreen.autoPinConfirm")
                            .only("security.lock", &[0]),
                            item(
                                "security.pin.privacy",
                                "Enhanced PIN privacy",
                                Kind::Toggle(false),
                            )
                            .detail("Disable animations while entering PIN")
                            .denial("lockScreen.enhancedPinPrivacy")
                            .only("security.lock", &[0]),
                            item(
                                "security.pin.scramble",
                                "Scramble PIN layout",
                                Kind::Toggle(false),
                            )
                            .detail("Randomize keypad numbers each time")
                            .denial("lockScreen.scramblePinLayout")
                            .only("security.lock", &[0]),
                            item("security.fingerprint", "Fingerprint", Kind::Opens)
                                .icon(Icon::Fingerprint)
                                .from(Source::Own),
                            item(
                                "security.after",
                                "Lock after the screen goes off",
                                Kind::Choice(
                                    &[
                                        "Instantly",
                                        "5 seconds",
                                        "30 seconds",
                                        "1 minute",
                                        "5 minutes",
                                        "10 minutes",
                                        "Never",
                                    ],
                                    0,
                                ),
                            )
                            .from(Source::Own),
                        ],
                    ),
                    section(
                        "Lock screen",
                        &[
                            item("security.aod", "Always show the clock", Kind::Toggle(false))
                                .detail("Uses a little more battery")
                                .fixed(),
                        ],
                    ),
                ]),
            },
            Page {
                id: "privacy",
                title: "Privacy",
                icon: Icon::Shield,
                summary: "Camera, microphone, location",
                content: Content::Privacy(&[section(
                    "Passwords",
                    &[item(
                        "privacy.reveal",
                        "Show letters as you type",
                        Kind::Toggle(true),
                    )
                    .fixed()],
                )]),
            },
        ],
    },
    // EvolutionX's own settings (Settings > Evolver), with its keys, options,
    // ranges and defaults (Evolution-X/packages_apps_Settings).
    Group {
        title: "Evolver",
        pages: &[
            Page {
                id: "themes",
                title: "Themes",
                icon: Icon::Palette,
                summary: "Visual effects, UDFPS, screen off animation",
                content: Content::Settings(&[section(
                    "Visual effects",
                    &[
                        item(
                            "themes.screenoff",
                            "Screen off animation",
                            Kind::Choice(&["Default", "CRT", "Scale"], 0),
                        )
                        .from(Source::Words(
                            "animations.screenOffAnimation",
                            &["default", "crt", "scale"],
                        )),
                        item(
                            "themes.udfpsicon",
                            "UDFPS icon",
                            Kind::Choice(&["Android 16", "Outline", "Minimal", "Ring"], 0),
                        )
                        .from(Source::Words(
                            "lockScreen.udfpsIcon",
                            &["default", "outline", "minimal", "ring"],
                        )),
                        item(
                            "themes.udfpsanim",
                            "UDFPS animation",
                            Kind::Choice(&["None", "Pulse", "Ripple", "Orbit", "Glow"], 1),
                        )
                        .from(Source::Words(
                            "lockScreen.udfpsAnimation",
                            &["none", "pulse", "ripple", "orbit", "glow"],
                        )),
                    ],
                )]),
            },
            Page {
            id: "lockscreen",
            title: "Lock screen",
            icon: Icon::Lock,
            summary: "Interface, Now Playing, fingerprint",
            content: Content::Settings(&[
                section(
                    "Clock",
                    &[item("lockscreen.clocks", "Lockscreen Clocks", Kind::Opens)
                        .detail("Set your clock style and widgets")
                        .fixed()],
                ),
                section(
                    "Media",
                    &[
                        item("lockscreen.nowplaying", "Now Playing", Kind::Opens)
                            .detail("Show currently playing music info on the lock screen and AOD"),
                        item("lockscreen.edgelight", "Edge light", Kind::Opens)
                            .detail("Light up the edges of the screen on notification pulse"),
                        item("lockscreen.mediaart", "Media cover art", Kind::Opens)
                            .detail("Display media cover art when available"),
                        item("lockscreen.pulse", "Pulse visualizer", Kind::Opens)
                            .detail("Show a bar visualizer on the lock screen while music is playing")
                            .fixed(),
                    ],
                ),
                section(
                    "Interface",
                    &[
                        item("lockscreen.aod", "Always-on display", Kind::Toggle(false))
                            .detail("Show the clock and info while the screen is off")
                            .denial("lockScreen.alwaysOnDisplay"),
                        item("lockscreen.ambientwallpaper", "Ambient wallpaper", Kind::Toggle(false))
                            .detail("Show the lock screen wallpaper on ambient display")
                            .denial("lockScreen.ambientWallpaper"),
                        item("lockscreen.depth", "Depth wallpaper", Kind::Toggle(false))
                            .detail("Draw the wallpaper subject in front of the lock screen clock")
                            .denial("lockScreen.depthWallpaper"),
                        item("lockscreen.chargingstats", "Charging stats", Kind::Toggle(true))
                            .detail("Display current, voltage, wattage, and temperature while charging")
                            .denial("lockScreen.chargingStats"),
                    ],
                ),
                section(
                    "Shortcuts",
                    &[
                        item(
                            "lockscreen.shortcut.left",
                            "Left shortcut",
                            Kind::Choice(&["None", "Flashlight", "Camera", "Do not disturb", "Mute"], 1),
                        )
                        .from(Source::Words(
                            "lockScreen.leftShortcut",
                            &["none", "flashlight", "camera", "dnd", "mute"],
                        )),
                        item(
                            "lockscreen.shortcut.right",
                            "Right shortcut",
                            Kind::Choice(&["None", "Flashlight", "Camera", "Do not disturb", "Mute"], 2),
                        )
                        .from(Source::Words(
                            "lockScreen.rightShortcut",
                            &["none", "flashlight", "camera", "dnd", "mute"],
                        )),
                    ],
                ),
                section(
                    "Weather",
                    &[
                        item("lockscreen.smartspace", "Smartspace", Kind::Toggle(true))
                            .detail("Show Google Smartspace when available")
                            .fixed(),
                        item("lockscreen.weathersettings", "Weather settings", Kind::Opens)
                            .detail("Set up icon pack and weather service")
                            .fixed(),
                        item("lockscreen.weather", "Weather", Kind::Toggle(false))
                            .detail("Display current weather on the lock screen")
                            .fixed(),
                        item("lockscreen.weatherlocation", "Show location", Kind::Toggle(false))
                            .detail("Display the current weather location")
                            .fixed(),
                        item("lockscreen.weathertext", "Show condition", Kind::Toggle(true))
                            .detail("Display the current weather condition")
                            .fixed(),
                        item("lockscreen.weatherwind", "Wind info", Kind::Toggle(false))
                            .detail("Display current wind speed and direction")
                            .fixed(),
                        item("lockscreen.weatherhumidity", "Humidity info", Kind::Toggle(false))
                            .detail("Display current humidity percentage")
                            .fixed(),
                    ],
                ),
                section(
                    "Charging effects",
                    &[item("lockscreen.charginganimation", "Charging animation", Kind::Opens)
                        .detail("Show visual effects when charging on the lock screen or AOD")],
                ),
                section(
                    "Fingerprint",
                    &[
                        item("lockscreen.ripple", "Ripple animation", Kind::Toggle(true))
                            .detail("Show ripple animation when unlocked with fingerprint")
                            .denial("lockScreen.fingerprintRipple"),
                        item("lockscreen.fpsuccess", "Authentication success vibration", Kind::Toggle(true))
                            .detail("Vibrate when fingerprint authentication is successful")
                            .denial("lockScreen.fingerprintSuccessVibrate"),
                        item("lockscreen.fperror", "Authentication error vibration", Kind::Toggle(true))
                            .detail("Vibrate when fingerprint authentication fails")
                            .denial("lockScreen.fingerprintErrorVibrate"),
                    ],
                ),
                section(
                    "Power menu",
                    &[item("lockscreen.powermenu", "Show on secure lock screen", Kind::Toggle(true))
                        .detail("Show the power menu while the device is locked")
                        .denial("lockScreen.powerMenuOnLockScreen")],
                ),
            ]),
        },
        Page {
            id: "statusbar",
            title: "Status bar",
            icon: Icon::Settings,
            summary: "Gestures, clock, battery, padding",
            content: Content::Settings(&[
                section(
                    "Gestures",
                    &[
                        item("statusbar.sleep", "Tap to sleep", Kind::Toggle(true))
                            .detail("Double-tap on the status bar or lockscreen to turn off the display")
                            .denial("statusBar.tapToSleep"),
                        item("statusbar.brightness", "Brightness control", Kind::Toggle(false))
                            .detail("Adjust brightness by sliding across the status bar")
                            .denial("statusBar.brightnessControl"),
                        item(
                            "statusbar.brightnesslock",
                            "Brightness control on lockscreen",
                            Kind::Toggle(false),
                        )
                        .detail("Allow brightness control on the lock screen status bar")
                        .denial("statusBar.brightnessControlLockscreen")
                        .only("statusbar.brightness", &[1]),
                        item(
                            "statusbar.pulldown",
                            "Quick pulldown",
                            Kind::Choice(
                                &[
                                    "Off",
                                    "Right",
                                    "Left",
                                    "Always show quick settings on status bar pull down",
                                ],
                                0,
                            ),
                        )
                        .from(Source::Numbers("statusBar.quickPulldown", &[0, 1, 2, 3])),
                    ],
                ),
                section(
                    "Features",
                    &[
                        item("statusbar.lyrics", "Status bar lyrics", Kind::Toggle(false))
                            .detail("Show lyrics in status bar")
                            .denial("statusBar.lyrics"),
                        item("statusbar.dynamicbar", "Dynamic Bar", Kind::Opens)
                            .detail("Show a dynamic chip in the status bar for live events"),
                        item("statusbar.cutout", "Cutout progress ring", Kind::Opens)
                            .detail("Show a progress ring around the camera cutout"),
                        item("statusbar.traffic", "Network traffic monitor", Kind::Opens)
                            .detail("Display and customize current network traffic levels"),
                    ],
                ),
                section(
                    "Battery",
                    &[item("statusbar.batterybar", "Battery bar", Kind::Opens)
                        .detail("Display and customize a battery bar above the status bar")],
                ),
                section(
                    "Icons",
                    &[
                        item("statusbar.tuner", "Status bar tuner", Kind::Opens)
                            .detail("Choose which system icons can be shown"),
                        item(
                            "statusbar.clockposition",
                            "Clock position",
                            Kind::Choice(&["Right", "Center", "Left"], 2),
                        )
                        .from(Source::Numbers("statusBar.clockPosition", &[0, 1, 2])),
                        item(
                            "statusbar.clockchip",
                            "Clock background chip",
                            Kind::Choice(CLOCK_CHIPS, 0),
                        )
                        .from(Source::Numbers(
                            "statusBar.clockChip",
                            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
                        )),
                        item(
                            "statusbar.clockchip.start",
                            "Gradient start color",
                            Kind::Color(0xffff6b6b),
                        )
                        .detail("Color at the start of the gradient")
                        .from(Source::Color("statusBar.clockChipGradientStart"))
                        .only("statusbar.clockchip", &[13]),
                        item(
                            "statusbar.clockchip.end",
                            "Gradient end color",
                            Kind::Color(0xff4ecdc4),
                        )
                        .detail("Color at the end of the gradient")
                        .from(Source::Color("statusBar.clockChipGradientEnd"))
                        .only("statusbar.clockchip", &[13]),
                        item(
                            "statusbar.clockchip.angle",
                            "Gradient angle",
                            Kind::Slider(0.0),
                        )
                        .detail("Direction of the gradient (0\u{b0} = left to right, 90\u{b0} = top to bottom)")
                        .from(Source::Range("statusBar.clockChipGradientAngle", 0.0, 360.0))
                        .only("statusbar.clockchip", &[13]),
                        item(
                            "statusbar.clockchip.mask",
                            "Clock text style",
                            Kind::Choice(&["Default", "Transparent (mask)"], 0),
                        )
                        .from(Source::Numbers("statusBar.clockChipMaskText", &[0, 1]))
                        .only("statusbar.clockchip", &[13]),
                        item("statusbar.btbattery", "Bluetooth battery status", Kind::Toggle(true))
                            .detail("Display battery status for the connected Bluetooth device, if available")
                            .denial("statusBar.bluetoothBattery"),
                        item("statusbar.colored", "Colored icons", Kind::Toggle(false))
                            .detail("Use launcher icons for app notifications")
                            .denial("statusBar.coloredIcons"),
                        item("statusbar.notifcount", "Notification count", Kind::Toggle(false))
                            .detail("Display the number of pending notifications on each app icon")
                            .denial("statusBar.notificationCount"),
                    ],
                ),
                section(
                    "Clock & date",
                    &[
                        item("statusbar.autohide", "Auto-hide", Kind::Toggle(false))
                            .detail("Hide the clock when the launcher is visible")
                            .denial("statusBar.clockAutoHide"),
                        item("statusbar.seconds", "Clock seconds", Kind::Toggle(false))
                            .detail("Display seconds next to the clock in the status bar")
                            .denial("statusBar.clockSeconds"),
                        item("statusbar.period", "Period separator", Kind::Toggle(false))
                            .detail("Show the time with a period instead of a colon (10.45 instead of 10:45)")
                            .denial("statusBar.clockPeriodSeparator"),
                        item("statusbar.bold", "Bold clock", Kind::Toggle(false))
                            .detail("Show the status bar clock in bold text")
                            .denial("statusBar.clockBold"),
                        item(
                            "statusbar.ampm",
                            "AM/PM style",
                            Kind::Choice(&["Hidden", "Normal", "Small"], 0),
                        )
                        .from(Source::Numbers("statusBar.amPm", &[2, 0, 1])),
                        item(
                            "statusbar.date",
                            "Date",
                            Kind::Choice(&["Hidden", "Small", "Normal"], 0),
                        )
                        .from(Source::Numbers("statusBar.dateDisplay", &[0, 1, 2])),
                        item(
                            "statusbar.dateposition",
                            "Date position",
                            Kind::Choice(&["Left of time", "Right of time"], 0),
                        )
                        .from(Source::Numbers("statusBar.datePosition", &[0, 1]))
                        .only("statusbar.date", &[1, 2]),
                        item(
                            "statusbar.datestyle",
                            "Date style",
                            Kind::Choice(&["Normal", "Lowercase", "Uppercase"], 0),
                        )
                        .from(Source::Numbers("statusBar.dateStyle", &[0, 1, 2]))
                        .only("statusbar.date", &[1, 2]),
                        item(
                            "statusbar.dateformat",
                            "Date format",
                            Kind::Choice(DATE_FORMATS, 9),
                        )
                        .from(Source::Words("statusBar.dateFormat", DATE_FORMATS))
                        .only("statusbar.date", &[1, 2]),
                    ],
                ),
                section(
                    "Battery",
                    &[
                        item(
                            "statusbar.batterystyle",
                            "Battery style",
                            Kind::Choice(
                                &["Icon landscape (right)", "Circle", "Dotted circle", "Text"],
                                0,
                            ),
                        )
                        .from(Source::Numbers("statusBar.batteryStyle", &[0, 1, 3, 2])),
                        item(
                            "statusbar.batterypercent",
                            "Battery percentage",
                            Kind::Choice(&["Hidden", "Inside the icon", "Next to the icon"], 0),
                        )
                        .from(Source::Numbers("statusBar.batteryPercent", &[0, 1, 2]))
                        .only("statusbar.batterystyle", &[0, 1, 2]),
                    ],
                ),
                section(
                    "Carrier label",
                    &[item(
                        "statusbar.carrier",
                        "Show carrier label",
                        Kind::Choice(
                            &[
                                "Never",
                                "Lockscreen only",
                                "Status bar only",
                                "Lockscreen & status bar",
                            ],
                            1,
                        ),
                    )
                    .from(Source::Numbers("statusBar.carrierLabel", &[0, 1, 2, 3])),
                    item("statusbar.customcarrier", "Custom carrier label", Kind::Opens)
                        .only("statusbar.carrier", &[1, 2, 3])],
                ),
                section(
                    "Logo",
                    &[
                        item("statusbar.logo", "Logo", Kind::Toggle(false))
                            .detail("Display a custom logo on the status bar")
                            .denial("statusBar.logo"),
                        item(
                            "statusbar.logo.position",
                            "Logo position",
                            Kind::Choice(&["Left", "Right"], 0),
                        )
                        .from(Source::Numbers("statusBar.logoPosition", &[0, 1]))
                        .only("statusbar.logo", &[1]),
                        item("statusbar.logo.style", "Logo style", Kind::Choice(LOGO_STYLES, 0))
                            .from(Source::Numbers(
                                "statusBar.logoStyle",
                                &[
                                    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17,
                                    18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32,
                                    33, 34,
                                ],
                            ))
                            .only("statusbar.logo", &[1]),
                        item(
                            "statusbar.logo.image",
                            "Select custom logo image",
                            Kind::Opens,
                        )
                        .only("statusbar.logo.style", &[34]),
                        item(
                            "statusbar.logo.color",
                            "Color",
                            Kind::Choice(&["Default (White)", "Accent", "Custom"], 0),
                        )
                        .from(Source::Numbers("statusBar.logoColor", &[0, 1, 2]))
                        .only("statusbar.logo", &[1]),
                        item(
                            "statusbar.logo.custom",
                            "Custom",
                            Kind::Color(0xffffffff),
                        )
                        .from(Source::Color("statusBar.logoColorCustom"))
                        .only("statusbar.logo.color", &[2]),
                    ],
                ),
                section(
                    "Extra padding",
                    &[
                        item("statusbar.padstart", "Start padding", Kind::Slider(0.5))
                            .from(Source::Range("statusBar.paddingStart", -30.0, 30.0)),
                        item("statusbar.padtop", "Top padding", Kind::Slider(0.5))
                            .from(Source::Range("statusBar.paddingTop", -30.0, 30.0)),
                        item("statusbar.padend", "End padding", Kind::Slider(0.5))
                            .from(Source::Range("statusBar.paddingEnd", -30.0, 30.0)),
                    ],
                ),
            ]),
        },
        Page {
            id: "quicksettings",
            title: "Quick settings",
            icon: Icon::Gridlines,
            summary: "Brightness slider, layout, footer",
            content: Content::Settings(&[
                section(
                    "Interface",
                    &[
                        item("quicksettings.header", "Header image", Kind::Opens)
                            .detail("Select a background image for quick settings"),
                        item(
                            "quicksettings.clock",
                            "QS header clock style",
                            Kind::Choice(&["Default", "Chip", "Oxygen", "Analog", "Simple"], 0),
                        )
                        .from(Source::Numbers("quickSettings.headerClockStyle", &[0, 1, 2, 3, 4])),
                        item("quicksettings.waveform", "Waveform seekbar", Kind::Toggle(true))
                            .detail("Show an animated waveform effect for media playback progress")
                            .denial("quickSettings.mediaWaveform"),
                        item("quicksettings.squiggle", "Squiggle animation", Kind::Toggle(true))
                            .detail("Show seekbar squiggle animation in the media panel during playback")
                            .denial("quickSettings.mediaSquiggle"),
                        item("quicksettings.compactmedia", "Compact media player", Kind::Toggle(false))
                            .detail("Use compact mode for the quick settings media player")
                            .denial("quickSettings.compactMedia"),
                    ],
                ),
                section(
                    "Brightness slider",
                    &[
                        item(
                            "quicksettings.brightness",
                            "Brightness slider",
                            Kind::Choice(&["Never show", "Show when expanded", "Always show"], 1),
                        )
                        .from(Source::Numbers("quickSettings.brightnessSlider", &[0, 1, 2])),
                        item(
                            "quicksettings.slidermode",
                            "Slider mode",
                            Kind::Choice(
                                &[
                                    "Only brightness slider",
                                    "Both brightness and volume sliders",
                                    "Volume slider below brightness slider",
                                    "Only volume slider",
                                ],
                                0,
                            ),
                        )
                        .from(Source::Numbers("quickSettings.sliderMode", &[0, 1, 2, 3])),
                        item(
                            "quicksettings.slidershape",
                            "Brightness slider shape",
                            Kind::Choice(&["Default", "Circle", "Rounded square", "Square"], 0),
                        )
                        .from(Source::Numbers("quickSettings.brightnessSliderShape", &[0, 1, 2, 3])),
                        item("quicksettings.sliderposition", "Slider position", Kind::Segmented(&["Top", "Bottom"], 0))
                            .from(Source::Numbers("quickSettings.sliderPosition", &[0, 1])),
                        item("quicksettings.sliderhaptic", "Haptic feedback", Kind::Toggle(true))
                            .detail("Vibrate when adjusting brightness with the slider")
                            .denial("quickSettings.brightnessSliderHaptic"),
                        item("quicksettings.autobrightness", "Auto-brightness icon", Kind::Toggle(true))
                            .detail("Show adaptive brightness toggle next to the slider")
                            .denial("quickSettings.autoBrightnessButton"),
                        item("quicksettings.ringer", "Ringer mode", Kind::Toggle(true))
                            .detail("Show ringer mode icon with the volume slider")
                            .denial("quickSettings.showRingerMode"),
                    ],
                ),
                section(
                    "Layout",
                    &[
                        item("quicksettings.panelstyle", "QS panel style", Kind::Segmented(&["Card", "Classic"], 0))
                            .from(Source::Numbers("quickSettings.panelStyle", &[0, 1])),
                        item(
                            "quicksettings.tileshape",
                            "Tile shape",
                            Kind::Choice(
                                &["Dynamic", "Rounded square (smooth)", "Rounded square", "Square", "Circle"],
                                0,
                            ),
                        )
                        .from(Source::Numbers("quickSettings.tileShape", &[0, 1, 2, 3, 4])),
                        item(
                            "quicksettings.iconshape",
                            "Tile icon shape",
                            Kind::Choice(&["Default", "Circle", "Rounded square", "Square", "Squircle"], 0),
                        )
                        .from(Source::Numbers("quickSettings.tileIconShape", &[0, 1, 2, 3, 4])),
                        item("quicksettings.hidelabel", "Hide label", Kind::Toggle(false))
                            .detail("Show icon only in tile")
                            .denial("quickSettings.hideLabel"),
                        item(
                            "quicksettings.tileanimation",
                            "Tile animation",
                            Kind::Choice(
                                &[
                                    "Default", "Bounce", "Ripple", "Flip", "Fade", "Pulse", "Shake", "Wobble",
                                    "Spin", "Squish", "Tilt",
                                ],
                                0,
                            ),
                        )
                        .from(Source::Numbers("quickSettings.tileAnimation", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10])),
                        item("quicksettings.columns", "Columns & rows", Kind::Opens)
                            .detail("Customize QS columns and rows"),
                        item("quicksettings.tilehaptic", "Haptic feedback", Kind::Toggle(true))
                            .detail("Vibrate when tapping QS tiles")
                            .denial("quickSettings.tileHaptic"),
                    ],
                ),
                section(
                    "Footer",
                    &[
                        item("quicksettings.datausage", "Data usage", Kind::Toggle(false))
                            .detail("Display data usage in the quick settings footer")
                            .denial("quickSettings.dataUsage"),
                        item(
                            "quicksettings.datausagewindow",
                            "Data usage period",
                            Kind::Segmented(&["Daily", "Weekly"], 0),
                        )
                        .from(Source::Numbers("quickSettings.dataUsageWindow", &[0, 1]))
                        .only("quicksettings.datausage", &[1]),
                        item("quicksettings.edit", "Edit tiles icon", Kind::Toggle(true))
                            .denial("quickSettings.showEdit"),
                        item("quicksettings.power", "Power menu shortcut", Kind::Toggle(true))
                            .denial("quickSettings.showPowerMenu"),
                        item("quicksettings.settings", "Settings shortcut", Kind::Toggle(true))
                            .denial("quickSettings.showSettings"),
                    ],
                ),
                section(
                    "Lock screen",
                    &[
                        item("quicksettings.lockpull", "QS pull on secure lock screen", Kind::Toggle(true))
                            .detail("Allow swiping down on the lock screen to open quick settings")
                            .denial("quickSettings.lockPull"),
                        item("quicksettings.securetiles", "Secure tiles require unlock", Kind::Toggle(true))
                            .detail("Require unlocking before interacting with secure tiles")
                            .denial("quickSettings.secureTilesRequireUnlock"),
                    ],
                ),
            ]),
        },
        Page {
            id: "powermenu",
            title: "Power menu",
            icon: Icon::Settings,
            summary: "Advanced restart",
            content: Content::Settings(&[
                section(
                    "Advanced reboot options",
                    &[
                        item("powermenu.advanced", "Advanced restart", Kind::Toggle(true))
                            .detail("Include options to restart into Android, recovery, bootloader or shell in the power menu")
                            .denial("power.advancedRestart"),
                        item("powermenu.advancedsecured", "Show on secure lock screen", Kind::Toggle(true))
                            .detail("Display advanced restart options on the secure lock screen")
                            .denial("power.advancedRestartSecured")
                            .only("powermenu.advanced", &[1]),
                    ],
                ),
            ]),
        },
        Page {
            id: "gestures",
            title: "Gestures",
            icon: Icon::Slider,
            summary: "Navigation pill, predictive back, edge sensitivity",
            content: Content::Settings(&[
                section(
                    "Navigation bar",
                    &[
                        item("gestures.navbarhint", "Navigation bar hint", Kind::Toggle(true))
                            .detail("Show the gesture navigation pill at the bottom of the screen")
                            .denial("gestures.navigationBarHint"),
                        item("gestures.predictiveback", "Predictive back animations", Kind::Toggle(true))
                            .detail("Preview the home screen behind the app while swiping back")
                            .denial("gestures.predictiveBack"),
                    ],
                ),
                section(
                    "Back gesture",
                    &[
                        item("gestures.backarrow", "Show back arrow", Kind::Toggle(true))
                            .detail("Show an animated arrow when swiping from the screen edge")
                            .denial("gestures.backGestureArrow"),
                        item("gestures.backhaptic", "Haptic feedback", Kind::Toggle(true))
                            .detail("Vibrate when the back gesture activates")
                            .denial("gestures.backGestureHaptic"),
                        item(
                            "gestures.backheight",
                            "Back gesture height",
                            Kind::Choice(&["Low", "Medium", "High", "Full"], 3),
                        )
                        .detail("Screen edge height that triggers the back gesture")
                        .from(Source::Numbers("gestures.backGestureHeight", &[0, 1, 2, 3])),
                        item(
                            "gestures.leftsensitivity",
                            "Left edge sensitivity",
                            Kind::Choice(&["Low", "Default", "High"], 1),
                        )
                        .from(Source::Numbers("gestures.backSensitivityLeft", &[0, 1, 2])),
                        item(
                            "gestures.rightsensitivity",
                            "Right edge sensitivity",
                            Kind::Choice(&["Low", "Default", "High"], 1),
                        )
                        .from(Source::Numbers("gestures.backSensitivityRight", &[0, 1, 2])),
                    ],
                ),
                section(
                    "Screenshot",
                    &[item(
                        "gestures.screenshotflash",
                        "Show screenshot flash",
                        Kind::Toggle(true),
                    )
                    .detail("Briefly flash the screen when a screenshot is taken")
                    .denial("gestures.screenshotFlash")],
                ),
            ]),
        }],
    },
    Group {
        title: "System",
        pages: &[
            Page {
                id: "apps",
                title: "Apps",
                icon: Icon::Apps,
                summary: "Installed apps, defaults",
                content: Content::Apps(&[section(
                    "Defaults",
                    &[
                        item("apps.sms", "Messages", Kind::Choice(&["Messages"], 0))
                            .icon(Icon::Message)
                            .fixed(),
                        item("apps.phone", "Phone", Kind::Choice(&["Calls"], 0))
                            .icon(Icon::Phone)
                            .fixed(),
                    ],
                )]),
            },
            Page {
                id: "android",
                title: "Android (Droidloom)",
                icon: Icon::Android,
                summary: "Android apps, through Droidloom",
                content: Content::Android(&[lead(&[item(
                    "android.run",
                    "Run Android apps",
                    Kind::Toggle(true),
                )
                .detail("In their own windows, through Droidloom")
                .icon(Icon::Android)
                .from(Source::Own)])]),
            },
            Page {
                id: "language",
                title: "Language and keyboard",
                icon: Icon::Language,
                summary: "Language, keyboard",
                content: Content::Settings(&[
                    lead(&[item(
                        "language.system",
                        "Language",
                        Kind::Choice(&["English", "简体中文"], 0),
                    )
                    .icon(Icon::Language)
                    .from(Source::Own)]),
                    section(
                        "Keyboard",
                        &[
                            item("language.languages", "Languages", Kind::Opens)
                                .detail("Layouts, words and next words, and more to download")
                                .icon(Icon::Language),
                            item("language.pckeys", "PC keys row", Kind::Toggle(false))
                                .detail("Esc, Tab, Ctrl, Alt, Home, End, arrows")
                                .denial("osk.pcKeys"),
                            item("language.correct", "Autocorrect", Kind::Toggle(true))
                                .detail("Fix misspelt words as you type")
                                .denial("osk.autocorrect"),
                            item(
                                "language.popup",
                                "Show the key you press",
                                Kind::Toggle(false),
                            )
                            .fixed(),
                            item("language.height", "Keyboard height", Kind::Slider(0.5)).fixed(),
                        ],
                    ),
                ]),
            },
            Page {
                id: "time",
                title: "Date and time",
                icon: Icon::Recent,
                summary: "Time zone, 24-hour clock",
                content: Content::Settings(&[
                    lead(&[
                        item("time.auto", "Set the time by itself", Kind::Toggle(true))
                            .detail("From the network")
                            .from(Source::Own),
                        item("time.date", "Date", Kind::Opens)
                            .from(Source::Own)
                            .only("time.auto", &[0]),
                        item("time.time", "Time", Kind::Opens)
                            .from(Source::Own)
                            .only("time.auto", &[0]),
                    ]),
                    section(
                        "Clock",
                        &[
                            item("time.zone", "Time zone", Kind::Opens)
                                .icon(Icon::Location)
                                .from(Source::Own),
                            item("time.24", "24-hour clock", Kind::Toggle(true))
                                .detail("17:45 rather than 5:45 PM")
                                .denial("localization.twentyFourHourClock"),
                        ],
                    ),
                ]),
            },
            Page {
                id: "accessibility",
                title: "Accessibility",
                icon: Icon::Accessibility,
                summary: "Motion, text, contrast",
                content: Content::Hidden(&[
                    section(
                        "Seeing",
                        &[
                            item("accessibility.bold", "Bold text", Kind::Toggle(false)),
                            item(
                                "accessibility.contrast",
                                "Higher contrast",
                                Kind::Toggle(false),
                            )
                            .detail("Islands get less see-through"),
                        ],
                    ),
                    section(
                        "Motion",
                        &[
                            item("accessibility.motion", "Reduce motion", Kind::Toggle(false))
                                .detail("Screens change without moving"),
                            item(
                                "accessibility.hold",
                                "Touch and hold delay",
                                Kind::Segmented(&["Short", "Medium", "Long"], 0),
                            ),
                        ],
                    ),
                ]),
            },
            Page {
                id: "updates",
                title: "Updates",
                icon: Icon::Update,
                summary: "Denial 0.9 · up to date",
                content: Content::Hidden(&[
                    lead(&[
                        item("updates.state", "Up to date", Kind::Info("Denial 0.9"))
                            .detail("Checked today at 09:12")
                            .icon(Icon::Update),
                    ]),
                    section(
                        "Updates",
                        &[
                            item(
                                "updates.check",
                                "Check for updates",
                                Kind::Action("No new update"),
                            ),
                            item(
                                "updates.channel",
                                "Channel",
                                Kind::Segmented(&["Stable", "Beta", "Nightly"], 0),
                            ),
                            item("updates.wifi", "Download on Wi-Fi only", Kind::Toggle(true)),
                        ],
                    ),
                ]),
            },
            Page {
                id: "about",
                title: "About phone",
                icon: Icon::Info,
                summary: "Name, model, versions",
                content: Content::About,
            },
        ],
    },
];

/// Whether a monitor is plugged in beside the phone, as Settings last
/// found: its page is listed only then.
static MONITOR: AtomicBool = AtomicBool::new(false);
static LIGHTS: AtomicBool = AtomicBool::new(false);
static SLIDER: AtomicBool = AtomicBool::new(false);

pub fn set_monitor(plugged: bool) {
    MONITOR.store(plugged, Ordering::Relaxed);
}

pub fn set_slider(present: bool) {
    SLIDER.store(present, Ordering::Relaxed);
}

pub fn set_lights(present: bool) {
    LIGHTS.store(present, Ordering::Relaxed);
}

/// Whether the home screen lists `page` now.
pub fn shown(page: &Page) -> bool {
    match page.content {
        Content::Hidden(_) => false,
        Content::Monitor(_) => MONITOR.load(Ordering::Relaxed),
        Content::Lights => LIGHTS.load(Ordering::Relaxed),
        Content::Slider => SLIDER.load(Ordering::Relaxed),
        _ => true,
    }
}

/// The pages the home screen lists, in their groups' order.
pub fn listed() -> impl Iterator<Item = &'static Page> {
    GROUPS
        .iter()
        .flat_map(|group| group.pages)
        .filter(|page| shown(page))
}

/// The page with id `id`, if it opens.
pub fn page(id: &str) -> Option<&'static Page> {
    every_page().find(|page| page.id == id && !matches!(page.content, Content::Unavailable))
}

/// The listed pages and the pages opened from their rows.
fn every_page() -> impl Iterator<Item = &'static Page> {
    listed().chain(SUB_PAGES.iter().map(|(_, page)| page))
}

/// The page an Opens row with key `key` opens, if it is one of
/// [`SUB_PAGES`].
pub fn sub_page(key: &str) -> Option<&'static Page> {
    SUB_PAGES
        .iter()
        .map(|(_, page)| page)
        .find(|page| page.id == key)
}

/// The page a sub-page was opened from, for Back.
pub fn parent(id: &str) -> Option<&'static Page> {
    SUB_PAGES
        .iter()
        .find(|(_, page)| page.id == id)
        .and_then(|(parent, _)| page(parent))
}

const fn tuner(key: &'static str, title: &'static str, on: bool, path: &'static str) -> Item {
    item(key, title, Kind::Toggle(on)).denial(path)
}

/// Pages not listed on their own, each opened by the row in its parent
/// whose key is its id: (the parent's id, the page).
static SUB_PAGES: &[(&str, Page)] = &[
    (
        "language",
        Page {
            id: "language.languages",
            title: "Languages",
            icon: Icon::Language,
            summary: "Keyboard languages",
            content: Content::KeyboardLanguages,
        },
    ),
    (
        "statusbar",
        Page {
            id: "statusbar.tuner",
            title: "Status bar tuner",
            icon: Icon::Settings,
            summary: "Choose which system icons can be shown",
            // SystemUI's status_bar_prefs.xml, in its order; the hidden ones
            // are in icon_blacklist, rotate and headset hidden until set.
            content: Content::Settings(&[lead(&[
                tuner(
                    "statusbar.tuner.rotate",
                    "Auto-rotate screen",
                    false,
                    "statusBar.iconRotate",
                ),
                tuner(
                    "statusbar.tuner.headset",
                    "Headset",
                    false,
                    "statusBar.iconHeadset",
                ),
                tuner(
                    "statusbar.tuner.firewall",
                    "Firewall",
                    true,
                    "statusBar.iconFirewall",
                ),
                tuner(
                    "statusbar.tuner.work",
                    "Work profile",
                    true,
                    "statusBar.iconManagedProfile",
                ),
                tuner("statusbar.tuner.cast", "Cast", true, "statusBar.iconCast"),
                tuner(
                    "statusbar.tuner.hotspot",
                    "Hotspot",
                    true,
                    "statusBar.iconHotspot",
                ),
                tuner(
                    "statusbar.tuner.bluetooth",
                    "Bluetooth",
                    true,
                    "statusBar.iconBluetooth",
                ),
                tuner("statusbar.tuner.nfc", "NFC", true, "statusBar.iconNfc"),
                tuner(
                    "statusbar.tuner.zen",
                    "Do Not Disturb",
                    true,
                    "statusBar.iconZen",
                ),
                tuner("statusbar.tuner.mute", "Mute", true, "statusBar.iconMute"),
                tuner(
                    "statusbar.tuner.vibrate",
                    "Vibrate",
                    true,
                    "statusBar.iconVolume",
                ),
                tuner("statusbar.tuner.wifi", "Wi-Fi", true, "statusBar.iconWifi"),
                tuner(
                    "statusbar.tuner.ethernet",
                    "Ethernet",
                    true,
                    "statusBar.iconEthernet",
                ),
                tuner(
                    "statusbar.tuner.mobile",
                    "Mobile data",
                    true,
                    "statusBar.iconMobile",
                ),
                tuner(
                    "statusbar.tuner.datasaver",
                    "Data saver",
                    true,
                    "statusBar.iconDataSaver",
                ),
                tuner(
                    "statusbar.tuner.callstrength",
                    "Call strength",
                    true,
                    "statusBar.iconCallStrength",
                ),
                tuner(
                    "statusbar.tuner.airplane",
                    "Airplane mode",
                    true,
                    "statusBar.iconAirplane",
                ),
                tuner(
                    "statusbar.tuner.roaming",
                    "Roaming indicator",
                    true,
                    "statusBar.iconRoaming",
                ),
                tuner(
                    "statusbar.tuner.hdcalling",
                    "HD calling (VoLTE/VoNR)",
                    false,
                    "statusBar.iconHdCalling",
                ),
                tuner(
                    "statusbar.tuner.vowifi",
                    "Wi-Fi calling (VoWiFi)",
                    false,
                    "statusBar.iconVowifi",
                ),
                tuner("statusbar.tuner.vpn", "VPN", true, "statusBar.iconVpn"),
                tuner(
                    "statusbar.tuner.battery",
                    "Battery",
                    true,
                    "statusBar.iconBattery",
                ),
                tuner(
                    "statusbar.tuner.alarm",
                    "Alarm",
                    true,
                    "statusBar.iconAlarmClock",
                ),
                tuner(
                    "statusbar.tuner.clock",
                    "Clock",
                    true,
                    "statusBar.iconClock",
                ),
                tuner(
                    "statusbar.tuner.lowpriority",
                    "Show low-priority notification icons",
                    false,
                    "statusBar.iconLowPriority",
                ),
                tuner(
                    "statusbar.tuner.fourg",
                    "4G icon",
                    false,
                    "statusBar.iconFourG",
                ),
                tuner(
                    "statusbar.tuner.datadisabled",
                    "Data disabled icon",
                    true,
                    "statusBar.iconDataDisabled",
                ),
                tuner(
                    "statusbar.tuner.wifistandard",
                    "WiFi standard",
                    false,
                    "statusBar.iconWifiStandard",
                ),
                tuner(
                    "statusbar.tuner.camera",
                    "Mic and camera privacy indicator",
                    true,
                    "statusBar.iconCameraPrivacy",
                ),
                tuner(
                    "statusbar.tuner.location",
                    "Location privacy indicator",
                    true,
                    "statusBar.iconLocationPrivacy",
                ),
                tuner(
                    "statusbar.tuner.projection",
                    "Media projection privacy indicator",
                    true,
                    "statusBar.iconProjectionPrivacy",
                ),
            ])]),
        },
    ),
    (
        "statusbar",
        // EvolutionX's Dynamic Bar page (Evolver dynamic_bar.xml).
        Page {
            id: "statusbar.dynamicbar",
            title: "Dynamic Bar",
            icon: Icon::Settings,
            summary: "Show a dynamic chip in the status bar for live events",
            content: Content::Settings(&[
                lead(&[
                    item("dynamicbar.on", "Dynamic Bar", Kind::Toggle(false))
                        .detail("Smart status bar chip for active events like recording, media, timers, and more")
                        .denial("statusBar.dynamicBar"),
                    item("dynamicbar.keyguard", "Dynamic Bar on lock screen", Kind::Toggle(true))
                        .detail("Replace the keyguard indication with a Dynamic Bar chip on the lock screen")
                        .denial("statusBar.dynamicBarKeyguard")
                        .only("dynamicbar.on", &[1]),
                    item(
                        "dynamicbar.keyguardbattery",
                        "Battery info on lock screen",
                        Kind::Choice(&["Never show", "Only when charging", "Always show"], 1),
                    )
                    .from(Source::Numbers("statusBar.dynamicBarKeyguardBattery", &[0, 1, 2]))
                    .only("dynamicbar.keyguard", &[1]),
                ]),
                section(
                    "Events",
                    &[
                item("dynamicbar.event.audiorecording", "Audio recording", Kind::Toggle(true))
                    .detail("Voice recorder and audio capture")
                    .denial("statusBar.dynamicBarEventAudiorecording")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.media", "Media playback", Kind::Toggle(true))
                    .detail("Now playing music and audio controls")
                    .denial("statusBar.dynamicBarEventMedia")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.call", "Ongoing call", Kind::Toggle(true))
                    .detail("Incoming and active calls")
                    .denial("statusBar.dynamicBarEventCall")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.notification", "Notifications", Kind::Toggle(true))
                    .detail("Incoming notification alerts")
                    .denial("statusBar.dynamicBarEventNotification")
                    .only("dynamicbar.on", &[1]),
                item(
                    "dynamicbar.compact",
                    "Compact notifications",
                    Kind::Toggle(true),
                )
                .detail("Show notifications as a small chip first; tap to expand")
                .denial("statusBar.dynamicBarCompactNotifications")
                .only("dynamicbar.event.notification", &[1]),
                item("dynamicbar.event.timer", "Timer", Kind::Toggle(true))
                    .detail("Countdown timer from the Clock app")
                    .denial("statusBar.dynamicBarEventTimer")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.stopwatch", "Stopwatch", Kind::Toggle(true))
                    .detail("Running stopwatch from the Clock app")
                    .denial("statusBar.dynamicBarEventStopwatch")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.alarm", "Alarm", Kind::Toggle(true))
                    .detail("Ringing and upcoming alarms")
                    .denial("statusBar.dynamicBarEventAlarm")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.charging", "Charging started", Kind::Toggle(true))
                    .detail("Battery level when plugged in")
                    .denial("statusBar.dynamicBarEventCharging")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.bluetooth", "Bluetooth", Kind::Toggle(true))
                    .detail("Device connection status")
                    .denial("statusBar.dynamicBarEventBluetooth")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.hotspot", "Hotspot", Kind::Toggle(true))
                    .detail("Mobile hotspot active indicator")
                    .denial("statusBar.dynamicBarEventHotspot")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.ringer", "Ringer mode", Kind::Toggle(true))
                    .detail("Silent, vibrate, and ring mode changes")
                    .denial("statusBar.dynamicBarEventRinger")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.vpn", "VPN", Kind::Toggle(true))
                    .detail("Active VPN connection indicator")
                    .denial("statusBar.dynamicBarEventVpn")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.clipboard", "Clipboard", Kind::Toggle(true))
                    .detail("Copied text and image preview")
                    .denial("statusBar.dynamicBarEventClipboard")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.torch", "Flashlight", Kind::Toggle(true))
                    .detail("Flashlight toggle and brightness")
                    .denial("statusBar.dynamicBarEventTorch")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.promoted", "Ongoing activities", Kind::Toggle(true))
                    .detail("Navigation, deliveries, and other live activities")
                    .denial("statusBar.dynamicBarEventPromoted")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.sports", "Sports", Kind::Toggle(true))
                    .detail("Live scores and game updates")
                    .denial("statusBar.dynamicBarEventSports")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.appswitch", "Recent app switch", Kind::Toggle(true))
                    .detail("Show chip when switching between recent apps")
                    .denial("statusBar.dynamicBarEventAppswitch")
                    .only("dynamicbar.on", &[1]),
                item("dynamicbar.event.biometric", "Biometric unlock", Kind::Toggle(true))
                    .detail("Show chip on fingerprint or face unlock")
                    .denial("statusBar.dynamicBarEventBiometric")
                    .only("dynamicbar.on", &[1]),
                    ],
                ),
                section(
                    "About Dynamic Bar",
                    &[item("dynamicbar.about", "Dynamic Bar", Kind::Info(""))
                        .detail("Dynamic Bar transforms your status bar into an interactive hub. Chips appear and animate based on system events, giving you at-a-glance info without interrupting your workflow.\n\nEach event type has its own accent color and expanded card with quick actions.")],
                ),
            ]),
        },
    ),
    (
        "statusbar",
        // EvolutionX's network_traffic_settings.xml.
        Page {
            id: "statusbar.traffic",
            title: "Network traffic monitor",
            icon: Icon::Settings,
            summary: "Display and customize current network traffic levels",
            content: Content::Settings(&[lead(&[
                item(
                    "statusbar.traffic.on",
                    "Network traffic monitor",
                    Kind::Toggle(false),
                )
                .detail("Display and customize current network traffic levels")
                .denial("statusBar.networkTraffic"),
                item(
                    "statusbar.traffic.mode",
                    "Display mode",
                    Kind::Choice(&["Upload and download", "Upload only", "Download only"], 0),
                )
                .from(Source::Numbers("statusBar.networkTrafficMode", &[0, 1, 2]))
                .only("statusbar.traffic.on", &[1]),
                item(
                    "statusbar.traffic.autohide",
                    "Auto-hide",
                    Kind::Toggle(true),
                )
                .detail("Hide the traffic monitor when inactive")
                .denial("statusBar.networkTrafficAutoHide")
                .only("statusbar.traffic.on", &[1]),
                item(
                    "statusbar.traffic.threshold",
                    "Inactivity threshold",
                    Kind::Slider(0.0),
                )
                .from(Source::Range(
                    "statusBar.networkTrafficThreshold",
                    0.0,
                    10000.0,
                ))
                .only("statusbar.traffic.autohide", &[1]),
                item(
                    "statusbar.traffic.interval",
                    "Refresh interval",
                    Kind::Slider(1.0 / 9.0),
                )
                .detail("How often the speed measurement is updated")
                .from(Source::Range("statusBar.networkTrafficInterval", 1.0, 10.0))
                .only("statusbar.traffic.on", &[1]),
                item(
                    "statusbar.traffic.units",
                    "Measurement units",
                    Kind::Choice(&["Bits per second (b/s)", "Bytes per second (B/s)"], 1),
                )
                .from(Source::Numbers("statusBar.networkTrafficUnits", &[0, 1]))
                .only("statusbar.traffic.on", &[1]),
                item(
                    "statusbar.traffic.hidearrows",
                    "Hide arrows",
                    Kind::Toggle(false),
                )
                .detail("Hide the network traffic indicator arrows")
                .denial("statusBar.networkTrafficHideArrows")
                .only("statusbar.traffic.on", &[1]),
            ])]),
        },
    ),
    (
        "statusbar",
        // EvolutionX's cutout_progress_settings.xml.
        Page {
            id: "statusbar.cutout",
            title: "Cutout progress ring",
            icon: Icon::Settings,
            summary: "Show a progress ring around the camera cutout",
            content: Content::Settings(&[
                lead(&[
                    item(
                        "statusbar.cutout.on",
                        "Cutout progress ring",
                        Kind::Toggle(false),
                    )
                    .detail("Show a progress ring around the camera cutout")
                    .denial("statusBar.cutoutProgress"),
                    item(
                        "statusbar.cutout.colormode",
                        "Ring color mode",
                        Kind::Choice(&["Accent", "Rainbow", "Custom"], 0),
                    )
                    .from(Source::Numbers("statusBar.cutoutRingColorMode", &[0, 1, 2]))
                    .only("statusbar.cutout.on", &[1]),
                    item(
                        "statusbar.cutout.color",
                        "Ring color",
                        Kind::Color(0xff2196f3),
                    )
                    .from(Source::Color("statusBar.cutoutRingColor"))
                    .only("statusbar.cutout.colormode", &[2]),
                    item(
                        "statusbar.cutout.opacity",
                        "Ring opacity",
                        Kind::Slider(0.9),
                    )
                    .from(Source::Range("statusBar.cutoutOpacity", 0.0, 100.0))
                    .only("statusbar.cutout.on", &[1]),
                    item(
                        "statusbar.cutout.stroke",
                        "Stroke width",
                        Kind::Slider(0.2),
                    )
                    .from(Source::Range("statusBar.cutoutStrokeWidth", 5.0, 80.0))
                    .only("statusbar.cutout.on", &[1]),
                ]),
                section(
                    "Sources",
                    &[
                        item(
                            "statusbar.cutout.charging",
                            "Charging ring",
                            Kind::Toggle(true),
                        )
                        .detail("Show battery level as a ring while charging")
                        .denial("statusBar.cutoutChargingRing")
                        .only("statusbar.cutout.on", &[1]),
                        item(
                            "statusbar.cutout.battery",
                            "Battery indicator ring",
                            Kind::Toggle(false),
                        )
                        .detail("Always show battery level as a ring")
                        .denial("statusBar.cutoutBatteryRing")
                        .only("statusbar.cutout.on", &[1]),
                        item(
                            "statusbar.cutout.music",
                            "Music ring",
                            Kind::Toggle(false),
                        )
                        .detail("Track media playback progress around the cutout")
                        .denial("statusBar.cutoutMusicRing")
                        .only("statusbar.cutout.on", &[1]),
                    ],
                ),
                section(
                    "Appearance",
                    &[
                        item(
                            "statusbar.cutout.clockwise",
                            "Clockwise direction",
                            Kind::Toggle(true),
                        )
                        .detail("Fill the ring clockwise; disable for counter-clockwise")
                        .denial("statusBar.cutoutClockwise")
                        .only("statusbar.cutout.on", &[1]),
                        item(
                            "statusbar.cutout.bgring",
                            "Show background ring",
                            Kind::Toggle(true),
                        )
                        .detail("Draw a faint full ring behind the progress arc")
                        .denial("statusBar.cutoutBgRing")
                        .only("statusbar.cutout.on", &[1]),
                        item(
                            "statusbar.cutout.glow",
                            "Glow effect",
                            Kind::Toggle(false),
                        )
                        .detail("Add a halo around the progress ring")
                        .denial("statusBar.cutoutGlow")
                        .only("statusbar.cutout.on", &[1]),
                        item(
                            "statusbar.cutout.percent",
                            "Show percentage",
                            Kind::Toggle(false),
                        )
                        .detail("Display progress percentage inside the ring")
                        .denial("statusBar.cutoutShowPercent")
                        .only("statusbar.cutout.on", &[1]),
                    ],
                ),
                section(
                    "Ring geometry",
                    &[
                        item(
                            "statusbar.cutout.scalex",
                            "Horizontal scale",
                            Kind::Slider(0.2),
                        )
                        .from(Source::Range("statusBar.cutoutScaleX", 500.0, 3000.0))
                        .only("statusbar.cutout.on", &[1]),
                        item(
                            "statusbar.cutout.scaley",
                            "Vertical scale",
                            Kind::Slider(0.2),
                        )
                        .from(Source::Range("statusBar.cutoutScaleY", 500.0, 3000.0))
                        .only("statusbar.cutout.on", &[1]),
                        item(
                            "statusbar.cutout.offsetx",
                            "Horizontal offset",
                            Kind::Slider(0.5),
                        )
                        .from(Source::Range("statusBar.cutoutOffsetX", -200.0, 200.0))
                        .only("statusbar.cutout.on", &[1]),
                        item(
                            "statusbar.cutout.offsety",
                            "Vertical offset",
                            Kind::Slider(0.5),
                        )
                        .from(Source::Range("statusBar.cutoutOffsetY", -200.0, 200.0))
                        .only("statusbar.cutout.on", &[1]),
                    ],
                ),
            ]),
        },
    ),
    (
        "statusbar",
        // EvolutionX's battery_bar.xml.
        Page {
            id: "statusbar.batterybar",
            title: "Battery bar",
            icon: Icon::Settings,
            summary: "Display and customize a battery bar above the status bar",
            content: Content::Settings(&[lead(&[
                item(
                    "statusbar.batterybar.on",
                    "Battery bar",
                    Kind::Toggle(false),
                )
                .detail("Display and customize a battery bar above the status bar")
                .denial("statusBar.batteryBar"),
                item(
                    "statusbar.batterybar.thickness",
                    "Thickness",
                    Kind::Slider(1.0 / 3.0),
                )
                .from(Source::Range("statusBar.batteryBarThickness", 1.0, 4.0))
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.style",
                    "Alignment",
                    Kind::Choice(&["Regular", "Center mirrored", "Reversed"], 0),
                )
                .from(Source::Numbers("statusBar.batteryBarStyle", &[0, 1, 2]))
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.blend",
                    "Blend colors",
                    Kind::Toggle(true),
                )
                .detail("Blend colors based on battery percentage")
                .denial("statusBar.batteryBarBlend")
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.reverse",
                    "Reverse color direction",
                    Kind::Toggle(false),
                )
                .detail("Full \u{2192} empty: red \u{2190} green \u{2190} blue \u{2190} red")
                .denial("statusBar.batteryBarBlendReverse")
                .only("statusbar.batterybar.blend", &[1]),
                item(
                    "statusbar.batterybar.color",
                    "Bar color",
                    Kind::Color(0xff76c124),
                )
                .from(Source::Color("statusBar.batteryBarColor"))
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.lowcolor",
                    "Low battery color",
                    Kind::Color(0xfff90028),
                )
                .from(Source::Color("statusBar.batteryBarLowColor"))
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.animate",
                    "Charging animation",
                    Kind::Toggle(true),
                )
                .denial("statusBar.batteryBarAnimate")
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.animatecolor",
                    "Charging animation color",
                    Kind::Color(0xffff2200),
                )
                .from(Source::Color("statusBar.batteryBarAnimateColor"))
                .only("statusbar.batterybar.animate", &[1]),
                item(
                    "statusbar.batterybar.usecharging",
                    "Custom charging color",
                    Kind::Toggle(true),
                )
                .denial("statusBar.batteryBarUseChargingColor")
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.chargingcolor",
                    "Charging color",
                    Kind::Color(0xffffc90f),
                )
                .from(Source::Color("statusBar.batteryBarChargingColor"))
                .only("statusbar.batterybar.usecharging", &[1]),
                item(
                    "statusbar.batterybar.gradient",
                    "Use gradient color",
                    Kind::Toggle(false),
                )
                .detail("Use a gradient scaled to battery level")
                .denial("statusBar.batteryBarGradient")
                .only("statusbar.batterybar.on", &[1]),
                item(
                    "statusbar.batterybar.gradientlow",
                    "Low level color",
                    Kind::Color(0xffff4400),
                )
                .from(Source::Color("statusBar.batteryBarGradientLow"))
                .only("statusbar.batterybar.gradient", &[1]),
                item(
                    "statusbar.batterybar.gradienthigh",
                    "High level color",
                    Kind::Color(0xff99cc00),
                )
                .from(Source::Color("statusBar.batteryBarGradientHigh"))
                .only("statusbar.batterybar.gradient", &[1]),
            ])]),
        },
    ),
    (
        "quicksettings",
        Page {
            id: "quicksettings.header",
            title: "Header image",
            icon: Icon::Settings,
            summary: "Select a background image for quick settings",
            content: Content::Settings(&[lead(&[
                item("quicksettings.header.on", "Header image", Kind::Toggle(false))
                    .detail("Select a background image for quick settings")
                    .denial("quickSettings.headerImage"),
                item("quicksettings.header.image", "Select image", Kind::Opens)
                    .detail("Select a custom image from your files")
                    .only("quicksettings.header.on", &[1]),
                item(
                    "quicksettings.header.height",
                    "Header image height",
                    Kind::Slider(0.42),
                )
                .detail("Adjust the header image size")
                .from(Source::Range("quickSettings.headerImageHeight", 100.0, 200.0))
                .only("quicksettings.header.on", &[1]),
                item(
                    "quicksettings.header.shadow",
                    "Header image shadow",
                    Kind::Slider(0.0),
                )
                .detail("Improve visibility on bright images")
                .from(Source::Range("quickSettings.headerImageShadow", 0.0, 200.0))
                .only("quicksettings.header.on", &[1]),
            ])]),
        },
    ),
    (
        "quicksettings",
        Page {
            id: "quicksettings.columns",
            title: "Columns & rows",
            icon: Icon::Gridlines,
            summary: "Customize QS columns and rows",
            content: Content::Settings(&[lead(&[
                item(
                    "quicksettings.columns.portrait",
                    "Columns (portrait)",
                    Kind::Slider(0.5),
                )
                .from(Source::Range("quickSettings.columnsPortrait", 2.0, 6.0)),
                item(
                    "quicksettings.columns.landscape",
                    "Columns (landscape)",
                    Kind::Slider(0.5),
                )
                .from(Source::Range("quickSettings.columnsLandscape", 2.0, 6.0)),
                item(
                    "quicksettings.rows.portrait",
                    "Rows (portrait)",
                    Kind::Slider(0.67),
                )
                .from(Source::Range("quickSettings.rowsPortrait", 2.0, 5.0)),
                item(
                    "quicksettings.rows.landscape",
                    "Rows (landscape)",
                    Kind::Slider(0.5),
                )
                .from(Source::Range("quickSettings.rowsLandscape", 1.0, 3.0)),
                item(
                    "quicksettings.qqsrows.portrait",
                    "Quick QS rows (portrait)",
                    Kind::Slider(0.5),
                )
                .from(Source::Range("quickSettings.quickRowsPortrait", 1.0, 3.0)),
            ])]),
        },
    ),
    (
        "lockscreen",
        Page {
            id: "lockscreen.nowplaying",
            title: "Now Playing",
            icon: Icon::Speaker,
            summary: "Currently playing music on the lock screen",
            content: Content::Settings(&[lead(&[
                item("lockscreen.nowplaying.on", "Now Playing", Kind::Toggle(true))
                    .detail("Show currently playing music info on the lock screen and AOD")
                    .denial("lockScreen.nowPlaying"),
                item("lockscreen.nowplaying.aod", "Show on AOD", Kind::Toggle(true))
                    .detail("Show currently playing track on always-on display")
                    .denial("lockScreen.nowPlayingAod")
                    .only("lockscreen.nowplaying.on", &[1]),
            ])]),
        },
    ),
    (
        "lockscreen",
        Page {
            id: "lockscreen.mediaart",
            title: "Media cover art",
            icon: Icon::Photos,
            summary: "Album artwork on the lock screen",
            content: Content::Settings(&[lead(&[
                item("lockscreen.mediaart.on", "Media cover art", Kind::Toggle(true))
                    .detail("Display media cover art when available")
                    .denial("lockScreen.mediaArt"),
                item("lockscreen.mediaart.aod", "Show on AOD", Kind::Toggle(false))
                    .detail("Display media artwork on always-on display")
                    .denial("lockScreen.mediaArtAod")
                    .only("lockscreen.mediaart.on", &[1]),
                item("lockscreen.mediaart.aoddim", "AOD brightness", Kind::Slider(0.35))
                    .from(Source::Range("lockScreen.mediaArtAodDim", 0.0, 100.0))
                    .only("lockscreen.mediaart.aod", &[1]),
                item(
                    "lockscreen.mediaart.filter",
                    "Cover art filter",
                    Kind::Choice(&["None", "Blur", "Grayscale", "Grayscale + blur", "Tint"], 1),
                )
                .from(Source::Numbers("lockScreen.mediaArtFilter", &[0, 1, 2, 3, 4]))
                .only("lockscreen.mediaart.on", &[1]),
                item("lockscreen.mediaart.fade", "Cover art fade level", Kind::Slider(0.4))
                    .detail("Set the fade level for media cover art")
                    .from(Source::Range("lockScreen.mediaArtFade", 0.0, 100.0))
                    .only("lockscreen.mediaart.on", &[1]),
                item("lockscreen.mediaart.blur", "Cover art blur level", Kind::Slider(0.45))
                    .detail("Blur intensity when blur filter is applied")
                    .from(Source::Range("lockScreen.mediaArtBlur", 0.0, 200.0))
                    .only("lockscreen.mediaart.on", &[1]),
            ])]),
        },
    ),
    (
        "evolver.lockscreen",
        Page {
            id: "lockscreen.charginganimation",
            title: "Charging animation",
            icon: Icon::Battery,
            summary: "Visual charging effects on lock screen and AOD",
            content: Content::Settings(&[
                lead(&[
                    item("lockscreen.charging.on", "Charging animation", Kind::Toggle(true))
                        .detail("Show visual effects when charging on the lock screen or AOD")
                        .denial("lockScreen.chargingAnimation"),
                    item(
                        "lockscreen.charging.style",
                        "Effect type",
                        Kind::Choice(
                            &[
                                "Bubble Stream",
                                "Neon glow spray",
                                "Beam effects",
                                "Plasma effect",
                                "Quantum Sparks",
                                "Nebula Diffusion",
                                "Digital Matrix",
                                "Geoflow",
                            ],
                            3,
                        ),
                    )
                    .from(Source::Numbers(
                        "lockScreen.chargingAnimationStyle",
                        &[0, 1, 2, 3, 4, 5, 6, 7],
                    ))
                    .only("lockscreen.charging.on", &[1]),
                    item("lockscreen.charging.ripple", "Ripple opacity", Kind::Slider(0.60))
                        .detail("Adjust ripple wave visibility")
                        .from(Source::Range("lockScreen.chargingRippleOpacity", 0.0, 100.0))
                        .only("lockscreen.charging.on", &[1]),
                    item("lockscreen.charging.glow", "Glow intensity", Kind::Slider(0.80))
                        .detail("Adjust glow and particle brightness")
                        .from(Source::Range("lockScreen.chargingGlowIntensity", 0.0, 100.0))
                        .only("lockscreen.charging.on", &[1]),
                    item("lockscreen.charging.waves", "Number of waves", Kind::Slider(0.40))
                        .detail("Set how many waves appear")
                        .from(Source::Range("lockScreen.chargingArcCount", 1.0, 6.0))
                        .only("lockscreen.charging.on", &[1]),
                ]),
                section(
                    "Appearance",
                    &[item(
                        "lockscreen.charging.color",
                        "Color mode",
                        Kind::Choice(&["Default green", "Accent color", "Rainbow"], 0),
                    )
                    .from(Source::Numbers("lockScreen.chargingColorMode", &[0, 1, 2]))
                    .only("lockscreen.charging.on", &[1])],
                ),
                section(
                    "Display options",
                    &[
                        item(
                            "lockscreen.charging.lockscreen",
                            "Show on lock screen",
                            Kind::Toggle(true),
                        )
                        .detail("Show animation when the lock screen is visible")
                        .denial("lockScreen.chargingShowOnLockscreen")
                        .only("lockscreen.charging.on", &[1]),
                        item(
                            "lockscreen.charging.aod",
                            "Show on always-on display",
                            Kind::Toggle(true),
                        )
                        .detail("Show animation in ambient display mode")
                        .denial("lockScreen.chargingShowOnAod")
                        .only("lockscreen.charging.on", &[1]),
                    ],
                ),
            ]),
        },
    ),
    (
        "evolver.lockscreen",
        Page {
            id: "lockscreen.edgelight",
            title: "Edge light",
            icon: Icon::Bell,
            summary: "Light up screen edges on notification pulse",
            content: Content::Settings(&[lead(&[
                item("lockscreen.edgelight.on", "Edge light", Kind::Toggle(false))
                    .detail("Light up the edges of the screen on notification pulse")
                    .denial("lockScreen.edgeLight"),
                item("lockscreen.edgelight.pulses", "Pulse count", Kind::Slider(0.50))
                    .detail("Number of pulses for edge light")
                    .from(Source::Range("lockScreen.edgeLightPulseCount", 1.0, 5.0))
                    .only("lockscreen.edgelight.on", &[1]),
                item("lockscreen.edgelight.stroke", "Stroke width", Kind::Slider(0.20))
                    .detail("Set thickness of edge light bars")
                    .from(Source::Range("lockScreen.edgeLightStrokeWidth", 2.0, 32.0))
                    .only("lockscreen.edgelight.on", &[1]),
                item("lockscreen.edgelight.spread", "Glow spread", Kind::Slider(0.0))
                    .detail("How far inward the glow extends from the edge")
                    .from(Source::Range("lockScreen.edgeLightSpread", 0.0, 60.0))
                    .only("lockscreen.edgelight.on", &[1]),
                item("lockscreen.edgelight.intensity", "Glow intensity", Kind::Slider(0.0))
                    .detail("Peak brightness of the glow effect")
                    .from(Source::Range("lockScreen.edgeLightIntensity", 0.0, 100.0))
                    .only("lockscreen.edgelight.on", &[1]),
                item(
                    "lockscreen.edgelight.color",
                    "Color mode",
                    Kind::Choice(
                        &["Accent color", "Notification color", "Wallpaper color", "Rainbow", "Custom color"],
                        0,
                    ),
                )
                .from(Source::Words(
                    "lockScreen.edgeLightColorMode",
                    &["accent", "notification", "wallpaper", "rainbow", "custom"],
                ))
                .only("lockscreen.edgelight.on", &[1]),
                item(
                    "lockscreen.edgelight.style",
                    "Render style",
                    Kind::Choice(&["Default (left/right)", "Frame (all sides)"], 0),
                )
                .from(Source::Words("lockScreen.edgeLightStyle", &["default", "rounded"]))
                .only("lockscreen.edgelight.on", &[1]),
                item(
                    "lockscreen.edgelight.effect",
                    "Animation effect",
                    Kind::Choice(
                        &["Standard", "Breathing", "Wave", "Sparkle", "Chase", "Comet"],
                        0,
                    ),
                )
                .from(Source::Words(
                    "lockScreen.edgeLightAnimation",
                    &["none", "breathing", "wave", "sparkle", "chase", "comet"],
                ))
                .only("lockscreen.edgelight.on", &[1]),
            ])]),
        },
    ),
];

/// EvolutionX's whole-number seek bars (SystemSettingSeekBarPreference):
/// for a slider kept as a whole number, its range, step and the unit it
/// is shown in. The status bar paddings run -30 to 30 dp in ones.
pub fn whole_steps(key: &str) -> Option<(f32, f32, f32, &'static str)> {
    let Source::Range(_, low, high) = find(key)?.source else {
        return None;
    };
    match key {
        _ if key.starts_with("statusbar.pad") => Some((low, high, 1.0, "dp")),
        "statusbar.traffic.threshold" => Some((low, high, 10.0, "KB/s")),
        "statusbar.traffic.interval" => Some((low, high, 1.0, "seconds")),
        "statusbar.batterybar.thickness" => Some((low, high, 1.0, "dp")),
        "statusbar.clockchip.angle" => Some((low, high, 1.0, "\u{b0}")),
        "quicksettings.header.height" => Some((low, high, 1.0, "dp")),
        "quicksettings.header.shadow" => Some((low, high, 1.0, "")),
        "lockscreen.mediaart.aoddim"
        | "lockscreen.mediaart.fade"
        | "lockscreen.charging.ripple"
        | "lockscreen.charging.glow"
        | "lockscreen.edgelight.intensity" => Some((low, high, 1.0, "%")),
        "lockscreen.mediaart.blur"
        | "lockscreen.charging.waves"
        | "lockscreen.edgelight.pulses" => Some((low, high, 1.0, "")),
        "lockscreen.edgelight.stroke" => Some((low, high, 2.0, "dp")),
        "lockscreen.edgelight.spread" => Some((low, high, 1.0, "dp")),
        "quicksettings.columns.portrait"
        | "quicksettings.columns.landscape"
        | "quicksettings.rows.portrait"
        | "quicksettings.rows.landscape"
        | "quicksettings.qqsrows.portrait" => Some((low, high, 1.0, "")),
        _ => None,
    }
}

/// EvolutionX's status bar logos (statusbar_logo_labels): LogoImage's
/// styles 0 to 33 ([crate::logos::LOGOS]), then the user's own picture.
pub const LOGO_STYLES: &[&str] = &[
    "Evolution X",
    "Android",
    "Adidas",
    "Alien",
    "Apple",
    "Avengers",
    "Batman",
    "Batman: The Dark Knight",
    "Beats",
    "Biohazard",
    "BlackBerry",
    "Cannabis",
    "Emoticon: Cool",
    "Emoticon: Devil",
    "Fire",
    "Heart",
    "Nike",
    "Pac-Man",
    "Puma",
    "ROG",
    "Spider-Man",
    "Superman",
    "Windows",
    "Xbox",
    "Ghost",
    "Ninja",
    "Robot",
    "Iron Man",
    "Captain America",
    "Flash",
    "Tux",
    "Ubuntu",
    "Linux Mint",
    "Amogus",
    "Custom image",
];

/// EvolutionX's clock background chips (statusbar_clock_chip_labels): none,
/// SystemUI's sb_date_bg1-12, and the custom gradient.
pub const CLOCK_CHIPS: &[&str] = &[
    "Disabled",
    "Solid accent",
    "Outline",
    "Solid accent gradient",
    "Solid gradient (side)",
    "Solid accent gradient (sharp)",
    "Gradient void",
    "Neumorph gradient",
    "Sharp gradient stroke",
    "Accent transparent",
    "Gradient light",
    "Sharp gradient corner",
    "Gradient void light",
    "Custom gradient",
];

/// The setting with key `key`.
pub fn find(key: &str) -> Option<&'static Item> {
    items()
        .map(|(_, _, item)| item)
        .find(|item| item.key == key)
}

/// Every setting on a listed page or a sub-page, with its page and section.
pub fn items() -> impl Iterator<Item = (&'static Page, &'static Section, &'static Item)> {
    every_page().flat_map(|page| {
        let sections = match page.content {
            Content::Settings(sections)
            | Content::Privacy(sections)
            | Content::Apps(sections)
            | Content::Android(sections)
            | Content::Monitor(sections) => sections,
            Content::Wifi
            | Content::Mobile
            | Content::Bluetooth
            | Content::Hotspot
            | Content::Vpn
            | Content::Battery
            | Content::Display
            | Content::Lights
            | Content::Slider
            | Content::KeyboardLanguages
            | Content::Gaming
            | Content::About
            | Content::Storage
            | Content::Hidden(_)
            | Content::Unavailable => &[],
        };
        sections
            .iter()
            .filter(|section| section.pending.is_none())
            .flat_map(move |section| section.items.iter().map(move |item| (page, section, item)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_start_with_their_page() {
        set_monitor(true);
        let mut keys = std::collections::HashSet::new();
        for (page, _, item) in items() {
            assert!(keys.insert(item.key), "{} twice", item.key);
            let rest = item.key.strip_prefix(page.id);
            assert!(
                rest.is_some_and(|rest| rest.starts_with('.')),
                "{}",
                item.key
            );
        }
    }

    #[test]
    fn defaults_are_options() {
        set_monitor(true);
        for (_, _, item) in items() {
            match item.kind {
                Kind::Segmented(options, start) | Kind::Choice(options, start) => {
                    assert!(start < options.len(), "{}", item.key)
                }
                Kind::Slider(start) => assert!((0.0..=1.0).contains(&start), "{}", item.key),
                _ => {}
            }
            if let (
                Source::Words(_, words),
                Kind::Segmented(options, _) | Kind::Choice(options, _),
            ) = (item.source, &item.kind)
            {
                assert_eq!(words.len(), options.len(), "{}", item.key);
            }
            if let (
                Source::Numbers(_, numbers),
                Kind::Segmented(options, _) | Kind::Choice(options, _),
            ) = (item.source, &item.kind)
            {
                assert_eq!(numbers.len(), options.len(), "{}", item.key);
            }
        }
    }

    #[test]
    fn own_choices_match_their_tables() {
        let options = |key: &str| match items().find(|(_, _, item)| item.key == key) {
            Some((
                _,
                _,
                Item {
                    kind: Kind::Choice(options, _),
                    ..
                },
            )) => options.to_vec(),
            _ => panic!("{key}"),
        };
        let delays: Vec<&str> = LOCK_DELAYS.iter().map(|(name, _)| *name).collect();
        assert_eq!(options("security.after")[..delays.len()], delays[..]);
        assert_eq!(options("security.after")[delays.len()..], ["Never"]);
    }
}
