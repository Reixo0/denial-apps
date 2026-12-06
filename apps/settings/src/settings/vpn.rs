//! The VPN page: saved NetworkManager VPN / WireGuard profiles, connecting
//! and disconnecting them, toggling auto-connect, removing profiles,
//! importing WireGuard `.conf` files, and scanning WireGuard QR codes via
//! braun (the phone's camera daemon).

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use braun::client::{self as braun_client, Session};
use braun::proto::{Reply, Request};
use denial_look_gpui::{Icon, color, dp, island, solid};
use gpui::{Context, Div, ObjectFit, RenderImage, SharedString, Task, Window, div, img, prelude::*, px};
use image::{Frame, RgbaImage};

use super::parts::{Fill, ROW_PAD};
use super::{Layer, Screen, Settings};
use crate::catalog;

#[derive(Clone, Debug)]
struct VpnProfile {
    name: String,
    uuid: String,
    kind: String,
    active: bool,
    device: String,
    autoconnect: bool,
}

#[derive(Clone, Debug)]
struct ConfFile {
    path: PathBuf,
    name: String,
    folder: String,
    modified: SystemTime,
}

enum QrEvent {
    Frame(Arc<RenderImage>),
    Found(String),
    NotWireGuard,
    Error(String),
}

struct QrScanner {
    stop: Arc<AtomicBool>,
    preview: Option<Arc<RenderImage>>,
    status: SharedString,
    _task: Task<()>,
}

impl Drop for QrScanner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct State {
    profiles: Vec<VpnProfile>,
    conf_files: Vec<ConfFile>,
    loaded: bool,
    busy: Option<String>,
    error: Option<String>,
    task: Option<Task<()>>,
    qr: Option<QrScanner>,
}

impl State {
    pub(super) fn new() -> Self {
        Self::default()
    }
}

impl Settings {
    pub(super) fn refresh_vpn(&mut self, cx: &mut Context<Self>) {
        self.vpn.task = Some(cx.spawn(async move |this, cx| {
            let (profiles, conf_files, error) = cx
                .background_executor()
                .spawn(async move {
                    let profiles = list_profiles();
                    let conf_files = find_conf_files();
                    match profiles {
                        Ok(list) => (list, conf_files, None),
                        Err(err) => (Vec::new(), conf_files, Some(err)),
                    }
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.vpn.profiles = profiles;
                view.vpn.conf_files = conf_files;
                view.vpn.loaded = true;
                view.vpn.busy = None;
                view.vpn.error = error;
                cx.notify();
            });
        }));
    }

