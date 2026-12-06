//! The Game Mode page, Virtual DualSense sub-screen, and per-controller Button
//! Remapper sub-screen.
//!
//! Kept in `~/.config/denial/gaming.json` so both the controller emulator daemon
//! and the future Gaming Menu overlay read the same settings.

use std::collections::BTreeSet;
use std::ffi::CString;
use std::fs;
use std::io;
use std::os::fd::RawFd;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use denial_look::{Tween, decelerate, motion};
use denial_look_gpui::{Icon, dp, icon, island, say, solid};
use gpui::{Context, Div, SharedString, Transformation, div, prelude::*, px, radians};
use serde_json::{Value, json};

use super::page::FAINT;
use super::parts::ROW_PAD;
use super::{Layer, Screen, Settings};

const TRIGGER_ROLES: &[&str] = &["Separate", "DualSense", "Touch map"];
const TRIGGER_ROLE_WORDS: [&str; 3] = ["separate", "dualsense", "touch"];
const TRIGGER_ROLE_DESCS: [&str; 3] = [
    "Built-in triggers act as their own gamepad (L1/R1)",
    "Built-in triggers feed into the Virtual DualSense",
    "Built-in triggers tap chosen screen spots (per game)",
];

const FAN_MODES: &[&str] = &["Auto", "Off", "Low", "High", "Max"];
const FAN_MODE_WORDS: [&str; 5] = ["auto", "off", "low", "high", "max"];

const PUMP_MODES: &[&str] = &["Auto", "Off", "On"];
const PUMP_MODE_WORDS: [&str; 3] = ["auto", "off", "on"];

const BUTTON_STYLES: &[&str] = &["PlayStation", "Xbox", "Nintendo"];
const BUTTON_STYLE_WORDS: [&str; 3] = ["playstation", "xbox", "nintendo"];

const REMAP_ACTIONS_1: &[&str] = &["Home", "Share", "Options", "Touchpad"];
const REMAP_ACTIONS_2: &[&str] = &["L3", "R3", "L1", "R1"];
const REMAP_ACTIONS_3: &[&str] = &["Steam QAM", "Game Mode"];
const REMAP_ACTION_WORDS: [&str; 10] = [
    "home",
    "share",
    "options",
    "touchpad",
    "l3",
    "r3",
    "l1",
    "r1",
    "steam_qam",
    "game_menu",
];
const REMAP_ACTION_LABELS: [&str; 10] = [
    "Home",
    "Share",
    "Options",
    "Touchpad",
    "L3",
    "R3",
    "L1",
    "R1",
    "Steam QAM (Home+A)",
    "Game Mode (Home+B)",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ButtonStyle {
    PlayStation = 0,
    Xbox = 1,
    Nintendo = 2,
}

impl ButtonStyle {
    fn from_word(w: &str) -> Option<Self> {
        match w {
            "playstation" => Some(Self::PlayStation),
            "xbox" => Some(Self::Xbox),
            "nintendo" => Some(Self::Nintendo),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        BUTTON_STYLE_WORDS[self as usize]
    }

    fn detect(vid_pid: &str, name: &str) -> Self {
        let vid = vid_pid.split(':').next().unwrap_or("");
        let lower = name.to_lowercase();
        if vid == "057e" || lower.contains("nintendo") || lower.contains("switch") {
            Self::Nintendo
        } else if vid == "054c" || lower.contains("dualsense") || lower.contains("dualshock") {
            Self::PlayStation
        } else {
            Self::Xbox
        }
    }
}

/// One known or currently connected physical controller.
#[derive(Clone, Debug)]
pub(super) struct ControllerEntry {
    /// Stable identifier: `<vid>:<pid>:<hid_name>`.
    pub(super) id: String,
    /// Human-readable display name.
    pub(super) name: String,
    /// USB/BT vendor:product string (e.g. `054c:0ce6`).
    pub(super) vid_pid: String,
    /// Whether the emulator daemon should wrap this controller as a virtual DualSense.
    pub(super) emulate: bool,
    /// Whether this controller is currently connected.
    pub(super) connected: bool,
    /// Button naming style for this controller's remap profile.
    pub(super) style: ButtonStyle,
}

/// One user-recorded button or combo remap, scoped to a controller profile.
#[derive(Clone, Debug)]
pub(super) struct ButtonRemap {
    /// Controller id this remap belongs to (or `"*"` for global fallback).
    pub(super) controller_id: String,
    /// Linux evdev key codes (e.g. `[272]` for Touchpad/Capture, `[314, 315]` for Select + Start).
    pub(super) codes: Vec<u16>,
    /// Target DualSense action word (one of `REMAP_ACTION_WORDS`).
    pub(super) action: String,
}

pub(super) struct State {
    // Controller emulator
    pub(super) emulator_enabled: bool,
    pub(super) phone_gyro: bool,
    pub(super) rumble_haptics: bool,
    pub(super) trigger_role: usize,
    pub(super) controllers: Vec<ControllerEntry>,
    pub(super) remaps: Vec<ButtonRemap>,
    pub(super) remap_controller_idx: usize,
    pub(super) remap_picker_open: bool,
    pub(super) remap_picker_flip: Option<(bool, Tween)>,
    pub(super) selected_action: usize,
    pub(super) recording_cancel: Option<Arc<AtomicBool>>,
    pub(super) record_notice: Option<SharedString>,
    pub(super) toast: Option<(SharedString, u64)>,
    pub(super) toast_seq: u64,

    // Custom performance profile (toggled in the Gaming Menu overlay)
    pub(super) cpu0_freqs_khz: Vec<u64>,
    pub(super) cpu6_freqs_khz: Vec<u64>,
    pub(super) gpu_freqs_hz: Vec<u64>,
    pub(super) cpu0_max_idx: usize,
    pub(super) cpu6_max_idx: usize,
    pub(super) gpu_max_idx: usize,
    pub(super) fan_mode: usize,
    pub(super) pump_mode: usize,
}

fn file() -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/nonexistent"));
    config.join("denial").join("gaming.json")
}

/// Scans `/sys/class/hidraw/*` for currently connected physical controllers,
/// ignoring our own virtual UHID DualSense and non-controller HID devices.
fn detect_connected_controllers() -> Vec<ControllerEntry> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/hidraw") else {
        return found;
    };
    for entry in entries.flatten() {
        let uevent_path = entry.path().join("device/uevent");
        let Ok(text) = fs::read_to_string(&uevent_path) else {
            continue;
        };
        let mut hid_id = String::new();
        let mut hid_name = String::new();
        let mut hid_phys = String::new();
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("HID_ID=") {
                hid_id = v.trim().to_owned();
            } else if let Some(v) = line.strip_prefix("HID_NAME=") {
                hid_name = v.trim().to_owned();
            } else if let Some(v) = line.strip_prefix("HID_PHYS=") {
                hid_phys = v.trim().to_owned();
            }
        }
        if hid_name.is_empty() || hid_phys.starts_with("nx809j-vpad") {
            continue;
        }
        let parts: Vec<&str> = hid_id.split(':').collect();
        if parts.len() != 3 {
            continue;
        }
        let vid = parts[1].trim_start_matches('0');
        let pid = parts[2].trim_start_matches('0');
        let vid_pid = format!(
            "{:0>4}:{:0>4}",
            if vid.is_empty() { "0" } else { vid },
            if pid.is_empty() { "0" } else { pid }
        )
        .to_lowercase();

        let lower = hid_name.to_lowercase();
        let is_controller = lower.contains("gamesir")
            || lower.contains("dualsense")
            || lower.contains("dualshock")
            || lower.contains("wireless controller")
            || lower.contains("xbox")
            || lower.contains("gamepad")
            || lower.contains("controller")
            || lower.contains("pro controller")
            || lower.contains("8bitdo")
            || matches!(
                vid_pid.split(':').next().unwrap_or(""),
                "054c" | "045e" | "057e" | "3537" | "2dc8" | "28de"
            );
        if !is_controller {
            continue;
        }
        let id = format!("{vid_pid}:{hid_name}");
        if found.iter().any(|c: &ControllerEntry| c.id == id) {
            continue;
        }
        let display_name = hid_name
            .strip_prefix("Sony Interactive Entertainment ")
            .or_else(|| hid_name.strip_prefix("GAMESIR "))
            .unwrap_or(&hid_name)
            .to_owned();
        let default_emulate = lower.contains("gamesir");
        let style = ButtonStyle::detect(&vid_pid, &hid_name);
        found.push(ControllerEntry {
            id,
            name: display_name,
            vid_pid,
            emulate: default_emulate,
            connected: true,
            style,
        });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn read_freq_list(path: &Path) -> Vec<u64> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut freqs: Vec<u64> = text
        .split_whitespace()
        .filter_map(|w| w.parse::<u64>().ok())
        .collect();
    freqs.sort_unstable();
    freqs.dedup();
    freqs
}

