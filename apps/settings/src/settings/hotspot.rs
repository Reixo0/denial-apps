//! The Hotspot page: shares the phone's connection over Wi-Fi AP mode via
//! NetworkManager (`ipv4.method=shared`, backed by dnsmasq). Lets the user
//! toggle the hotspot, set its SSID, WPA2 password, and 2.4/5 GHz band, and
//! lists connected clients.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use denial_look_gpui::{Icon, island};
use gpui::{Context, Div, Focusable, SharedString, Task, Window, prelude::*};

use super::parts::Fill;
use super::{Dialog, Layer, Settings};

const CONN_NAME: &str = "Hotspot";
const DEFAULT_SSID: &str = "RedMagic 11 Pro";
/// Channel 6 (2437 MHz) is allowed in every regulatory domain, including
/// ath12k's self-managed world regdomain (channel 13 is disabled, and 5 GHz
/// channels are marked No-IR).
const CHANNEL_24: &str = "6";

#[derive(Clone, Debug)]
struct HotspotClient {
    mac: String,
    ip: String,
    name: String,
}

#[derive(Clone, Debug)]
struct Snapshot {
    active: bool,
    ssid: String,
    password: String,
    band_5ghz: bool,
    clients: Vec<HotspotClient>,
}

pub(super) struct State {
    active: bool,
    ssid: String,
    password: String,
    band_5ghz: bool,
    clients: Vec<HotspotClient>,
    loaded: bool,
    busy: bool,
    error: Option<String>,
    task: Option<Task<()>>,
}

impl State {
    pub(super) fn new() -> Self {
        Self {
            active: false,
            ssid: DEFAULT_SSID.to_owned(),
            password: load_cached_password().unwrap_or_else(default_password),
            band_5ghz: false,
            clients: Vec::new(),
            loaded: false,
            busy: false,
            error: None,
            task: None,
        }
    }
}