    pub(super) fn start_vpn_qr(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_vpn_qr(window);
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let (tx, rx) = async_channel::bounded::<QrEvent>(2);
        std::thread::Builder::new()
            .name("vpn-qr-scan".into())
            .spawn(move || run_qr_camera(thread_stop, tx))
            .ok();

        let task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let mut done = false;
                let _ = this.update_in(cx, |view, window, cx| match event {
                    QrEvent::Frame(image) => {
                        if let Some(qr) = &mut view.vpn.qr {
                            if let Some(old) = qr.preview.replace(image) {
                                let _ = window.drop_image(old);
                            }
                            cx.notify();
                        } else {
                            let _ = window.drop_image(image);
                        }
                    }
                    QrEvent::NotWireGuard => {
                        if let Some(qr) = &mut view.vpn.qr {
                            qr.status = "QR code is not a WireGuard config".into();
                            cx.notify();
                        }
                    }
                    QrEvent::Error(err) => {
                        if let Some(qr) = &mut view.vpn.qr {
                            qr.status = err.into();
                            cx.notify();
                        }
                        done = true;
                    }
                    QrEvent::Found(config) => {
                        done = true;
                        view.stop_vpn_qr(window);
                        view.screen = catalog::page("vpn").map_or(Screen::Home, Screen::Page);
                        let existing: Vec<String> = view
                            .vpn
                            .profiles
                            .iter()
                            .map(|p| p.name.clone())
                            .collect();
                        view.vpn_action(
                            "qr-import".into(),
                            Some("WireGuard profile imported"),
                            cx,
                            move || import_wireguard_text(&config, &existing),
                        );
                    }
                });
                if done {
                    break;
                }
            }
        });

        self.vpn.qr = Some(QrScanner {
            stop,
            preview: None,
            status: "Point the camera at a WireGuard QR code".into(),
            _task: task,
        });
        cx.notify();
    }

    pub(super) fn stop_vpn_qr(&mut self, window: &mut Window) {
        if let Some(mut qr) = self.vpn.qr.take() {
            qr.stop.store(true, Ordering::Relaxed);
            if let Some(old) = qr.preview.take() {
                let _ = window.drop_image(old);
            }
        }
    }

    fn vpn_action(
        &mut self,
        busy_key: String,
        ok_note: Option<&'static str>,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        self.vpn.busy = Some(busy_key);
        self.vpn.error = None;
        cx.notify();
        self.vpn.task = Some(cx.spawn(async move |this, cx| {
            let (result, profiles, conf_files) = cx
                .background_executor()
                .spawn(async move {
                    let result = work();
                    let profiles = list_profiles();
                    let conf_files = find_conf_files();
                    (result, profiles, conf_files)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.vpn.busy = None;
                view.vpn.loaded = true;
                view.vpn.conf_files = conf_files;
                match profiles {
                    Ok(list) => view.vpn.profiles = list,
                    Err(err) => view.vpn.error = Some(err),
                }
                match result {
                    Ok(()) => {
                        if let Some(note) = ok_note {
                            view.note(note, cx);
                        }
                    }
                    Err(err) => view.vpn.error = Some(err),
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn vpn_summary(&self) -> Option<SharedString> {
        if !self.vpn.loaded {
            return None;
        }
        if let Some(active) = self.vpn.profiles.iter().find(|p| p.active) {
            return Some(format!("Connected · {}", active.name).into());
        }
        if self.vpn.profiles.is_empty() {
            return Some("None".into());
        }
        let count = self.vpn.profiles.len();
        Some(
            if count == 1 {
                "1 profile".into()
            } else {
                format!("{count} profiles").into()
            },
        )
    }

    pub(super) fn vpn_qr_screen(&self, _layer: Layer, _cx: &mut Context<Self>) -> Vec<Div> {
        let radius = px(self.look.group_radius());
        let (preview, status) = match &self.vpn.qr {
            Some(qr) => (qr.preview.clone(), qr.status.clone()),
            None => (None, "Starting camera…".into()),
        };

        let mut viewfinder = div()
            .relative()
            .w_full()
            .h(dp(420.))
            .rounded(radius)
            .overflow_hidden()
            .bg(solid(0x000000))
            .flex()
            .items_center()
            .justify_center();

        if let Some(frame) = preview {
            viewfinder = viewfinder.child(
                img(frame)
                    .size_full()
                    .rounded(radius)
                    .object_fit(ObjectFit::Cover),
            );
        } else {
            viewfinder = viewfinder.child(
                div()
                    .text_color(solid(0xBBBBBB))
                    .child("Opening camera…"),
            );
        }

        // Subtle centered QR framing box
        viewfinder = viewfinder.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(dp(220.))
                        .rounded(dp(20.))
                        .border_2()
                        .border_color(color(0xFFFFFF, 0.75)),
                ),
        );

        vec![island(&self.look).child(viewfinder), self.note_line(status)]
    }

    pub(super) fn vpn_page(&self, layer: Layer, cx: &mut Context<Self>) -> Vec<Div> {
        let live = layer.live() && self.vpn.busy.is_none();
        let mut parts = Vec::new();

        if let Some(err) = &self.vpn.error {
            parts.push(self.note_line(err.clone()));
        }

        if !self.vpn.loaded {
            parts.push(self.note_line("Checking VPN profiles…"));
            return parts;
        }

        if self.vpn.profiles.is_empty() {
            parts.push(self.missing(
                Icon::Shield,
                "No VPN profiles",
                "Scan a WireGuard QR code or import a .conf file below",
            ));
        } else {
            parts.push(self.chip_row("Profiles"));
            for profile in &self.vpn.profiles {
                let busy = self.vpn.busy.as_deref() == Some(profile.uuid.as_str());
                let kind_label = if profile.kind == "wireguard" {
                    "WireGuard"
                } else {
                    "VPN"
                };
                let mut detail = if busy {
                    if profile.active {
                        "Disconnecting…".to_owned()
                    } else {
                        "Connecting…".to_owned()
                    }
                } else if profile.active {
                    if profile.device.is_empty() {
                        format!("Connected · {kind_label}")
                    } else {
                        format!("Connected · {}", profile.device)
                    }
                } else {
                    kind_label.to_owned()
                };
                if profile.autoconnect {
                    detail.push_str(" · Auto-connect");
                }

                let uuid_toggle = profile.uuid.clone();
                let target_up = !profile.active;
                let header = self
                    .row(
                        SharedString::from(format!("vpn-{}", profile.uuid)),
                        Some(Icon::Shield),
                        profile.name.clone(),
                        Some(detail.into()),
                        (true, false),
                    )
                    .child(self.toggle(profile.active));
                let header = self.live(header, live, cx, move |this, _, cx| {
                    let uuid = uuid_toggle.clone();
                    let note = if target_up {
                        Some("VPN connected")
                    } else {
                        Some("VPN disconnected")
                    };
                    this.vpn_action(uuid.clone(), note, cx, move || {
                        set_active(&uuid, target_up)
                    });
                });

                let uuid_auto = profile.uuid.clone();
                let next_auto = !profile.autoconnect;
                let auto_btn = self.button(
                    SharedString::from(format!("vpn-auto-{}", profile.uuid)),
                    if profile.autoconnect {
                        "Auto-connect: On"
                    } else {
                        "Auto-connect: Off"
                    },
                    Fill::Control,
                    live,
                    cx,
                    move |this, _, cx| {
                        let uuid = uuid_auto.clone();
                        this.vpn_action(uuid.clone(), None, cx, move || {
                            set_autoconnect(&uuid, next_auto)
                        });
                    },
                );

                let uuid_del = profile.uuid.clone();
                let del_btn = self.button(
                    SharedString::from(format!("vpn-del-{}", profile.uuid)),
                    "Remove",
                    Fill::Danger,
                    live,
                    cx,
                    move |this, _, cx| {
                        let uuid = uuid_del.clone();
                        this.vpn_action(uuid.clone(), Some("VPN profile removed"), cx, move || {
                            delete_profile(&uuid)
                        });
                    },
                );

                let actions = div()
                    .px(dp(ROW_PAD))
                    .py(dp(12.))
                    .child(self.buttons([auto_btn, del_btn]));

                parts.push(
                    island(&self.look)
                        .child(header)
                        .child(self.separator(0.))
                        .child(actions),
                );
            }
        }

        parts.push(self.chip_row("Add WireGuard"));
        parts.push(self.buttons([
            self.button(
                "vpn-scan-qr",
                "Scan QR code",
                Fill::Accent,
                live,
                cx,
                |this, window, cx| this.open(Screen::VpnQr, window, cx),
            ),
            self.button(
                "vpn-refresh",
                "Refresh",
                Fill::Control,
                live,
                cx,
                |this, _, cx| this.refresh_vpn(cx),
            ),
        ]));

        if self.vpn.conf_files.is_empty() {
            parts.push(
                island(&self.look).child(
                    self.row(
                        "vpn-no-conf",
                        Some(Icon::Info),
                        "No .conf files found",
                        Some("Checked Downloads, Documents, Home, and ~/.config/wireguard".into()),
                        (true, true),
                    ),
                ),
            );
        } else {
            let files = self.vpn.conf_files.clone();
            parts.push(self.rows_island(files.into_iter(), 0., |file, ends| {
                let path_str = file.path.to_string_lossy().into_owned();
                let busy = self.vpn.busy.as_deref() == Some(path_str.as_str());
                let detail = if busy {
                    "Importing…".to_owned()
                } else {
                    format!("{} · Tap to import", file.folder)
                };
                let row = self
                    .row(
                        SharedString::from(format!("vpn-conf-{path_str}")),
                        Some(Icon::New),
                        file.name,
                        Some(detail.into()),
                        ends,
                    )
                    .child(self.chevron());
                let path = file.path;
                self.live(row, live, cx, move |this, _, cx| {
                    let path = path.clone();
                    let key = path.to_string_lossy().into_owned();
                    this.vpn_action(key, Some("WireGuard profile imported"), cx, move || {
                        import_wireguard(&path)
                    });
                })
            }));
        }

        parts
    }
}

fn run_qr_camera(stop: Arc<AtomicBool>, tx: async_channel::Sender<QrEvent>) {
    let mut session = match Session::connect() {
        Ok(s) => s,
        Err(err) => {
            let _ = tx.send_blocking(QrEvent::Error(format!("Camera service: {err}")));
            return;
        }
    };
    let cameras = match braun_client::cameras() {
        Ok(c) => c,
        Err(err) => {
            let _ = tx.send_blocking(QrEvent::Error(format!("Camera list: {err}")));
            return;
        }
    };
    let camera = cameras
        .iter()
        .find(|c| c.facing != "front" && c.role == "main")
        .or_else(|| cameras.iter().find(|c| c.facing != "front" && c.role != "auxiliary"))
        .or_else(|| cameras.first());
    let Some(camera) = camera else {
        let _ = tx.send_blocking(QrEvent::Error("No camera found".into()));
        return;
    };
    if let Err(err) = session.send(&Request::Open(camera.id.clone()), &[]) {
        let _ = tx.send_blocking(QrEvent::Error(format!("Opening camera: {err}")));
        return;
    }

    let mut last_scan = Instant::now() - Duration::from_secs(1);
    let mut last_focus = Instant::now();
    let mut has_lens = false;
    while !stop.load(Ordering::Relaxed) && !tx.is_closed() {
        let mut pfd = libc::pollfd {
            fd: session.fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = unsafe { libc::poll(&mut pfd, 1, 100) };
        if ready <= 0 {
            continue;
        }
        loop {
            let reply = match session.next(false) {
                Ok(Some(r)) => r,
                Ok(None) => break,
                Err(err) => {
                    let _ = tx.send_blocking(QrEvent::Error(format!("Camera stream: {err}")));
                    let _ = session.send(&Request::Close, &[]);
                    return;
                }
            };
            match reply {
                Reply::Opened { lens, .. } => {
                    has_lens = lens;
                    if has_lens {
                        let _ = session.send(&Request::Focus(0.5, 0.5), &[]);
                        last_focus = Instant::now();
                    }
                }
                Reply::Frame {
                    slot,
                    width,
                    height,
                    ..
                } => {
                    let pixels = session.frame(slot, width, height).map(<[u8]>::to_vec);
                    let _ = session.send(&Request::Release(slot), &[]);
                    let Some(pixels) = pixels else { continue };

                    if has_lens && last_focus.elapsed() >= Duration::from_secs(2) {
                        last_focus = Instant::now();
                        let _ = session.send(&Request::Focus(0.5, 0.5), &[]);
                    }

                    if last_scan.elapsed() >= Duration::from_millis(200) {
                        last_scan = Instant::now();
                        if let Some(decoded) =
                            scan_qr_rgba(&pixels, width as usize, height as usize)
                        {
                            if is_wireguard_config(&decoded) {
                                let _ = session.send(&Request::Close, &[]);
                                let _ = tx.send_blocking(QrEvent::Found(decoded));
                                return;
                            } else {
                                let _ = tx.try_send(QrEvent::NotWireGuard);
                            }
                        }
                    }

                    if let Some(image) = RgbaImage::from_raw(width, height, pixels) {
                        let _ = tx.try_send(QrEvent::Frame(Arc::new(RenderImage::new([
                            Frame::new(image),
                        ]))));
                    }
                }
                Reply::Failed(_, err) => {
                    let _ = tx.send_blocking(QrEvent::Error(err));
                    let _ = session.send(&Request::Close, &[]);
                    return;
                }
                _ => {}
            }
        }
    }
    let _ = session.send(&Request::Close, &[]);
}

fn scan_qr_rgba(pixels: &[u8], width: usize, height: usize) -> Option<String> {
    if width == 0 || height == 0 || pixels.len() < width * height * 4 {
        return None;
    }
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
        let idx = (y * width + x) * 4;
        // Fast luminance from RGBA/BGRA (green channel dominates luma; good for QR contrast)
        let r = pixels[idx] as u32;
        let g = pixels[idx + 1] as u32;
        let b = pixels[idx + 2] as u32;
        ((r * 77 + g * 150 + b * 29) >> 8) as u8
    });
    for grid in img.detect_grids() {
        if let Ok((_, content)) = grid.decode() {
            if !content.is_empty() {
                return Some(content);
            }
        }
    }
    None
}

fn is_wireguard_config(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("[interface]") && lower.contains("[peer]")
}

fn import_wireguard_text(config: &str, existing: &[String]) -> Result<(), String> {
    let base = derive_profile_name(config);
    let mut name = base.clone();
    let mut suffix = 2u32;
    while existing.iter().any(|e| e == &name) {
        name = format!("{base}-{suffix}");
        suffix += 1;
    }
    let tmp = PathBuf::from(format!("/tmp/{name}.conf"));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(config.as_bytes())?;
        if !config.ends_with('\n') {
            f.write_all(b"\n")?;
        }
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Could not stage WireGuard config: {err}"));
    }
    let res = import_wireguard(&tmp);
    let _ = fs::remove_file(&tmp);
    res
}

fn derive_profile_name(config: &str) -> String {
    for line in config.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Endpoint").or_else(|| trimmed.strip_prefix("endpoint")) {
            if let Some((_, val)) = rest.split_once('=') {
                let host = val.trim();
                let host = host.strip_prefix('[').unwrap_or(host);
                let host = host.split(':').next().unwrap_or(host).trim();
                let clean: String = host
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                    .collect();
                let clean = clean.trim_matches('-');
                if !clean.is_empty() {
                    let short: String = clean.chars().take(12).collect();
                    return format!("wg-{short}");
                }
            }
        }
    }
    "wg-qr".to_owned()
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

fn list_profiles() -> Result<Vec<VpnProfile>, String> {
    let stdout = nmcli(&[
        "-t",
        "-f",
        "UUID,TYPE,STATE,AUTOCONNECT,DEVICE,NAME",
        "connection",
        "show",
    ])?;
    let mut profiles = Vec::new();
    for line in stdout.lines() {
        let mut parts = line.splitn(6, ':');
        let Some(uuid) = parts.next() else { continue };
        let Some(kind) = parts.next() else { continue };
        let Some(state) = parts.next() else { continue };
        let Some(auto) = parts.next() else { continue };
        let Some(device) = parts.next() else { continue };
        let Some(name) = parts.next() else { continue };
        if kind != "wireguard" && kind != "vpn" {
            continue;
        }
        profiles.push(VpnProfile {
            name: name.replace("\\:", ":"),
            uuid: uuid.to_owned(),
            kind: kind.to_owned(),
            active: state == "activated" || state == "activating",
            device: if device == "--" {
                String::new()
            } else {
                device.to_owned()
            },
            autoconnect: auto == "yes",
        });
    }
    profiles.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| a.name.cmp(&b.name)));
    Ok(profiles)
}