fn find_gpu_freqs() -> Vec<u64> {
    let Ok(entries) = fs::read_dir("/sys/class/devfreq") else {
        return Vec::new();
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().contains("gpu") {
            let freqs = read_freq_list(&entry.path().join("available_frequencies"));
            if !freqs.is_empty() {
                return freqs;
            }
        }
    }
    Vec::new()
}

fn closest_index(freqs: &[u64], target: Option<u64>) -> usize {
    if freqs.is_empty() {
        return 0;
    }
    let Some(target) = target else {
        return freqs.len() - 1;
    };
    freqs
        .iter()
        .enumerate()
        .min_by_key(|(_, f)| f.abs_diff(target))
        .map_or(freqs.len() - 1, |(i, _)| i)
}

fn index_to_level(idx: usize, len: usize) -> f32 {
    if len <= 1 {
        1.0
    } else {
        idx as f32 / (len - 1) as f32
    }
}

fn level_to_index(level: f32, len: usize) -> usize {
    if len <= 1 {
        0
    } else {
        (level.clamp(0.0, 1.0) * (len - 1) as f32).round() as usize
    }
}

fn format_khz(khz: u64) -> String {
    if khz >= 1_000_000 {
        format!("{:.2} GHz", khz as f64 / 1_000_000.0)
    } else {
        format!("{} MHz", khz / 1_000)
    }
}

fn format_hz(hz: u64) -> String {
    format!("{} MHz", hz / 1_000_000)
}

fn action_label(word: &str) -> &'static str {
    REMAP_ACTION_WORDS
        .iter()
        .position(|w| *w == word)
        .map_or("Home", |i| REMAP_ACTION_LABELS[i])
}

fn evdev_code_name(code: u16, style: ButtonStyle) -> String {
    match (code, style) {
        // Face buttons
        (0x130, ButtonStyle::PlayStation) => "Cross".into(),
        (0x130, ButtonStyle::Xbox) => "A".into(),
        (0x130, ButtonStyle::Nintendo) => "B".into(),

        (0x131, ButtonStyle::PlayStation) => "Circle".into(),
        (0x131, ButtonStyle::Xbox) => "B".into(),
        (0x131, ButtonStyle::Nintendo) => "A".into(),

        (0x133, ButtonStyle::PlayStation) => "Triangle".into(),
        (0x133, ButtonStyle::Xbox) => "X".into(),
        (0x133, ButtonStyle::Nintendo) => "X".into(),

        (0x134, ButtonStyle::PlayStation) => "Square".into(),
        (0x134, ButtonStyle::Xbox) => "Y".into(),
        (0x134, ButtonStyle::Nintendo) => "Y".into(),

        // Shoulders & triggers
        (0x136, ButtonStyle::PlayStation) => "L1".into(),
        (0x136, ButtonStyle::Xbox) => "LB".into(),
        (0x136, ButtonStyle::Nintendo) => "L".into(),

        (0x137, ButtonStyle::PlayStation) => "R1".into(),
        (0x137, ButtonStyle::Xbox) => "RB".into(),
        (0x137, ButtonStyle::Nintendo) => "R".into(),

        (0x138, ButtonStyle::PlayStation) => "L2".into(),
        (0x138, ButtonStyle::Xbox) => "LT".into(),
        (0x138, ButtonStyle::Nintendo) => "ZL".into(),

        (0x139, ButtonStyle::PlayStation) => "R2".into(),
        (0x139, ButtonStyle::Xbox) => "RT".into(),
        (0x139, ButtonStyle::Nintendo) => "ZR".into(),

        // Center buttons
        (0x13a, ButtonStyle::PlayStation) => "Create".into(),
        (0x13a, ButtonStyle::Xbox) => "View".into(),
        (0x13a, ButtonStyle::Nintendo) => "Minus".into(),

        (0x13b, ButtonStyle::PlayStation) => "Options".into(),
        (0x13b, ButtonStyle::Xbox) => "Menu".into(),
        (0x13b, ButtonStyle::Nintendo) => "Plus".into(),

        (0x13c, ButtonStyle::PlayStation) => "PS".into(),
        (0x13c, ButtonStyle::Xbox) => "Guide".into(),
        (0x13c, ButtonStyle::Nintendo) => "Home".into(),

        // Sticks
        (0x13d, ButtonStyle::PlayStation) => "L3".into(),
        (0x13d, _) => "LS".into(),
        (0x13e, ButtonStyle::PlayStation) => "R3".into(),
        (0x13e, _) => "RS".into(),

        // Touchpad / Capture (BTN_LEFT = 0x110 on hid-playstation Touchpad device)
        (0x110 | 0x13f, ButtonStyle::PlayStation) => "Touchpad".into(),
        (0x110 | 0x13f, _) => "Capture".into(),

        // D-pad
        (0x220, _) => "D-pad Up".into(),
        (0x221, _) => "D-pad Down".into(),
        (0x222, _) => "D-pad Left".into(),
        (0x223, _) => "D-pad Right".into(),

        (other, _) => format!("Button 0x{other:x}"),
    }
}