impl Settings {
    pub(super) fn refresh_hotspot(&mut self, cx: &mut Context<Self>) {
        let fallback_ssid = self.hotspot.ssid.clone();
        let fallback_pw = self.hotspot.password.clone();
        self.hotspot.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { read_snapshot(&fallback_ssid, &fallback_pw) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.hotspot.loaded = true;
                view.hotspot.busy = false;
                match result {
                    Ok(snap) => {
                        view.hotspot.active = snap.active;
                        view.hotspot.ssid = snap.ssid;
                        view.hotspot.password = snap.password;
                        view.hotspot.band_5ghz = snap.band_5ghz;
                        view.hotspot.clients = snap.clients;
                        view.hotspot.error = None;
                    }
                    Err(err) => view.hotspot.error = Some(err),
                }
                cx.notify();
            });
        }));
    }

    fn hotspot_action(
        &mut self,
        ok_note: Option<&'static str>,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        self.hotspot.busy = true;
        self.hotspot.error = None;
        let fallback_ssid = self.hotspot.ssid.clone();
        let fallback_pw = self.hotspot.password.clone();
        cx.notify();
        self.hotspot.task = Some(cx.spawn(async move |this, cx| {
            let (res, snap) = cx
                .background_executor()
                .spawn(async move {
                    let res = work();
                    let snap = read_snapshot(&fallback_ssid, &fallback_pw);
                    (res, snap)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.hotspot.busy = false;
                view.hotspot.loaded = true;
                if let Ok(snap) = snap {
                    view.hotspot.active = snap.active;
                    view.hotspot.ssid = snap.ssid;
                    view.hotspot.password = snap.password;
                    view.hotspot.band_5ghz = snap.band_5ghz;
                    view.hotspot.clients = snap.clients;
                }
                match res {
                    Ok(()) => {
                        view.hotspot.error = None;
                        if let Some(note) = ok_note {
                            view.note(note, cx);
                        }
                    }
                    Err(err) => view.hotspot.error = Some(err),
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn ask_hotspot_ssid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.hotspot.ssid.clone();
        self.text_field
            .update(cx, |input, cx| input.set_text(current, cx));
        self.show(Dialog::HotspotSsid, cx);
        window.focus(&self.text_field.focus_handle(cx), cx);
    }

    pub(super) fn ask_hotspot_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.hotspot.password.clone();
        self.text_field
            .update(cx, |input, cx| input.set_text(current, cx));
        self.show(Dialog::HotspotPassword, cx);
        window.focus(&self.text_field.focus_handle(cx), cx);
    }

    pub(super) fn submit_hotspot_ssid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ssid = self.text_field.read(cx).text().trim().to_owned();
        if ssid.is_empty() || ssid.len() > 32 {
            return;
        }
        self.dismiss(window, cx);
        self.hotspot.ssid = ssid.clone();
        let password = self.hotspot.password.clone();
        let band_5ghz = self.hotspot.band_5ghz;
        let restart = self.hotspot.active;
        self.hotspot_action(Some("Hotspot name saved"), cx, move || {
            save_config(&ssid, &password, band_5ghz, false, restart)
        });
    }

    pub(super) fn submit_hotspot_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = self.text_field.read(cx).text().trim().to_owned();
        if password.len() < 8 || password.len() > 63 {
            return;
        }
        self.dismiss(window, cx);
        self.hotspot.password = password.clone();
        let ssid = self.hotspot.ssid.clone();
        let band_5ghz = self.hotspot.band_5ghz;
        let restart = self.hotspot.active;
        self.hotspot_action(Some("Hotspot password saved"), cx, move || {
            save_config(&ssid, &password, band_5ghz, true, restart)
        });
    }

    pub(super) fn hotspot_summary(&self) -> Option<SharedString> {
        if !self.hotspot.loaded {
            return None;
        }
        if !self.hotspot.active {
            return Some("Off".into());
        }
        let n = self.hotspot.clients.len();
        Some(
            if n == 0 {
                format!("On · {}", self.hotspot.ssid).into()
            } else if n == 1 {
                format!("On · {} · 1 device", self.hotspot.ssid).into()
            } else {
                format!("On · {} · {n} devices", self.hotspot.ssid).into()
            },
        )
    }

    pub(super) fn hotspot_page(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let live = layer.live() && !self.hotspot.busy;
        let mut parts = Vec::new();

        if let Some(err) = &self.hotspot.error {
            parts.push(self.note_line(err.clone()));
        }

        if !self.hotspot.loaded {
            parts.push(self.note_line("Checking hotspot status…"));
            return parts;
        }

        let toggle_detail = if self.hotspot.busy {
            if self.hotspot.active {
                "Turning off…"
            } else {
                "Starting hotspot…"
            }
        } else if self.hotspot.active {
            "Sharing this phone's mobile connection"
        } else {
            "Off"
        };

        let target_on = !self.hotspot.active;
        let ssid = self.hotspot.ssid.clone();
        let password = self.hotspot.password.clone();
        let band_5ghz = self.hotspot.band_5ghz;
        let power_row = self
            .row(
                "hotspot-toggle",
                Some(Icon::Hotspot),
                "Wi-Fi hotspot",
                Some(toggle_detail.into()),
                (true, true),
            )
            .child(self.toggle(self.hotspot.active));
        let power_row = self.live(power_row, live, cx, move |this, _, cx| {
            let ssid = ssid.clone();
            let password = password.clone();
            let note = if target_on {
                Some("Hotspot turned on")
            } else {
                Some("Hotspot turned off")
            };
            this.hotspot_action(note, cx, move || {
                if target_on {
                    start_hotspot(&ssid, &password, band_5ghz)
                } else {
                    stop_hotspot()
                }
            });
        });
        parts.push(island(&self.look).child(power_row));

        parts.push(self.chip_row("Configuration"));
        let ssid_row = self
            .row(
                "hotspot-ssid",
                None,
                "Hotspot name",
                Some(self.hotspot.ssid.clone().into()),
                (true, false),
            )
            .child(self.chevron());
        let ssid_row = self.live(ssid_row, live, cx, |this, window, cx| {
            this.ask_hotspot_ssid(window, cx);
        });

        let pw_row = self
            .row(
                "hotspot-password",
                None,
                "Hotspot password",
                Some(self.hotspot.password.clone().into()),
                (false, false),
            )
            .child(self.chevron());
        let pw_row = self.live(pw_row, live, cx, |this, window, cx| {
            this.ask_hotspot_password(window, cx);
        });

        let band_row = self
            .row(
                "hotspot-band",
                None,
                "AP band",
                Some("2.4 GHz (channel 6) · 5 GHz AP is blocked by Wi-Fi world regdomain".into()),
                (false, true),
            );

        parts.push(
            island(&self.look)
                .child(ssid_row)
                .child(self.separator(0.))
                .child(pw_row)
                .child(self.separator(0.))
                .child(band_row),
        );

        if self.hotspot.active {
            parts.push(self.chip_row("Connected devices"));
            if self.hotspot.clients.is_empty() {
                parts.push(
                    island(&self.look).child(self.row(
                        "hotspot-no-clients",
                        Some(Icon::Info),
                        "No devices connected",
                        Some("Devices joining your hotspot will appear here".into()),
                        (true, true),
                    )),
                );
            } else {
                let clients = self.hotspot.clients.clone();
                parts.push(self.rows_island(clients.into_iter(), 0., |client, ends| {
                    let title = if client.name.is_empty() || client.name == "*" {
                        client.mac.clone()
                    } else {
                        client.name
                    };
                    let detail = if client.ip.is_empty() {
                        client.mac.clone()
                    } else {
                        format!("{} · {}", client.ip, client.mac)
                    };
                    self.row(
                        SharedString::from(format!("hotspot-client-{}", client.mac)),
                        Some(Icon::Wifi),
                        title,
                        Some(detail.into()),
                        ends,
                    )
                }));
            }
        }

        parts.push(self.buttons([self.button(
            "hotspot-refresh",
            "Refresh",
            Fill::Control,
            live,
            cx,
            |this, _, cx| this.refresh_hotspot(cx),
        )]));

        parts
    }
}

fn psk_cache_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config/denial/hotspot.psk"))
}

fn load_cached_password() -> Option<String> {
    let path = psk_cache_path()?;
    let text = fs::read_to_string(path).ok()?;
    let pw = text.trim().to_owned();
    if pw.len() >= 8 && pw.len() <= 63 {
        Some(pw)
    } else {
        None
    }
}

fn save_cached_password(password: &str) {
    let Some(path) = psk_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::write(&path, format!("{password}\n")).is_ok() {
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
}

fn default_password() -> String {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(12345678, |d| d.as_nanos() as u64);
    const CHARS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut x = seed ^ 0x9e37_79b9_7f4a_7c15;
    let mut out = String::with_capacity(10);
    for _ in 0..10 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        out.push(CHARS[((x >> 32) as usize) % CHARS.len()] as char);
    }
    out
}

fn nmcli(args: &[&str]) -> Result<String, String> {
    let out = Command::new("nmcli")
        .args(args)
        .output()
        .map_err(|err| format!("nmcli failed to start: {err}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        Err(if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("nmcli exited with {}", out.status)
        })
    }
}

