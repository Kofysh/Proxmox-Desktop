use std::{sync::{Arc, atomic::{AtomicBool, AtomicU8, Ordering}}, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use eframe::egui;
use url::Url;
use wry::{NewWindowResponse, WebView, WebViewBuilder};

const MAX_TICKET_LENGTH: usize = 8192;

fn valid_console_url(input: &str) -> Option<Url> {
    let url = Url::parse(input).ok()?;
    if url.scheme() != "https" || url.host().is_none() || !url.username().is_empty()
        || url.password().is_some() || url.path() != "/" || url.fragment().is_some() {
        return None;
    }
    let params: Vec<_> = url.query_pairs().collect();
    let get = |key| params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_ref());
    if get("node")?.is_empty() { return None; }
    match (get("console"), get("novnc"), get("xtermjs"), params.len()) {
        (Some("shell"), None, Some("1"), 3) => Some(url),
        (Some("kvm"), Some("1"), None, 4) | (Some("lxc"), None, Some("1"), 4)
            if get("vmid")?.parse::<u64>().is_ok() => Some(url),
        _ => None,
    }
}

fn navigation_allowed(target: &Url, candidate: &str) -> bool {
    candidate == "about:blank" || valid_console_url(candidate).as_ref() == Some(target)
}

#[cfg(any(windows, test))]
fn tls_origin_matches(target: &Url, candidate: &str) -> bool {
    Url::parse(candidate).is_ok_and(|url| {
        matches!(url.scheme(), "https" | "wss") && url.host() == target.host()
            && url.port_or_known_default() == target.port_or_known_default()
            && url.username().is_empty() && url.password().is_none()
    })
}

pub struct Request {
    url: Url,
    ticket: String,
    certificate: Option<Vec<u8>>,
}

impl Request {
    pub fn new(url: Url, ticket: String, certificate: Option<Vec<u8>>) -> Option<Self> {
        valid_console_url(url.as_str())?;
        if ticket.len() > MAX_TICKET_LENGTH || (!ticket.is_empty()
            && (!ticket.starts_with("PVE:") || ticket.starts_with("PVE:!tfa!")
                || ticket.bytes().any(|b| !b.is_ascii_graphic() || matches!(b, b';' | b',')))) {
            return None;
        }
        Some(Self { url, ticket, certificate })
    }

    fn caption(&self) -> String {
        let params: std::collections::HashMap<_, _> = self.url.query_pairs().collect();
        let kind = match params["console"].as_ref() { "kvm" => "VM", "lxc" => "LXC", _ => "Shell" };
        match params.get("vmid") {
            Some(id) => format!("{} · {kind} {id}", params["node"]),
            None => format!("{} · {kind}", params["node"]),
        }
    }
}

#[cfg(target_os = "linux")]
pub fn pump() {
    if gtk::is_initialized_main_thread() {
        for _ in 0..64 {
            if !gtk::events_pending() { break; }
            gtk::main_iteration_do(false);
        }
    }
}
#[cfg(not(target_os = "linux"))]
pub fn pump() {}

#[cfg(target_os = "linux")]
fn init_platform() -> Result<(), String> {
    if gtk::is_initialized_main_thread() { return Ok(()); }
    if std::env::var_os("DISPLAY").is_none() {
        return Err(crate::tr("Integrated consoles require X11 or XWayland on Linux.").into());
    }
    gtk::gdk::set_allowed_backends("x11");
    gtk::init().map_err(|error| error.to_string())
}
#[cfg(not(target_os = "linux"))]
fn init_platform() -> Result<(), String> { Ok(()) }

#[cfg(target_os = "linux")]
fn install_certificate(view: &WebView, request: &Request) -> Result<(), String> {
    use webkit2gtk::{WebContextExt, WebViewExt};
    use wry::WebViewExtUnix;
    if let Some(der) = &request.certificate {
        let encoded = STANDARD.encode(der);
        let lines = encoded.as_bytes().chunks(64).map(|line| std::str::from_utf8(line).expect("base64 ASCII")).collect::<Vec<_>>().join("\n");
        let pem = format!("-----BEGIN CERTIFICATE-----\n{lines}\n-----END CERTIFICATE-----\n");
        let certificate = gio::TlsCertificate::from_pem(&pem).map_err(|e| e.to_string())?;
        let context = view.webview().context().ok_or("Missing private WebKit context")?;
        let host = request.url.host_str().ok_or("Invalid host")?.trim_matches(['[', ']']);
        context.allow_tls_certificate_for_host(&certificate, host);
    }
    Ok(())
}