fn format_combo_label(codes: &[u16], style: ButtonStyle) -> String {
    codes
        .iter()
        .map(|&c| evdev_code_name(c, style))
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Captures a single button or multi-button combo from any connected gamepad
/// or PlayStation Touchpad evdev node (read-only, non-grabbing) within 6 seconds.
fn capture_gamepad_combo(cancel: Arc<AtomicBool>) -> Option<Vec<u16>> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct InputEvent {
        tv_sec: i64,
        tv_usec: i64,
        type_: u16,
        code: u16,
        value: i32,
    }

    const EV_KEY: u16 = 0x01;
    const BTN_LEFT: u16 = 0x110;
    const EVIOCGBIT_EV_KEY_96: libc::c_ulong = 0x8060_4521;
    const EVIOCGNAME_128: libc::c_ulong = 0x8080_4506;

    fn bit_set(bits: &[u8], bit: usize) -> bool {
        let byte = bit / 8;
        byte < bits.len() && (bits[byte] & (1 << (bit % 8))) != 0
    }

    // (fd, is_controller_touchpad)
    let mut fds: Vec<(RawFd, bool)> = Vec::new();
    if let Ok(entries) = fs::read_dir("/dev/input") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !name.to_string_lossy().starts_with("event") {
                continue;
            }
            let Ok(cpath) = CString::new(entry.path().to_string_lossy().as_bytes()) else {
                continue;
            };
            let fd = unsafe {
                libc::open(
                    cpath.as_ptr(),
                    libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC,
                )
            };
            if fd < 0 {
                continue;
            }
            let mut dev_name = [0u8; 128];
            let nlen = unsafe { libc::ioctl(fd, EVIOCGNAME_128 as _, dev_name.as_mut_ptr()) };
            let name_lower = if nlen > 0 {
                String::from_utf8_lossy(&dev_name[..nlen as usize])
                    .trim_end_matches('\0')
                    .to_lowercase()
            } else {
                String::new()
            };
            if name_lower.contains("shoulder trigger") {
                unsafe { libc::close(fd) };
                continue;
            }
            // PlayStation / GameSir DualSense touchpad click (Capture on G8 White mode)
            let is_ctrl_touchpad = name_lower.ends_with("touchpad")
                && (name_lower.contains("gamesir")
                    || name_lower.contains("dualsense")
                    || name_lower.contains("dualshock")
                    || name_lower.contains("wireless controller")
                    || name_lower.contains("sony"));
            if is_ctrl_touchpad {
                fds.push((fd, true));
                continue;
            }
            let mut key_bits = [0u8; 96];
            let rc = unsafe { libc::ioctl(fd, EVIOCGBIT_EV_KEY_96 as _, key_bits.as_mut_ptr()) };
            if rc < 0 {
                unsafe { libc::close(fd) };
                continue;
            }
            let is_pad = (0x120..=0x13f).any(|b| bit_set(&key_bits, b));
            if !is_pad {
                unsafe { libc::close(fd) };
                continue;
            }
            fds.push((fd, false));
        }
    }

    if fds.is_empty() {
        return None;
    }

    let deadline = Instant::now() + Duration::from_secs(6);
    let mut held: BTreeSet<u16> = BTreeSet::new();
    let mut peak: BTreeSet<u16> = BTreeSet::new();
    let mut ev_buf = [InputEvent {
        tv_sec: 0,
        tv_usec: 0,
        type_: 0,
        code: 0,
        value: 0,
    }; 32];

    let result = loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            break if peak.is_empty() {
                None
            } else {
                Some(peak.into_iter().collect())
            };
        }
        let mut pfds: Vec<libc::pollfd> = fds
            .iter()
            .map(|&(fd, _)| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        let rc = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 100) };
        if rc <= 0 {
            continue;
        }
        for (idx, pfd) in pfds.iter().enumerate() {
            if (pfd.revents & libc::POLLIN) == 0 {
                continue;
            }
            let is_touchpad = fds[idx].1;
            loop {
                let n = unsafe {
                    libc::read(
                        pfd.fd,
                        ev_buf.as_mut_ptr().cast(),
                        std::mem::size_of_val(&ev_buf),
                    )
                };
                if n <= 0 {
                    break;
                }
                let count = (n as usize) / std::mem::size_of::<InputEvent>();
                for ev in &ev_buf[..count] {
                    if ev.type_ != EV_KEY {
                        continue;
                    }
                    // On PlayStation touchpad devices, ignore BTN_TOUCH / finger-count keys
                    // and only record the physical touchpad click (BTN_LEFT = 0x110).
                    if is_touchpad && ev.code != BTN_LEFT {
                        continue;
                    }
                    if ev.value == 1 {
                        held.insert(ev.code);
                        peak.insert(ev.code);
                    } else if ev.value == 0 {
                        held.remove(&ev.code);
                    }
                }
            }
        }
        if !peak.is_empty() && held.is_empty() {
            break Some(peak.into_iter().collect());
        }
    };

    for (fd, _) in fds {
        unsafe { libc::close(fd) };
    }
    result
}