fn hotspot_exists() -> bool {
    nmcli(&["-g", "connection.id", "connection", "show", CONN_NAME]).is_ok()
}

fn read_snapshot(fallback_ssid: &str, fallback_pw: &str) -> Result<Snapshot, String> {
    let active_out = nmcli(&["-t", "-f", "NAME,STATE", "connection", "show", "--active"])?;
    let active = active_out.lines().any(|line| {
        let Some((name, state)) = line.rsplit_once(':') else {
            return false;
        };
        name == CONN_NAME && (state == "activated" || state == "activating")
    });

    let mut ssid = fallback_ssid.to_owned();
    let mut password = fallback_pw.to_owned();
    let mut band_5ghz = false;

    if let Ok(val) = nmcli(&["-g", "802-11-wireless.ssid", "connection", "show", CONN_NAME]) {
        let t = val.trim();
        if !t.is_empty() {
            ssid = t.to_owned();
        }
    }
    if let Ok(val) = nmcli(&[
        "-s",
        "-g",
        "802-11-wireless-security.psk",
        "connection",
        "show",
        CONN_NAME,
    ]) {
        let t = val.trim();
        if !t.is_empty() {
            password = t.to_owned();
            save_cached_password(&password);
        } else if let Some(cached) = load_cached_password() {
            password = cached;
        }
    } else if let Some(cached) = load_cached_password() {
        password = cached;
    }
    if let Ok(val) = nmcli(&["-g", "802-11-wireless.band", "connection", "show", CONN_NAME]) {
        band_5ghz = val.trim() == "a";
    }

    let clients = if active {
        read_clients()
    } else {
        Vec::new()
    };

    Ok(Snapshot {
        active,
        ssid,
        password,
        band_5ghz,
        clients,
    })
}