fn set_active(uuid: &str, up: bool) -> Result<(), String> {
    let verb = if up { "up" } else { "down" };
    nmcli(&["connection", verb, "uuid", uuid]).map(|_| ())
}

fn set_autoconnect(uuid: &str, on: bool) -> Result<(), String> {
    let val = if on { "yes" } else { "no" };
    nmcli(&["connection", "modify", "uuid", uuid, "connection.autoconnect", val]).map(|_| ())
}

fn delete_profile(uuid: &str) -> Result<(), String> {
    nmcli(&["connection", "delete", "uuid", uuid]).map(|_| ())
}

fn import_wireguard(path: &Path) -> Result<(), String> {
    let path_str = path.to_string_lossy();
    nmcli(&["connection", "import", "type", "wireguard", "file", &path_str]).map(|_| ())
}

fn find_conf_files() -> Vec<ConfFile> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let dirs = [
        ("Downloads", home.join("Downloads")),
        ("Documents", home.join("Documents")),
        ("WireGuard", home.join(".config/wireguard")),
        ("Home", home),
    ];
    let mut seen = BTreeSet::new();
    let mut files = Vec::new();
    for (label, dir) in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_conf = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("conf"));
            if !is_conf || !seen.insert(path.clone()) {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            files.push(ConfFile {
                path,
                name,
                folder: label.to_owned(),
                modified,
            });
        }
    }
    files.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
    files.truncate(20);
    files
}