impl State {
    pub(super) fn load() -> State {
        let value: Value = fs::read_to_string(file())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);

        let mut cpu0_freqs_khz = read_freq_list(Path::new(
            "/sys/devices/system/cpu/cpufreq/policy0/scaling_available_frequencies",
        ));
        if cpu0_freqs_khz.is_empty() {
            cpu0_freqs_khz = vec![384_000, 1_555_200, 2_496_000, 3_628_800];
        }
        let mut cpu6_freqs_khz = read_freq_list(Path::new(
            "/sys/devices/system/cpu/cpufreq/policy6/scaling_available_frequencies",
        ));
        if cpu6_freqs_khz.is_empty() {
            cpu6_freqs_khz = vec![768_000, 2_112_000, 3_398_400, 4_396_800];
        }
        let mut gpu_freqs_hz = find_gpu_freqs();
        if gpu_freqs_hz.is_empty() {
            gpu_freqs_hz = vec![160_000_000, 500_000_000, 902_000_000, 1_200_000_000];
        }

        let ctrl = &value["controller"];
        let prof = &value["custom_profile"];

        let mut controllers: Vec<ControllerEntry> = Vec::new();
        if let Some(saved) = ctrl["devices"].as_array() {
            for item in saved {
                let Some(id) = item["id"].as_str() else {
                    continue;
                };
                let name = item["name"].as_str().unwrap_or(id).to_owned();
                let vid_pid = item["vid_pid"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| id.splitn(3, ':').take(2).collect::<Vec<_>>().join(":"));
                let emulate = item["emulate"].as_bool().unwrap_or(false);
                let style = item["style"]
                    .as_str()
                    .and_then(ButtonStyle::from_word)
                    .unwrap_or_else(|| ButtonStyle::detect(&vid_pid, &name));
                controllers.push(ControllerEntry {
                    id: id.to_owned(),
                    name,
                    vid_pid,
                    emulate,
                    connected: false,
                    style,
                });
            }
        }

        let mut remaps: Vec<ButtonRemap> = Vec::new();
        if let Some(saved) = ctrl["remaps"].as_array() {
            for item in saved {
                let Some(action) = item["action"].as_str() else {
                    continue;
                };
                let codes: Vec<u16> = item["codes"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_u64().and_then(|n| u16::try_from(n).ok()))
                            .collect()
                    })
                    .unwrap_or_default();
                if codes.is_empty() {
                    continue;
                }
                let controller_id = item["controller_id"]
                    .as_str()
                    .unwrap_or("*")
                    .to_owned();
                remaps.push(ButtonRemap {
                    controller_id,
                    codes,
                    action: action.to_owned(),
                });
            }
        }

        let cpu0_max_idx = closest_index(&cpu0_freqs_khz, prof["cpu0_max_khz"].as_u64());
        let cpu6_max_idx = closest_index(&cpu6_freqs_khz, prof["cpu6_max_khz"].as_u64());
        let gpu_max_idx = closest_index(&gpu_freqs_hz, prof["gpu_max_hz"].as_u64());

        let mut state = State {
            emulator_enabled: ctrl["enabled"].as_bool().unwrap_or(false),
            phone_gyro: ctrl["phone_gyro"].as_bool().unwrap_or(true),
            rumble_haptics: ctrl["rumble_haptics"].as_bool().unwrap_or(true),
            trigger_role: TRIGGER_ROLE_WORDS
                .iter()
                .position(|w| ctrl["trigger_role"].as_str() == Some(*w))
                .unwrap_or(0),
            controllers,
            remaps,
            remap_controller_idx: 0,
            remap_picker_open: false,
            remap_picker_flip: None,
            selected_action: 0,
            recording_cancel: None,
            record_notice: None,
            toast: None,
            toast_seq: 0,
            cpu0_freqs_khz,
            cpu6_freqs_khz,
            gpu_freqs_hz,
            cpu0_max_idx,
            cpu6_max_idx,
            gpu_max_idx,
            fan_mode: FAN_MODE_WORDS
                .iter()
                .position(|w| prof["fan"].as_str() == Some(*w))
                .unwrap_or(0),
            pump_mode: PUMP_MODE_WORDS
                .iter()
                .position(|w| prof["pump"].as_str() == Some(*w))
                .unwrap_or(0),
        };
        state.refresh_controllers();
        state
    }

    /// Re-scans `/sys/class/hidraw/*` and updates `connected` status in place.
    pub(super) fn refresh_controllers(&mut self) -> bool {
        let live = detect_connected_controllers();
        let before: Vec<(String, bool)> = self
            .controllers
            .iter()
            .map(|c| (c.id.clone(), c.connected))
            .collect();

        for c in &mut self.controllers {
            c.connected = false;
        }
        for live_dev in live {
            if let Some(existing) = self.controllers.iter_mut().find(|c| c.id == live_dev.id) {
                existing.connected = true;
                existing.name = live_dev.name;
            } else {
                self.controllers.push(live_dev);
            }
        }
        self.controllers
            .sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| a.name.cmp(&b.name)));
        if self.remap_controller_idx >= self.controllers.len() {
            self.remap_controller_idx = 0;
        }

        let after: Vec<(String, bool)> = self
            .controllers
            .iter()
            .map(|c| (c.id.clone(), c.connected))
            .collect();
        before != after
    }

    fn active_remap_controller(&self) -> Option<&ControllerEntry> {
        self.controllers.get(self.remap_controller_idx)
    }

    fn picker_opened(&self, now: Instant) -> f32 {
        let Some((to, tween)) = self.remap_picker_flip else {
            return f32::from(u8::from(self.remap_picker_open));
        };
        let millis = if to { motion::IN } else { motion::OUT };
        let t = decelerate(tween.segment(0, millis).progress(now));
        if to { t } else { 1.0 - t }
    }

    pub(super) fn animating(&self, now: Instant) -> bool {
        self.remap_picker_flip
            .is_some_and(|(_, tween)| tween.segment(0, motion::IN).running(now))
    }

    pub(super) fn save(&self) -> io::Result<()> {
        let file = file();
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let devices: Vec<Value> = self
            .controllers
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "name": c.name,
                    "vid_pid": c.vid_pid,
                    "emulate": c.emulate,
                    "style": c.style.word(),
                })
            })
            .collect();
        let remaps: Vec<Value> = self
            .remaps
            .iter()
            .map(|r| {
                json!({
                    "controller_id": r.controller_id,
                    "codes": r.codes,
                    "action": r.action,
                })
            })
            .collect();
        let value = json!({
            "controller": {
                "enabled": self.emulator_enabled,
                "target": "dualsense",
                "phone_gyro": self.phone_gyro,
                "rumble_haptics": self.rumble_haptics,
                "trigger_role": TRIGGER_ROLE_WORDS[self.trigger_role],
                "devices": devices,
                "remaps": remaps,
            },
            "custom_profile": {
                "cpu0_max_khz": self.cpu0_freqs_khz.get(self.cpu0_max_idx).copied().unwrap_or(0),
                "cpu6_max_khz": self.cpu6_freqs_khz.get(self.cpu6_max_idx).copied().unwrap_or(0),
                "gpu_max_hz": self.gpu_freqs_hz.get(self.gpu_max_idx).copied().unwrap_or(0),
                "fan": FAN_MODE_WORDS[self.fan_mode],
                "pump": PUMP_MODE_WORDS[self.pump_mode],
            },
        });
        let temporary = file.with_extension("json.tmp");
        fs::write(
            &temporary,
            serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string()),
        )?;
        fs::rename(temporary, file)
    }
}