#[cfg(windows)]
fn install_certificate(view: &WebView, request: &Request) -> Result<(), String> {
    use webview2_com::{ServerCertificateErrorDetectedEventHandler, take_pwstr};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW,
        COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL, ICoreWebView2_14,
    };
    use windows_core::{Interface, PWSTR};
    use wry::WebViewExtWindows;
    let Some(expected) = request.certificate.clone() else { return Ok(()); };
    let origin = request.url.clone();
    let native: ICoreWebView2_14 = view.webview().cast().map_err(|e| e.to_string())?;
    let callback = ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()); };
        let mut uri = PWSTR::null();
        unsafe { args.RequestUri(&mut uri)?; }
        let same_origin = tls_origin_matches(&origin, &take_pwstr(uri));
        let actual = unsafe { args.ServerCertificate() }.and_then(|cert| {
            let mut pem = PWSTR::null();
            unsafe { cert.ToPemEncoding(&mut pem)?; }
            Ok(take_pwstr(pem))
        }).ok().and_then(|pem| {
            let base64: String = pem.lines().filter(|line| !line.starts_with("-----"))
                .flat_map(|line| line.chars().filter(|c| !c.is_whitespace())).collect();
            STANDARD.decode(base64).ok()
        });
        let action = if same_origin && actual.as_deref() == Some(expected.as_slice()) {
            COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW
        } else {
            COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL
        };
        unsafe { args.SetAction(action) }
    }));
    let mut token = 0;
    unsafe { native.add_ServerCertificateErrorDetected(&callback, &mut token) }
        .map_err(|error| error.to_string())
}

fn create(frame: &eframe::Frame, request: &Request, bounds: wry::Rect, activity: Arc<AtomicBool>, state: Arc<AtomicU8>) -> Result<WebView, String> {
    init_platform()?;
    let target = request.url.clone();
    let view = WebViewBuilder::new()
        .with_incognito(true)
        .with_visible(true)
        .with_bounds(bounds)
        .with_background_color((16, 20, 27, 255))
        .with_initialization_script(r#"
            (() => {
                if (window !== window.top) return;
                const report = state => window.ipc?.postMessage(state);
                // Only report connection lifecycle, never remote terminal content or credentials.
                const Socket = window.WebSocket;
                if (Socket) {
                    window.WebSocket = class extends Socket {
                        constructor(...args) {
                            super(...args);
                            this.addEventListener("open", () => report("console-connected"));
                            this.addEventListener("error", () => report("console-socket-error"));
                            this.addEventListener("close", () => report("console-disconnected"));
                        }
                    };
                }
                window.addEventListener("DOMContentLoaded", () => report("console-loaded"), {once: true});
                window.addEventListener("error", (e) => {
                    if (e instanceof ErrorEvent) report("console-page-error");
                });
                let last = 0;
                const activity = () => {
                    const now = Date.now();
                    if (now - last > 1000) { last = now; window.ipc?.postMessage("console-activity"); }
                };
                for (const event of ["pointerdown", "keydown", "wheel"]) window.addEventListener(event, activity, {capture: true, passive: true});
            })();
        "#)
        .with_ipc_handler(move |message| {
            match message.body().as_str() {
                "console-activity" => activity.store(true, Ordering::Relaxed),
                "console-loaded" => { let _ = state.compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed); },
                "console-connected" => state.store(2, Ordering::Relaxed),
                "console-socket-error" | "console-disconnected" => state.store(3, Ordering::Relaxed),
                "console-page-error" => { let _ = state.compare_exchange(0, 4, Ordering::Relaxed, Ordering::Relaxed); let _ = state.compare_exchange(1, 4, Ordering::Relaxed, Ordering::Relaxed); },
                _ => {}
            }
        })
        .with_navigation_handler(move |candidate| navigation_allowed(&target, &candidate))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .build_as_child(frame).map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{SettingsExt, WebViewExt, HardwareAccelerationPolicy};
        use wry::WebViewExtUnix;
        if let Some(settings) = view.webview().settings() {
            settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        }
    }
    install_certificate(&view, request)?;
    if !request.ticket.is_empty() {
        let cookie = wry::cookie::Cookie::build(("PVEAuthCookie", request.ticket.clone()))
            .domain(request.url.host_str().ok_or("Invalid host")?.trim_matches(['[', ']']).to_owned())
            .path("/").secure(true).http_only(false)
            .same_site(wry::cookie::SameSite::Lax).build();
        view.set_cookie(&cookie).map_err(|e| e.to_string())?;
    }
    view.load_url(request.url.as_str()).map_err(|e| e.to_string())?;
    Ok(view)
}