fn ensure_profile(
    ssid: &str,
    password: &str,
    _band_5ghz: bool,
    update_psk: bool,
) -> Result<(), String> {
    if !hotspot_exists() {
        save_cached_password(password);
        nmcli(&[
            "connection",
            "add",
            "type",
            "wifi",
            "ifname",
            "wlan0",
            "con-name",
            CONN_NAME,
            "autoconnect",
            "no",
            "ssid",
            ssid,
            "802-11-wireless.mode",
            "ap",
            "802-11-wireless.band",
            "bg",
            "802-11-wireless.channel",
            CHANNEL_24,
            "ipv4.method",
            "shared",
            "ipv6.method",
            "disabled",
            "wifi-sec.key-mgmt",
            "wpa-psk",
            "wifi-sec.proto",
            "rsn",
            "wifi-sec.pairwise",
            "ccmp",
            "wifi-sec.group",
            "ccmp",
            "wifi-sec.pmf",
            "1",
            "wifi-sec.psk",
            password,
        ])?;
    } else {
        let mut args = vec![
            "connection",
            "modify",
            CONN_NAME,
            "802-11-wireless.ssid",
            ssid,
            "802-11-wireless.mode",
            "ap",
            "802-11-wireless.band",
            "bg",
            "802-11-wireless.channel",
            CHANNEL_24,
            "ipv4.method",
            "shared",
            "ipv6.method",
            "disabled",
            "connection.autoconnect",
            "no",
            "wifi-sec.key-mgmt",
            "wpa-psk",
            "wifi-sec.proto",
            "rsn",
            "wifi-sec.pairwise",
            "ccmp",
            "wifi-sec.group",
            "ccmp",
            "wifi-sec.pmf",
            "1",
        ];
        if update_psk {
            save_cached_password(password);
            args.push("wifi-sec.psk");
            args.push(password);
        }
        nmcli(&args)?;
    }
    Ok(())
}

fn save_config(
    ssid: &str,
    password: &str,
    band_5ghz: bool,
    update_psk: bool,
    restart: bool,
) -> Result<(), String> {
    ensure_profile(ssid, password, band_5ghz, update_psk)?;
    if restart {
        let _ = nmcli(&["connection", "down", CONN_NAME]);
        nmcli(&["connection", "up", CONN_NAME])?;
    }
    Ok(())
}

fn start_hotspot(ssid: &str, password: &str, band_5ghz: bool) -> Result<(), String> {
    ensure_profile(ssid, password, band_5ghz, false)?;
    nmcli(&["connection", "up", CONN_NAME])?;
    Ok(())
}

fn stop_hotspot() -> Result<(), String> {
    nmcli(&["connection", "down", CONN_NAME])?;
    Ok(())
}

fn read_clients() -> Vec<HotspotClient> {
    let mut leases: HashMap<String, (String, String)> = HashMap::new();
    if let Ok(text) = fs::read_to_string("/var/lib/NetworkManager/dnsmasq-wlan0.leases") {
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 {
                let mac = parts[1].to_ascii_lowercase();
                let ip = parts[2].to_owned();
                let name = parts[3].to_owned();
                leases.insert(mac, (ip, name));
            }
        }
    }

    let mut clients = Vec::new();
    if let Ok(out) = Command::new("iw").args(["dev", "wlan0", "station", "dump"]).output() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("Station ") {
                if let Some(mac) = rest.split_whitespace().next() {
                    let key = mac.to_ascii_lowercase();
                    let (ip, name) = leases.remove(&key).unwrap_or_default();
                    clients.push(HotspotClient {
                        mac: key,
                        ip,
                        name,
                    });
                }
            }
        }
    }

    // Fallback to lease entries if `iw` returned nothing (e.g. permission)
    if clients.is_empty() {
        for (mac, (ip, name)) in leases {
            clients.push(HotspotClient { mac, ip, name });
        }
    }
    clients
}