impl Settings {
    pub(super) fn gaming_summary(&self) -> Option<SharedString> {
        if self.gaming.emulator_enabled {
            Some("Virtual DualSense on, custom profile".into())
        } else {
            None
        }
    }

    /// Shows a short Android-style bottom toast for 2.5 seconds.
    pub(super) fn show_gaming_toast(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.gaming.toast_seq = self.gaming.toast_seq.wrapping_add(1);
        let seq = self.gaming.toast_seq;
        self.gaming.toast = Some((message.into(), seq));
        cx.notify();
        cx.spawn(async move |this, cx| {
            async_io::Timer::after(Duration::from_millis(2500)).await;
            let _ = this.update(cx, |this, cx| {
                if this.gaming.toast.as_ref().is_some_and(|(_, s)| *s == seq) {
                    this.gaming.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Floating Android-like toast pill at the bottom of the Settings window.
    pub(super) fn gaming_toast(&self) -> Option<Div> {
        let (msg, _) = self.gaming.toast.as_ref()?;
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(dp(36.))
                .flex()
                .justify_center()
                .px(dp(24.))
                .child(
                    div()
                        .px(dp(18.))
                        .py(dp(10.))
                        .rounded(dp(22.))
                        .bg(solid(self.look.palette.foreground))
                        .text_color(solid(self.look.palette.canvas))
                        .child(say(msg.clone())),
                ),
        )
    }

    /// Refreshes connected controllers every second while Virtual DualSense or
    /// Button Remapper is open.
    pub(super) fn follow_gaming(&mut self, cx: &mut Context<Self>) {
        if !matches!(
            self.screen,
            Screen::VirtualDualSense | Screen::ButtonRemapper
        ) {
            return;
        }
        if self.gaming.refresh_controllers() {
            cx.notify();
        }
        cx.spawn(async move |this, cx| {
            loop {
                async_io::Timer::after(Duration::from_secs(1)).await;
                let keep = this
                    .update(cx, |this, cx| {
                        if !matches!(
                            this.screen,
                            Screen::VirtualDualSense | Screen::ButtonRemapper
                        ) {
                            return false;
                        }
                        if this.gaming.refresh_controllers() {
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    /// Top-level **Game Mode** page.
    pub(super) fn gaming_page(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let state = &self.gaming;
        let live = layer.live();
        let mut parts = Vec::new();

        // --- Controllers ---
        parts.push(self.chip_row("Controllers"));
        let vds_summary: SharedString = if state.emulator_enabled {
            let count = state
                .controllers
                .iter()
                .filter(|c| c.emulate && c.connected)
                .count();
            if count > 0 {
                format!("On • {count} active").into()
            } else {
                "On".into()
            }
        } else {
            "Off".into()
        };
        let vds_row = self
            .row(
                "gaming.vds",
                Some(Icon::Gamepad),
                "Virtual DualSense",
                Some(vds_summary),
                (true, false),
            )
            .child(self.chevron());

        let remap_summary: SharedString = match state.remaps.len() {
            0 => "None".into(),
            1 => "1 remap".into(),
            n => format!("{n} remaps").into(),
        };
        let remap_row = self
            .row(
                "gaming.remapper",
                None,
                "Button remapper",
                Some(remap_summary),
                (false, false),
            )
            .child(self.chevron());

        let trig_disabled = if state.emulator_enabled { 0 } else { 1u32 << 1 };
        let trig_picked = if !state.emulator_enabled && state.trigger_role == 1 {
            0
        } else {
            state.trigger_role
        };

        let ctrl_island = island(&self.look)
            .child(self.live(vds_row, live, cx, |this, window, cx| {
                this.open(Screen::VirtualDualSense, window, cx)
            }))
            .child(self.live(remap_row, live, cx, |this, window, cx| {
                this.open(Screen::ButtonRemapper, window, cx)
            }))
            .child(self.options_row_masked(
                "gaming.triggers",
                "Shoulder triggers",
                Some(TRIGGER_ROLE_DESCS[trig_picked].into()),
                TRIGGER_ROLES,
                trig_picked,
                trig_disabled,
                live,
                (false, true),
                cx,
                Rc::new(|this, option, _, cx| {
                    if option == 1 && !this.gaming.emulator_enabled {
                        this.show_gaming_toast("Please enable Virtual DualSense first", cx);
                        return;
                    }
                    this.gaming.trigger_role = option.min(TRIGGER_ROLES.len() - 1);
                    this.keep_gaming(cx);
                }),
            ));
        parts.push(ctrl_island);

        // --- Custom performance profile ---
        parts.push(self.chip_row("Custom performance profile (for Gaming Menu)"));

        let cpu0_shown = state
            .cpu0_freqs_khz
            .get(state.cpu0_max_idx)
            .map(|&f| format_khz(f))
            .unwrap_or_else(|| "Max".into());
        let cpu6_shown = state
            .cpu6_freqs_khz
            .get(state.cpu6_max_idx)
            .map(|&f| format_khz(f))
            .unwrap_or_else(|| "Max".into());
        let gpu_shown = state
            .gpu_freqs_hz
            .get(state.gpu_max_idx)
            .map(|&f| format_hz(f))
            .unwrap_or_else(|| "Max".into());

        let perf_island = island(&self.look)
            .child(self.slider_row(
                "gaming.cpu0_max",
                None,
                "Performance CPU max",
                Some("Cores 0–5 frequency cap".into()),
                cpu0_shown.into(),
                index_to_level(state.cpu0_max_idx, state.cpu0_freqs_khz.len()),
                live,
                (true, false),
                cx,
                Rc::new(|this, level, done, cx| {
                    let len = this.gaming.cpu0_freqs_khz.len();
                    this.gaming.cpu0_max_idx = level_to_index(level, len);
                    if done {
                        this.keep_gaming(cx);
                    } else {
                        cx.notify();
                    }
                }),
            ))
            .child(self.slider_row(
                "gaming.cpu6_max",
                None,
                "Prime CPU max",
                Some("Cores 6–7 frequency cap".into()),
                cpu6_shown.into(),
                index_to_level(state.cpu6_max_idx, state.cpu6_freqs_khz.len()),
                live,
                (false, false),
                cx,
                Rc::new(|this, level, done, cx| {
                    let len = this.gaming.cpu6_freqs_khz.len();
                    this.gaming.cpu6_max_idx = level_to_index(level, len);
                    if done {
                        this.keep_gaming(cx);
                    } else {
                        cx.notify();
                    }
                }),
            ))
            .child(self.slider_row(
                "gaming.gpu_max",
                None,
                "GPU max clock",
                Some("Adreno GPU frequency cap".into()),
                gpu_shown.into(),
                index_to_level(state.gpu_max_idx, state.gpu_freqs_hz.len()),
                live,
                (false, false),
                cx,
                Rc::new(|this, level, done, cx| {
                    let len = this.gaming.gpu_freqs_hz.len();
                    this.gaming.gpu_max_idx = level_to_index(level, len);
                    if done {
                        this.keep_gaming(cx);
                    } else {
                        cx.notify();
                    }
                }),
            ))
            .child(self.options_row(
                "gaming.fan",
                "Cooling fan",
                None,
                FAN_MODES,
                state.fan_mode,
                live,
                (false, false),
                cx,
                Rc::new(|this, option, _, cx| {
                    this.gaming.fan_mode = option.min(FAN_MODES.len() - 1);
                    this.keep_gaming(cx);
                }),
            ))
            .child(self.options_row(
                "gaming.pump",
                "Liquid cooling pump",
                None,
                PUMP_MODES,
                state.pump_mode,
                live,
                (false, true),
                cx,
                Rc::new(|this, option, _, cx| {
                    this.gaming.pump_mode = option.min(PUMP_MODES.len() - 1);
                    this.keep_gaming(cx);
                }),
            ));
        parts.push(perf_island);

        parts
    }

    /// **Virtual DualSense** sub-screen: master toggle on top, everything else
    /// grayed out and non-interactive while disabled.
    pub(super) fn virtual_dualsense_screen(
        &self,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let state = &self.gaming;
        let live = layer.live();
        let enabled = state.emulator_enabled;
        let active = live && enabled;
        let mut parts = Vec::new();

        // Master toggle on top
        let master_row = self
            .row(
                "gaming.vds.master",
                None,
                "Use Virtual DualSense",
                Some("Turn selected controllers + phone gyro into one DualSense".into()),
                (true, true),
            )
            .child(self.switch(f32::from(u8::from(enabled))));
        parts.push(
            island(&self.look).child(self.live(master_row, live, cx, move |this, _, cx| {
                this.gaming.emulator_enabled = !enabled;
                this.keep_gaming(cx);
            })),
        );

        // Motion and haptics (dimmed when disabled)
        let gyro = state.phone_gyro;
        let gyro_row = self
            .row(
                "gaming.vds.gyro",
                None,
                "Phone gyroscope",
                Some("Stream phone IMU into DualSense motion for Steam & emulators".into()),
                (true, false),
            )
            .child(self.switch(f32::from(u8::from(gyro))));

        let haptics = state.rumble_haptics;
        let haptics_row = self
            .row(
                "gaming.vds.haptics",
                None,
                "Forward rumble to phone",
                Some("Play controller vibration on the phone's haptics motor".into()),
                (false, true),
            )
            .child(self.switch(f32::from(u8::from(haptics))));

        let opts_island = island(&self.look)
            .when(!enabled, |d| d.opacity(FAINT))
            .child(self.live(gyro_row, active, cx, move |this, _, cx| {
                this.gaming.phone_gyro = !gyro;
                this.keep_gaming(cx);
            }))
            .child(self.live(haptics_row, active, cx, move |this, _, cx| {
                this.gaming.rumble_haptics = !haptics;
                this.keep_gaming(cx);
            }));
        parts.push(opts_island);

        // Controllers to emulate (dimmed when disabled)
        parts.push(
            self.chip_row("Controllers to emulate")
                .when(!enabled, |d| d.opacity(FAINT)),
        );
        if state.controllers.is_empty() {
            let empty_row = self.row(
                "gaming.vds.empty",
                None,
                "No controllers detected",
                Some("Connect a controller to see it here".into()),
                (true, true),
            );
            parts.push(
                island(&self.look)
                    .when(!enabled, |d| d.opacity(FAINT))
                    .child(empty_row),
            );
        } else {
            let count = state.controllers.len();
            let mut dev_island = island(&self.look).when(!enabled, |d| d.opacity(FAINT));
            let secondary = solid(self.look.palette.secondary);
            for (ix, dev) in state.controllers.iter().enumerate() {
                let first = ix == 0;
                let last = ix + 1 == count;
                let emulate = dev.emulate;
                let detail = if dev.connected {
                    format!("{} • Connected", dev.vid_pid)
                } else {
                    format!("{} • Disconnected", dev.vid_pid)
                };
                let remove_btn = div()
                    .id(("gaming.ctrl.rm", ix))
                    .flex_none()
                    .p(dp(6.))
                    .rounded(dp(8.))
                    .child(icon(Icon::Delete, dp(18.), secondary))
                    .when(active, |el| {
                        el.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if ix < this.gaming.controllers.len() {
                                let removed_id = this.gaming.controllers.remove(ix).id;
                                this.gaming.remaps.retain(|r| r.controller_id != removed_id);
                                if this.gaming.remap_controller_idx >= this.gaming.controllers.len() {
                                    this.gaming.remap_controller_idx = 0;
                                }
                                this.keep_gaming(cx);
                            }
                        }))
                    });
                let row = self
                    .row(
                        ("gaming.ctrl", ix),
                        None,
                        dev.name.clone(),
                        Some(detail.into()),
                        (first, last),
                    )
                    .child(remove_btn)
                    .child(self.switch(f32::from(u8::from(emulate))));
                dev_island = dev_island.child(self.live(row, active, cx, move |this, _, cx| {
                    if let Some(entry) = this.gaming.controllers.get_mut(ix) {
                        entry.emulate = !emulate;
                        this.keep_gaming(cx);
                    }
                }));
            }
            parts.push(dev_island);
        }

        parts
    }

    /// **Button remapper** sub-screen: per-controller remap profile, button
    /// glyph style (PlayStation / Xbox / Nintendo), live button/combo capture
    /// (including DualSense Touchpad / Capture), and saved remaps list.
    pub(super) fn button_remapper_screen(
        &self,
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let state = &self.gaming;
        let live = layer.live();
        let recording = state.recording_cancel.is_some();
        let secondary = solid(self.look.palette.secondary);
        let mut parts = Vec::new();

        // Controller profile picker (expandable menu matching Slider > App)
        parts.push(self.chip_row("Controller profile"));
        let now = Instant::now();
        let opened = state.picker_opened(now);
        let active_ctrl = state.active_remap_controller();
        let active_id = active_ctrl
            .map(|c| c.id.clone())
            .unwrap_or_else(|| "*".to_owned());
        let active_style = active_ctrl.map_or(ButtonStyle::Xbox, |c| c.style);

        if let Some(ctrl) = active_ctrl {
            let radius = px(self.look.group_radius());
            let header = div()
                .id("gaming.remap.profile")
                .flex()
                .items_center()
                .gap(dp(8.))
                .px(dp(ROW_PAD))
                .py(dp(12.))
                .rounded_t(radius)
                .when(opened <= 0.0, |row| row.rounded_b(radius))
                .child(
                    self.chevron()
                        .with_transformation(Transformation::rotate(radians(
                            (90.0 * opened).to_radians(),
                        ))),
                )
                .child(div().flex_1().child(self.text_column("Controller", None)))
                .child(self.value(ctrl.name.clone()));

            let mut picker_island = island(&self.look).child(self.live(
                header,
                live && !recording,
                cx,
                |this, _, cx| {
                    let open = !this.gaming.remap_picker_open;
                    this.gaming.remap_picker_open = open;
                    this.gaming.remap_picker_flip = Some((
                        open,
                        this.look.tween(if open { motion::IN } else { motion::OUT }),
                    ));
                    cx.notify();
                },
            ));

            if opened > 0.0 {
                let count = state.controllers.len();
                let rows = state.controllers.iter().enumerate().fold(
                    div().flex().flex_col(),
                    |rows, (ix, dev)| {
                        let chosen = ix == state.remap_controller_idx;
                        let detail = format!(
                            "{} • {}",
                            dev.vid_pid,
                            if dev.connected {
                                "Connected"
                            } else {
                                "Disconnected"
                            }
                        );
                        let row = self
                            .row(
                                ("gaming.remap.pick", ix),
                                Some(Icon::Gamepad),
                                dev.name.clone(),
                                Some(detail.into()),
                                (false, ix + 1 == count),
                            )
                            .when(chosen, |row| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .size(dp(10.))
                                        .rounded_full()
                                        .bg(solid(self.look.accent)),
                                )
                            });
                        rows.child(self.separator(0.)).child(self.live(
                            row,
                            live && !recording && state.remap_picker_open,
                            cx,
                            move |this, _, cx| {
                                this.gaming.remap_controller_idx = ix;
                                this.gaming.remap_picker_open = false;
                                this.gaming.remap_picker_flip =
                                    Some((false, this.look.tween(motion::OUT)));
                                this.gaming.record_notice = None;
                                cx.notify();
                            },
                        ))
                    },
                );
                picker_island = picker_island.child(
                    div()
                        .relative()
                        .top(dp(-motion::NEW_MESSAGE_RISE * (1.0 - opened)))
                        .opacity(opened)
                        .child(rows),
                );
            }
            parts.push(picker_island);

            let style_island = island(&self.look).child(self.options_row(
                "gaming.remap.style",
                "Button labels",
                Some("Match the labels printed on this controller".into()),
                BUTTON_STYLES,
                ctrl.style as usize,
                live && !recording,
                (true, true),
                cx,
                Rc::new(|this, option, _, cx| {
                    let idx = this.gaming.remap_controller_idx;
                    if let Some(c) = this.gaming.controllers.get_mut(idx) {
                        c.style = match option {
                            0 => ButtonStyle::PlayStation,
                            1 => ButtonStyle::Xbox,
                            _ => ButtonStyle::Nintendo,
                        };
                        this.keep_gaming(cx);
                    }
                }),
            ));
            parts.push(style_island);
        } else {
            let empty_prof = self.row(
                "gaming.remap.noprof",
                Some(Icon::Gamepad),
                "No controller selected",
                Some("Connect a controller to create its remap profile".into()),
                (true, true),
            );
            parts.push(island(&self.look).child(empty_prof));
        }

        // Active remaps for this controller
        parts.push(self.chip_row("Active remaps"));
        let matching: Vec<(usize, &ButtonRemap)> = state
            .remaps
            .iter()
            .enumerate()
            .filter(|(_, r)| r.controller_id == active_id || r.controller_id == "*")
            .collect();
        if matching.is_empty() {
            let empty_row = self.row(
                "gaming.remap.empty",
                None,
                "No button remaps",
                Some("Add one below to bind a button or combo to a DualSense action".into()),
                (true, true),
            );
            parts.push(island(&self.look).child(empty_row));
        } else {
            let count = matching.len();
            let mut list_island = island(&self.look);
            for (pos, (real_ix, remap)) in matching.into_iter().enumerate() {
                let first = pos == 0;
                let last = pos + 1 == count;
                let trigger_label = format_combo_label(&remap.codes, active_style);
                let title = format!("{trigger_label} → {}", action_label(&remap.action));
                let remove_btn = div()
                    .id(("gaming.remap.rm", real_ix))
                    .flex_none()
                    .p(dp(6.))
                    .rounded(dp(8.))
                    .child(icon(Icon::Delete, dp(18.), secondary))
                    .when(live, |el| {
                        el.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if real_ix < this.gaming.remaps.len() {
                                this.gaming.remaps.remove(real_ix);
                                this.keep_gaming(cx);
                            }
                        }))
                    });
                let row = self
                    .row(
                        ("gaming.remap.item", real_ix),
                        None,
                        title,
                        None,
                        (first, last),
                    )
                    .child(remove_btn);
                list_island = list_island.child(row);
            }
            parts.push(list_island);
        }

        // Add remap
        parts.push(self.chip_row("Add a remap"));
        let sel = state.selected_action;
        let row1_picked = if sel < 4 { sel } else { usize::MAX };
        let row2_picked = if (4..8).contains(&sel) {
            sel - 4
        } else {
            usize::MAX
        };
        let row3_picked = if sel >= 8 { sel - 8 } else { usize::MAX };

        let record_title: SharedString = if recording {
            format!(
                "Listening for {}…",
                REMAP_ACTION_LABELS[state.selected_action]
            )
            .into()
        } else {
            format!(
                "Record trigger for {}",
                REMAP_ACTION_LABELS[state.selected_action]
            )
            .into()
        };
        let record_detail: SharedString = if recording {
            "Press a button or hold a combo on your controller (tap to cancel)".into()
        } else if let Some(notice) = &state.record_notice {
            notice.clone()
        } else {
            "Tap here, then press any button or combo on your controller".into()
        };

        let record_row = self
            .row(
                "gaming.remap.record",
                None,
                record_title,
                Some(record_detail),
                (false, true),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(solid(if recording {
                        self.look.palette.error
                    } else {
                        self.look.palette.foreground
                    }))
                    .child(say(if recording { "Cancel" } else { "Record" })),
            );

        let add_island = island(&self.look)
            .child(self.options_row(
                "gaming.remap.act1",
                "Action to emulate",
                Some("Choose which DualSense button the trigger will press".into()),
                REMAP_ACTIONS_1,
                row1_picked,
                live && !recording,
                (true, false),
                cx,
                Rc::new(|this, option, _, cx| {
                    this.gaming.selected_action = option.min(3);
                    this.gaming.record_notice = None;
                    cx.notify();
                }),
            ))
            .child(self.options_row(
                "gaming.remap.act2",
                "More actions",
                None,
                REMAP_ACTIONS_2,
                row2_picked,
                live && !recording,
                (false, false),
                cx,
                Rc::new(|this, option, _, cx| {
                    this.gaming.selected_action = 4 + option.min(3);
                    this.gaming.record_notice = None;
                    cx.notify();
                }),
            ))
            .child(self.options_row(
                "gaming.remap.act3",
                "Menus",
                Some("Steam Quick Menu (Home+A) or Denial Game Mode (Home+B)".into()),
                REMAP_ACTIONS_3,
                row3_picked,
                live && !recording,
                (false, false),
                cx,
                Rc::new(|this, option, _, cx| {
                    this.gaming.selected_action = 8 + option.min(1);
                    this.gaming.record_notice = None;
                    cx.notify();
                }),
            ))
            .child(self.live(record_row, live, cx, |this, _, cx| {
                this.toggle_remap_recording(cx);
            }));
        parts.push(add_island);

        parts
    }

    fn toggle_remap_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = self.gaming.recording_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
            self.gaming.record_notice = Some("Cancelled".into());
            cx.notify();
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.gaming.recording_cancel = Some(cancel.clone());
        self.gaming.record_notice = None;
        let action_word = REMAP_ACTION_WORDS[self.gaming.selected_action].to_owned();
        let controller_id = self
            .gaming
            .active_remap_controller()
            .map(|c| c.id.clone())
            .unwrap_or_else(|| "*".to_owned());
        let style = self
            .gaming
            .active_remap_controller()
            .map_or(ButtonStyle::Xbox, |c| c.style);
        cx.notify();

        let (tx, rx) = async_channel::bounded::<Option<Vec<u16>>>(1);
        std::thread::spawn(move || {
            let captured = capture_gamepad_combo(cancel);
            let _ = tx.send_blocking(captured);
        });

        cx.spawn(async move |this, cx| {
            let captured = rx.recv().await.ok().flatten();
            let _ = this.update(cx, |this, cx| {
                this.gaming.recording_cancel = None;
                match captured {
                    Some(codes) if !codes.is_empty() => {
                        let label = format_combo_label(&codes, style);
                        this.gaming
                            .remaps
                            .retain(|r| !(r.controller_id == controller_id && r.codes == codes));
                        this.gaming.remaps.push(ButtonRemap {
                            controller_id,
                            codes,
                            action: action_word.clone(),
                        });
                        this.gaming.record_notice =
                            Some(format!("Saved {label} → {}", action_label(&action_word)).into());
                        this.keep_gaming(cx);
                    }
                    _ => {
                        this.gaming.record_notice = Some(
                            "No controller input detected — make sure a controller is connected"
                                .into(),
                        );
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn keep_gaming(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.gaming.save() {
            eprintln!("gaming settings: save failed: {error}");
        }
        cx.notify();
    }
}