struct Viewer {
    request: Request,
    webview: Option<WebView>,
    error: Option<String>,
    bounds: Option<[i32; 4]>,
    visible: bool,
    activity: Arc<AtomicBool>,
    state: Arc<AtomicU8>,
    started: Option<std::time::Instant>,
}

impl Viewer {
    fn hide(&mut self) {
        if self.visible {
            if let Some(view) = &self.webview {
                let _ = view.set_visible(false);
                let _ = view.focus_parent();
            }
            self.visible = false;
        }
    }

    fn reset(&mut self) {
        self.hide();
        self.webview = None;
        self.error = None;
        self.bounds = None;
        self.state = Arc::new(AtomicU8::new(0));
        self.started = None;
    }

    fn render(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let state = self.state.load(Ordering::Relaxed);
        let slow = self.started.is_some_and(|t| t.elapsed() > Duration::from_secs(12));
        ui.horizontal_wrapped(|ui| {
            let (label, color) = match state {
                2 => ("Console connected", egui::Color32::from_rgb(125,190,145)),
                3 => ("Console disconnected", egui::Color32::from_rgb(230,172,103)),
                4 => ("Console page error", egui::Color32::from_rgb(230,172,103)),
                1 if slow => ("Waiting for console connection", egui::Color32::from_rgb(230,172,103)),
                0 if slow => ("Console page did not load", egui::Color32::from_rgb(230,172,103)),
                _ => ("Connecting console…", ui.visuals().weak_text_color()),
            };
            ui.colored_label(color, crate::tr(label));
            if ui.button(crate::tr("Reload console")).clicked() { self.reset(); }
        });
        if let Some(error) = &self.error {
            ui.label(egui::RichText::new(crate::tr("Unable to display console")).strong());
            ui.label(error);
            if ui.button(crate::tr("Retry")).clicked() { self.reset(); }
            return;
        }
        let (rect, _) = ui.allocate_exact_size(ui.available_size().max(egui::vec2(1.0, 1.0)), egui::Sense::hover());
        let ppp = ui.ctx().pixels_per_point();
        let geometry = [
            (rect.min.x * ppp).round() as i32, (rect.min.y * ppp).round() as i32,
            (rect.width() * ppp).round().max(1.0) as i32, (rect.height() * ppp).round().max(1.0) as i32,
        ];
        let bounds = wry::Rect {
            position: wry::dpi::PhysicalPosition::new(geometry[0], geometry[1]).into(),
            size: wry::dpi::PhysicalSize::new(geometry[2] as u32, geometry[3] as u32).into(),
        };
        if self.webview.is_none() {
            self.started = Some(std::time::Instant::now());
            match create(frame, &self.request, bounds, self.activity.clone(), self.state.clone()) {
                Ok(view) => self.webview = Some(view),
                Err(error) => { self.error = Some(error); ui.ctx().request_repaint(); return; }
            }
        }
        if let Some(view) = &self.webview {
            if self.bounds != Some(geometry) {
                if let Err(error) = view.set_bounds(bounds) {
                    self.error = Some(error.to_string());
                    self.hide();
                    ui.ctx().request_repaint();
                    return;
                }
                self.bounds = Some(geometry);
            }
            if !self.visible {
                if let Err(error) = view.set_visible(true) {
                    self.error = Some(error.to_string());
                    ui.ctx().request_repaint();
                    return;
                }
                self.visible = true;
                let _ = view.focus();
            }
        }
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
}

#[derive(Default)]
pub struct Deck {
    viewers: Vec<Viewer>,
    active: Option<usize>,
}

impl Deck {
    pub fn clear(&mut self) { self.viewers.clear(); self.active = None; }

    pub fn leave(&mut self) {
        if let Some(index) = self.active.take() {
            if let Some(viewer) = self.viewers.get_mut(index) { viewer.hide(); }
        }
    }

    pub fn open(&mut self, request: Request) {
        self.leave();
        if let Some(index) = self.viewers.iter().position(|v| v.request.url == request.url) {
            let viewer = &mut self.viewers[index];
            if viewer.error.is_some() || viewer.request.certificate != request.certificate || viewer.request.ticket != request.ticket || viewer.state.load(Ordering::Relaxed) >= 3 {
                viewer.reset();
                viewer.request = request;
            }
            self.active = Some(index);
        } else {
            self.viewers.push(Viewer { request, webview: None, error: None, bounds: None, visible: false, activity: Arc::new(AtomicBool::new(false)), state: Arc::new(AtomicU8::new(0)), started: None });
            self.active = Some(self.viewers.len() - 1);
        }
    }

