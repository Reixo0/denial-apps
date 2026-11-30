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
    /// The battery, through UPower.
    Battery,
    /// The display, through deniald.
    Display,
    /// The RGB lights, through their LEDs. Listed only on a phone with them.
    Lights,
    /// What the game mode slider does, for nx809j-slider. Listed only with
    /// it.
    Slider,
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
const DATE_FORMATS: &[&str] = &[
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
                content: Content::Unavailable,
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
                        item(
                            "style.accent",
                            "Accent colour",
                            Kind::Choice(
                                &[
                                    "From home wallpaper",
                                    "From lock wallpaper",
                                    "Lavender",
                                    "Blue",
                                    "Teal",
                                    "Green",
                                    "Amber",
                                    "Rose",
                                ],
                                0,
                            ),
                        )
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
        pages: &[Page {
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
                        item("statusbar.btbattery", "Bluetooth battery status", Kind::Toggle(true))
                            .detail("Display battery status for the connected Bluetooth device, if available")
                            .denial("statusBar.bluetoothBattery"),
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
                    .from(Source::Numbers("statusBar.carrierLabel", &[0, 1, 2, 3]))],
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
                            item(
                                "language.layout",
                                "Layout",
                                Kind::Segmented(&["English", "Español"], 0),
                            )
                            .from(Source::Words("osk.layout", &["en", "es"])),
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
static SUB_PAGES: &[(&str, Page)] = &[(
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
)];

/// EvolutionX's status bar padding: whole dp from -30 to 30, shown in dp
/// (its SystemSettingSeekBarPreference, interval 1).
pub fn whole_dp(key: &str) -> Option<(f32, f32)> {
    match find(key)?.source {
        Source::Range(_, low, high) if key.starts_with("statusbar.pad") => Some((low, high)),
        _ => None,
    }
}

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
            | Content::Battery
            | Content::Display
            | Content::Lights
            | Content::Slider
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
            assert!(rest.is_some_and(|rest| rest.starts_with('.')), "{}", item.key);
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
        let accents: Vec<&str> = ACCENTS.iter().map(|(name, _)| *name).collect();
        assert_eq!(options("style.accent")[2..], accents[..]);
        let delays: Vec<&str> = LOCK_DELAYS.iter().map(|(name, _)| *name).collect();
        assert_eq!(options("security.after")[..delays.len()], delays[..]);
        assert_eq!(options("security.after")[delays.len()..], ["Never"]);
    }
}