    pub fn is_active(&self) -> bool { self.active.is_some() }

    pub fn take_activity(&self) -> bool {
        self.active.and_then(|i| self.viewers.get(i)).is_some_and(|viewer| viewer.activity.swap(false, Ordering::Relaxed))
    }

    pub fn show(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) -> bool {
        if self.viewers.is_empty() { return false; }
        ui.ctx().request_repaint_after(Duration::from_millis(33));
        let mut choose = None;
        let mut close = None;
        let mut back = false;
        ui.horizontal(|ui| {
            if self.active.is_some() && ui.button(crate::tr("Back to workspace")).clicked() { back = true; }
            ui.label(egui::RichText::new(crate::tr("Consoles")).strong());
        });
        egui::ScrollArea::horizontal().id_salt("console_tabs").auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (index, viewer) in self.viewers.iter().enumerate() {
                    ui.push_id(index, |ui| {
                        if ui.selectable_label(self.active == Some(index), viewer.request.caption()).clicked() { choose = Some(index); }
                        if ui.small_button("×").on_hover_text(crate::tr("Close")).clicked() { close = Some(index); }
                    });
                }
            });
        });
        if back { self.leave(); }
        if let Some(index) = choose {
            if self.active != Some(index) { self.leave(); self.active = Some(index); }
        }
        if let Some(index) = close {
            let was_active = self.active == Some(index);
            if was_active { self.leave(); }
            self.viewers.remove(index);
            if let Some(active) = self.active { if active > index { self.active = Some(active - 1); } }
            if was_active && !self.viewers.is_empty() { self.active = Some(index.min(self.viewers.len() - 1)); }
        }
        ui.separator();
        if let Some(index) = self.active {
            if let Some(viewer) = self.viewers.get_mut(index) {
                viewer.render(ui, frame);
                return true;
            }
        }
        false
    }
}

#[cfg(feature = "console-fixture")]
pub fn fixture_request() -> Option<Request> {
    use std::io::Read;
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--console-fixture") { return None; }
    let url = valid_console_url(&args.next().expect("fixture URL")).expect("valid fixture URL");
    let pin = args.next().expect("fixture fingerprint");
    let certificate = pve::approved_certificate(&url.origin().ascii_serialization(), &pin).expect("fixture certificate");
    let mut ticket = String::new();
    std::io::stdin().take((MAX_TICKET_LENGTH + 1) as u64).read_to_string(&mut ticket).expect("fixture ticket");
    Some(Request::new(url, ticket, Some(certificate)).expect("fixture request"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricts_console_navigation_and_certificate_origin() {
        let url = Url::parse("https://pve:8006/?console=kvm&novnc=1&node=pve&vmid=100").unwrap();
        assert!(navigation_allowed(&url, url.as_str()));
        assert!(navigation_allowed(&url, "about:blank"));
        assert!(!navigation_allowed(&url, "https://pve:8006/"));
        assert!(!navigation_allowed(&url, "https://pve:8006/?console=kvm&novnc=1&node=pve&vmid=101"));
        assert!(!navigation_allowed(&url, "https://other:8006/?console=kvm&novnc=1&node=pve&vmid=100"));
        assert!(tls_origin_matches(&url, "wss://pve:8006/api2/json"));
        assert!(!tls_origin_matches(&url, "https://pve:443/"));
        assert!(!tls_origin_matches(&url, "https://other:8006/"));
        assert!(!tls_origin_matches(&url, "http://pve:8006/"));
        assert!(Request::new(url.clone(), "PVE:fixture".into(), None).is_some());
        assert!(Request::new(url, "PVE:bad;cookie".into(), None).is_none());
    }
    #[test]
    fn validates_console_targets() {
        for url in [
            "https://pve:8006/?console=shell&xtermjs=1&node=pve",
            "https://pve:8006/?console=lxc&xtermjs=1&vmid=100&node=pve",
        ] { assert!(valid_console_url(url).is_some()); }
        for url in [
            "http://pve:8006/?console=shell&xtermjs=1&node=pve",
            "https://pve:8006/?console=kvm&novnc=1&vmid=100&vmid=200",
            "https://pve:8006/?console=kvm&novnc=1&vmid=100&node=pve&token=secret",
        ] { assert!(valid_console_url(url).is_none()); }
    }
}
