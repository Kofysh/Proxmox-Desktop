#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod backend;
mod admin;
mod tray;
mod management;
mod preferences;
mod language;
use language::tr;
#[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
mod console_window;
mod machine_query;
mod view;

use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use backend::{Credentials, GuestKey, Membership, Power, Response, SecondFactor, Session, Snapshot};
use eframe::egui;
use machine_query::Sort;

pub(crate) fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!(
        "../../installer/linux/icons/hicolor/256x256/apps/io.github.Kofysh.ProxmoxDesktop.png"
    )).expect("bundled application icon")
}

fn main() -> eframe::Result {
    #[cfg(all(feature = "console-fixture", any(windows, target_os = "linux")))]
    let mut fixture = console_window::fixture_request();
    let standalone_demo = std::env::args().any(|arg| arg == "--demo-standalone");
    let demo = standalone_demo || std::env::args().any(|arg| arg == "--demo");
    let icon = app_icon();
    eframe::run_native(
        "Proxmox Desktop",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(icon)
                .with_app_id("io.github.Kofysh.ProxmoxDesktop")
                .with_inner_size([1100.0, 730.0])
                .with_min_inner_size([420.0, 480.0]),
            renderer: eframe::Renderer::Glow,
            #[cfg(all(feature = "embedded-console", target_os = "linux"))]
            event_loop_builder: Some(Box::new(|builder| {
                use winit::platform::x11::EventLoopBuilderExtX11;
                if std::env::var_os("DISPLAY").is_some() { builder.with_x11(); }
            })),
            ..Default::default()
        },
        Box::new(move |cc| {
            view::theme(&cc.egui_ctx);
            let mut app = Desktop::default();
            #[cfg(all(feature = "console-fixture", any(windows, target_os = "linux")))]
            if let Some(request) = fixture.take() {
                app.enter_demo(true);
                app.consoles.open(request);
                return Ok(Box::new(app));
            }
            if demo {
                app.enter_demo(standalone_demo);
                if std::env::args().any(|a| a == "--cluster") && !standalone_demo { app.page = Page::Cluster; }
                if std::env::args().any(|a| a == "--administration") { app.page = Page::Administration; }
                if std::env::args().any(|a| a == "--create-vm") {
                    app.page=Page::Administration;
                    app.admin.demo_wizard();
                }
                if std::env::args().any(|a| a == "--hosts") { app.page = Page::Hosts; }
                if std::env::args().any(|a| a == "--settings") { app.settings_open = true; }
            } else {
                app.startup(&cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
}

#[derive(Default, PartialEq, Copy, Clone)]
enum Page {
    #[default]
    Inventory,
    Administration,
    Hosts,
    Cluster,
    Activity,
}

#[derive(Copy, Clone)]
enum Auxiliary {
    Settings,
    Search,
    Overview,
    GuestOperations,
    BackupServer,
}

#[derive(Default, PartialEq, Copy, Clone)]
enum Status {
    #[default]
    Any,
    Running,
    Stopped,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Any => crate::language::tr("Any status"),
            Self::Running => crate::language::tr("Running"),
            Self::Stopped => crate::language::tr("Stopped"),
        }
    }
}

struct Notice {
    message: &'static str,
    error: bool,
}

const INVENTORY_INTERVAL: Duration = Duration::from_secs(15);
const TASK_INTERVAL: Duration = Duration::from_secs(5);
const TASK_BATCH: usize = 4;
const MAX_INVENTORY_AGE: Duration = Duration::from_secs(45);

#[derive(Clone, Copy)]
enum KeyringAction {
    Load,
    Save,
    Forget,
}

#[derive(Clone, Copy)]
enum WorkKind {
    Connect,
    Inventory { automatic: bool },
    Tasks { automatic: bool },
    Power,
    Console,
    Credential,
    Admin,
}

impl WorkKind {
    fn automatic(self) -> bool {
        matches!(
            self,
            Self::Inventory { automatic: true } | Self::Tasks { automatic: true }
        )
    }
}

struct Work {
    kind: WorkKind,
    label: &'static str,
    receiver: mpsc::Receiver<Response>,
}

#[derive(serde::Serialize,serde::Deserialize)]
struct Activity {
    operation: Option<String>,
    action: Confirmation,
    upid: String,
    status: String,
    exit_status: Option<String>,
    refresh_failed: bool,
}

impl Activity {
    fn pending(&self) -> bool {
        !self.status.eq_ignore_ascii_case("stopped") || self.exit_status.is_none()
    }
}

#[derive(serde::Serialize,serde::Deserialize)]
struct Confirmation {
    key: GuestKey,
    title: String,
    node: String,
    power: Power,
}

#[derive(Default)]
struct Desktop {
    base: String,
    identity: String,
    secret: String,
    token_auth: bool,
    second_factor: Option<SecondFactor>,
    certificate_review: Option<Box<backend::CertificateReview>>,
    certificate_verified: bool,
    otp: String,
    session: Option<Session>,
    demo: bool,
    inventory: Option<Snapshot>,
    work: Option<Work>,
    notice: Option<Notice>,
    page: Page,
    search: String,
    kind: Option<backend::Kind>,
    status: Status,
    sort: Sort,
    selected: Option<GuestKey>,
    confirmation: Option<Confirmation>,
    focus_confirmation: bool,
    submitting: Option<Confirmation>,
    activity: Vec<Activity>,
    live_paused: bool,
    last_inventory: Option<Instant>,
    inventory_invalidated: bool,
    inventory_error: Option<&'static str>,
    next_inventory: Option<Instant>,
    next_tasks: Option<Instant>,
    task_cursor: usize,
    #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
    consoles: console_window::Deck,
    management: management::Management,
    admin: admin::Administration,
    transfer: Option<pve::Transfer>,
    tray: Option<tray::Tray>,
    settings_open: bool,
    pbs_open: bool,
    pbs: admin::pbs::BackupServer,
    finder: bool,
    query: String,
    idle_since: Option<Instant>,
    parked: Vec<Desktop>,
}

impl Desktop {
    fn start_work(
        &mut self,
        ctx: &egui::Context,
        kind: WorkKind,
        label: &'static str,
        job: impl FnOnce() -> Response + Send + 'static,
    ) -> bool {
        if self.work.is_some() {
            return false;
        }
        let (sender, receiver) = mpsc::channel();
        let worker_ctx = ctx.clone();
        let spawn = thread::Builder::new()
            .name("proxmox-io".into())
            .spawn(move || {
                let response = job();
                let _ = sender.send(response);
                worker_ctx.request_repaint();
            });
        if !kind.automatic() {
            self.notice = None;
        }
        match spawn {
            Ok(_) => {
                self.work = Some(Work { kind, label, receiver });
                ctx.request_repaint();
                true
            }
            Err(_) => {
                self.operation_failed(kind, "Could not start the background operation.");
                ctx.request_repaint();
                false
            }
        }
    }

    fn poll(&mut self) {
        let Some(work) = &self.work else { return };
        let response = match work.receiver.try_recv() {
            Ok(response) => response,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Response::Failed("The background operation ended unexpectedly.")
            }
        };
        let kind = work.kind;
        self.transfer = None;
        self.work = None;
        let now = Instant::now();
        match kind {
            WorkKind::Inventory { .. } => self.next_inventory = Some(now + INVENTORY_INTERVAL),
            WorkKind::Tasks { .. } => self.next_tasks = Some(now + TASK_INTERVAL),
            _ => {}
        }
        match response {
            Response::BackupServer(result) => if self.pbs_open {self.pbs.complete(result);},
            Response::Resources(r) => self.admin.discovered(r),
            Response::Admin(result, write) => {
                if write && let Ok(value) = &result && let Some(task) = self.admin.history_entry(value) {
                    self.activity.push(task);
                    self.persist_history();
                    self.next_tasks = Some(now);
                }
                self.admin.complete(result);
                if write { self.invalidate_inventory(now); }
            }
            Response::Certificate(review) => {
                self.certificate_review = Some(review);
                self.certificate_verified = false;
                self.notice = None;
            }
            Response::Connected(session, snapshot) => {
                self.session = Some(*session);
                self.second_factor = None;
                self.otp.clear();
                self.land(snapshot);
                self.restore_history();
            }
            Response::SecondFactor(challenge) => {
                self.second_factor = Some(*challenge);
                self.otp.clear();
            }
            #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
            Response::Viewer(request) => { self.close_auxiliary(); self.consoles.open(request); },
            Response::SessionExpired => {
                #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
                self.consoles.clear();
                self.inventory_invalidated = true;
                self.live_paused = true;
                self.operation_failed(kind, "Session expired. Disconnect and sign in again.");
                self.notify("Session expired. Disconnect and sign in again.", true);
            }
            Response::CredentialLoaded(Some(secret)) => {
                self.secret = secret;
                self.notify("Credential loaded from the system keyring.", false);
            }
            Response::CredentialLoaded(None) => self.notify("No credential saved for this connection.", false),
            Response::CredentialSaved => self.notify("Credential saved in the system keyring.", false),
            Response::CredentialForgotten => {
                self.secret.clear();
                self.notify("Saved credential removed.", false);
            }
            Response::Refreshed(snapshot) => {
                self.set_inventory(snapshot);
                if !kind.automatic() {
                    self.notify("Inventory refreshed.", false);
                }
            }
            Response::SnapshotNames(key, node, names) => self.management.names = Some((key,node,names)),
            Response::PowerAccepted(upid) => {
                if let Some(action) = self.submitting.take() {
                    self.record_activity(action, upid, "Submitted", None);
                }
                self.persist_history();
                self.invalidate_inventory(now);
                self.next_tasks = Some(now);
                self.notify(
                    "Task accepted. See Activity for progress.",
                    false,
                );
            }
            Response::ActivityRefreshed(results) => {
                let mut completed = false;
                for result in results {
                    if let Some(task) = self.activity.iter_mut().find(|task| {
                        task.pending() && task.upid == result.upid
                    }) {
                        task.refresh_failed = result.status.is_none();
                        if let Some(status) = result.status {
                            task.status = status.status;
                            task.exit_status = status.exit_status;
                            if !task.pending() {
                                completed = true;
                                if let Some(session) = &self.session {
                                    preferences::finished(task.action.key.id, task.exit_status.as_deref() == Some("OK"),session.display_name());
                                }
                            }
                        }
                    }
                }
                if completed {
                    self.persist_history();
                    self.invalidate_inventory(now);
                }
            }
            Response::Failed(message) => {
                self.operation_failed(kind, message);
            }
        }
    }

    fn set_inventory(&mut self, snapshot: Snapshot) {
        if self.page == Page::Cluster && !matches!(snapshot.membership, Membership::Cluster { .. })
        {
            self.page = Page::Hosts;
        }
        if let Some(key) = &self.selected
            && !snapshot.guests.iter().any(|guest| &guest.key == key)
        {
            self.selected = None;
        }
        self.management.sample(&snapshot);
        self.inventory = Some(snapshot);
        let now = Instant::now();
        self.last_inventory = Some(now);
        self.inventory_invalidated = false;
        self.inventory_error = None;
        self.next_inventory = Some(now + INVENTORY_INTERVAL);
    }

    fn invalidate_inventory(&mut self, now: Instant) {
        self.inventory_invalidated = true;
        self.next_inventory = Some(now);
    }

    fn operation_failed(&mut self, kind: WorkKind, message: &'static str) {
        let now = Instant::now();
        match kind {
            WorkKind::Inventory { .. } => {
                self.inventory_invalidated = true;
                self.inventory_error = Some(message);
                self.next_inventory = Some(now + INVENTORY_INTERVAL);
            }
            WorkKind::Tasks { .. } => {
                self.next_tasks = Some(now + TASK_INTERVAL);
                for task in self.activity.iter_mut().filter(|task| task.pending()) {
                    task.refresh_failed = true;
                }
            }
            WorkKind::Power => {
                self.submitting = None;
                self.management.submitting = None;
                self.invalidate_inventory(now);
            }
            _ => {}
        }
        if !kind.automatic() && !matches!(kind, WorkKind::Inventory { .. }) {
            self.notify(message, true);
        }
    }

    fn inventory_fresh(&self, now: Instant) -> bool {
        self.demo
            || (!self.inventory_invalidated
                && self.last_inventory.is_some_and(|last| {
                    now.saturating_duration_since(last) < MAX_INVENTORY_AGE
                }))
    }

    fn power_allowed(&self, key: &GuestKey, node: &str, power: Power, now: Instant) -> bool {
        !preferences::readonly() && self.work.is_none()
            && self.inventory_fresh(now)
            && !self.activity.iter().any(|task| &task.action.key == key && task.pending())
            && self.inventory.as_ref().is_some_and(|snapshot| {
                snapshot.hosts.iter().any(|(host, status)| {
                    host == node && status.eq_ignore_ascii_case("online")
                }) && snapshot.guests.iter().any(|guest| {
                    &guest.key == key && guest.node == node && power.available(&guest.status)
                })
            })
    }

    fn live_update(&mut self, ctx: &egui::Context, now: Instant) {
        if self.session.is_none() {
            return;
        }
        if let Some(last) = self.last_inventory
            && let Some(remaining) = (last + MAX_INVENTORY_AGE).checked_duration_since(now)
        {
            ctx.request_repaint_after(remaining);
        }
        let Some((kind, due)) = self.next_live_work(now) else {
            return;
        };
        if due > now {
            ctx.request_repaint_after(due.saturating_duration_since(now));
            return;
        }
        match kind {
            WorkKind::Inventory { .. } => self.refresh_inventory(ctx, true),
            WorkKind::Tasks { .. } => self.refresh_tasks(ctx, true),
            _ => {}
        }
    }

    fn next_live_work(&self, now: Instant) -> Option<(WorkKind, Instant)> {
        if self.live_paused || self.work.is_some() || self.confirmation.is_some() {
            return None;
        }
        let inventory = self.next_inventory.unwrap_or(now);
        let tasks = self
            .activity
            .iter()
            .any(Activity::pending)
            .then(|| self.next_tasks.unwrap_or(now));
        if inventory > now && let Some(tasks) = tasks && tasks < inventory {
            return Some((WorkKind::Tasks { automatic: true }, tasks));
        }
        Some((WorkKind::Inventory { automatic: true }, inventory))
    }

    fn notify(&mut self, message: &'static str, error: bool) {
        self.notice = Some(Notice { message, error });
    }

    fn connect(&mut self, ctx: &egui::Context) {
        self.certificate_review = None;
        self.certificate_verified = false;
        let base = match backend::server_origin(&self.base) {
            Ok(base) => base,
            Err(message) => return self.notify(message, true),
        };
        let identity = self.identity.trim().to_string();
        let secret = std::mem::take(&mut self.secret);
        let credentials = if self.token_auth {
            Credentials::Token {
                id: identity,
                secret,
            }
        } else {
            Credentials::Password {
                username: identity,
                password: secret,
            }
        };
        self.start_work(
            ctx,
            WorkKind::Connect,
            "Connecting and loading inventory…",
            move || backend::connect(base, credentials),
        );
    }

    fn credential_id(&self) -> Option<desktop_platform::CredentialId> {
        let base = backend::server_origin(&self.base).ok()?;
        let identity = self.identity.trim();
        if identity.is_empty() {
            return None;
        }
        Some(desktop_platform::CredentialId::new(&base, identity, self.token_auth))
    }

    fn keyring_action(&mut self, ctx: &egui::Context, action: KeyringAction) {
        let Some(id) = self.credential_id() else {
            self.notify("Enter the server address and account before using the keyring.", true);
            return;
        };
        let secret = if matches!(action, KeyringAction::Save) {
            self.secret.clone()
        } else {
            String::new()
        };
        self.start_work(ctx, WorkKind::Credential, "Accessing system keyring…", move || {
            let result = match action {
                KeyringAction::Load => id.load().map(Response::CredentialLoaded),
                KeyringAction::Save => id.save(&secret).map(|_| Response::CredentialSaved),
                KeyringAction::Forget => id.forget().map(|_| Response::CredentialForgotten),
            };
            result.unwrap_or(Response::Failed(
                "System keyring unavailable or locked. On Linux, install secret-tool and enable a Secret Service.",
            ))
        });
    }

    fn submit_otp(&mut self, ctx: &egui::Context) {
        let Some(challenge) = self.second_factor.clone() else {
            return;
        };
        let otp = std::mem::take(&mut self.otp);
        self.start_work(
            ctx,
            WorkKind::Connect,
            "Verifying authenticator code…",
            move || challenge.complete(&otp),
        );
    }

    fn cancel_otp(&mut self) {
        self.second_factor = None;
        self.otp.clear();
        self.notice = None;
    }

    fn land(&mut self, snapshot: Snapshot) {
        self.page = if matches!(snapshot.membership, Membership::Standalone) {
            Page::Hosts
        } else {
            Page::Inventory
        };
        self.set_inventory(snapshot);
    }

    fn enter_demo(&mut self, standalone: bool) {
        self.certificate_review = None;
        self.certificate_verified = false;
        self.secret.clear();
        self.cancel_otp();
        self.notice = None;
        self.demo = true;
        let mut snapshot = backend::demo();
        if standalone {
            snapshot.membership = Membership::Standalone;
            snapshot.hosts.truncate(1);
            snapshot
                .guests
                .retain(|guest| guest.node == snapshot.hosts[0].0);
        }
        self.selected = snapshot.guests.first().map(|guest| guest.key.clone());
        self.land(snapshot);
    }

    fn can_switch_workspace(&self) -> bool {
        self.confirmation.is_none() && self.management.pending.is_none()
            && self.work.as_ref().is_none_or(|work| work.kind.automatic())
    }

    fn workspace_label(&self) -> String {
        if self.demo {
            return "Demo".into();
        }
        let server = self.session.as_ref().map_or(self.base.as_str(), Session::display_name);
        let host = backend::host_label(server);
        if self.identity.trim().is_empty() {
            host
        } else {
            format!("{host} · {}", self.identity.trim())
        }
    }

    fn leave_console(&mut self) {
        #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
        self.consoles.leave();
    }

    fn auxiliary_active(&self) -> bool {
        self.settings_open || self.finder || self.management.dashboard || self.management.tools || self.pbs_open
    }

    fn close_auxiliary(&mut self) {
        self.settings_open = false;
        self.finder = false;
        self.management.dashboard = false;
        self.management.tools = false;
        if self.pbs_open { self.pbs = Default::default(); }
        self.pbs_open = false;
    }

    fn open_auxiliary(&mut self, page: Auxiliary) {
        if self.confirmation.is_some() || self.management.pending.is_some() { return; }
        let already_open = match page {
            Auxiliary::Settings => self.settings_open,
            Auxiliary::Search => self.finder,
            Auxiliary::Overview => self.management.dashboard,
            Auxiliary::GuestOperations => self.management.tools,
            Auxiliary::BackupServer => self.pbs_open,
        };
        if already_open { return; }
        self.leave_console();
        self.close_auxiliary();
        match page {
            Auxiliary::Settings => self.settings_open = true,
            Auxiliary::Search => self.finder = true,
            Auxiliary::Overview => self.management.dashboard = true,
            Auxiliary::GuestOperations => self.management.tools = true,
            Auxiliary::BackupServer => self.pbs_open = true,
        }
    }

    fn navigate(&mut self, page: Page) {
        if self.confirmation.is_some() || self.management.pending.is_some() { return; }
        self.leave_console();
        self.close_auxiliary();
        self.page = page;
    }

    fn deactivate_workspace(&mut self) {
        self.leave_console();
        self.close_auxiliary();
        self.confirmation = None;
        self.admin = admin::Administration::default();
        self.pbs = Default::default();
        self.pbs_open = false;
        self.submitting = None;
        self.secret.clear();
        self.cancel_otp();
    }

    fn activate_workspace(&mut self) {
        let now = Instant::now();
        self.next_inventory = Some(now);
        self.next_tasks = Some(now);
    }

    fn new_connection(&mut self) {
        if self.session.is_none() || !self.can_switch_workspace() {
            return;
        }
        let mut parked = std::mem::take(&mut self.parked);
        let mut current = std::mem::take(self);
        current.deactivate_workspace();
        parked.push(current);
        self.parked = parked;
    }

    fn switch_workspace(&mut self, index: usize) {
        if index >= self.parked.len() || !self.can_switch_workspace() || !self.parked[index].can_switch_workspace() {
            return;
        }
        let mut parked = std::mem::take(&mut self.parked);
        let next = parked.remove(index);
        let mut previous = std::mem::replace(self, next);
        previous.deactivate_workspace();
        if previous.session.is_some() || previous.second_factor.is_some() || previous.certificate_review.is_some() || previous.work.is_some() {
            parked.insert(index, previous);
        }
        self.parked = parked;
        self.activate_workspace();
    }

    fn disconnect(&mut self) {
        let mut parked = std::mem::take(&mut self.parked);
        if !parked.is_empty() {
            let next = parked.remove(0);
            *self = next;
            self.parked = parked;
            self.activate_workspace();
        } else {
            *self = Self {
                base: std::mem::take(&mut self.base),
                ..Self::default()
            };
        }
    }

    fn server_list(&mut self, ui: &mut egui::Ui) {
        let can_switch = self.can_switch_workspace();
        let mut selected = None;
        let mut add = false;
        egui::CollapsingHeader::new(tr("Servers"))
            .id_salt("sidebar_server_list")
            .default_open(false)
            .show(ui, |ui| {
                for (index, server) in self.parked.iter().enumerate() {
                    let label = server.workspace_label();
                    if ui.add_enabled(
                        can_switch && server.can_switch_workspace(),
                        egui::Button::new(label).frame(false),
                    ).clicked() {
                        selected = Some(index);
                    }
                }
                if self.session.is_some() && ui.add_enabled(can_switch, egui::Button::new(tr("+ Server"))).clicked() {
                    add = true;
                }
            });
        if let Some(index) = selected {
            self.switch_workspace(index);
        } else if add {
            self.new_connection();
        }
    }

    fn server_menu(&mut self, ui: &mut egui::Ui) {
        if self.session.is_none() && self.parked.is_empty() {
            return;
        }
        let mut selected = None;
        let mut add = false;
        let can_switch = self.can_switch_workspace();
        ui.menu_button(tr("Servers"), |ui| {
            let current = if self.inventory.is_some() { self.workspace_label() } else { tr("New connection").into() };
            ui.label(egui::RichText::new(current).strong());
            ui.separator();
            for (index, server) in self.parked.iter().enumerate() {
                let label = if server.inventory_fresh(Instant::now()) {
                    server.workspace_label()
                } else {
                    format!("{} · stale", server.workspace_label())
                };
                if ui.add_enabled(can_switch && server.can_switch_workspace(), egui::Button::new(label)).clicked() {
                    selected = Some(index);
                    ui.close();
                }
            }
            if self.session.is_some() && ui.add_enabled(can_switch, egui::Button::new(tr("+ Server"))).clicked() {
                add = true;
                ui.close();
            }
        });
        if let Some(index) = selected {
            self.switch_workspace(index);
        } else if add {
            self.new_connection();
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        self.refresh_inventory(ctx, false);
    }

    fn refresh_inventory(&mut self, ctx: &egui::Context, automatic: bool) {
        if let Some(session) = &self.session {
            let session = session.clone();
            self.start_work(
                ctx,
                WorkKind::Inventory { automatic },
                "Refreshing inventory…",
                move || session.refresh(),
            );
        } else if self.demo && !automatic {
            self.notify("Demo inventory refreshed.", false);
        }
    }

    fn confirm_power(&mut self, ctx: &egui::Context, confirmation: Confirmation) {
        let power = confirmation.power;
        if !self.power_allowed(&confirmation.key, &confirmation.node, power, Instant::now()) {
            self.notify("Guest state changed or is stale. Refresh before retrying.", true);
            return;
        }
        if let Some(session) = &self.session {
            let session = session.clone();
            let node = confirmation.node.clone();
            let key = confirmation.key.clone();
            if self.start_work(
                ctx,
                WorkKind::Power,
                "Submitting power request…",
                move || session.power(&node, key, power),
            ) {
                self.submitting = Some(confirmation);
            }
        } else if let Some(guest) = self.inventory.as_mut().and_then(|snapshot| {
            snapshot
                .guests
                .iter_mut()
                .find(|guest| guest.key == confirmation.key)
        }) {
            guest.status = match power {
                Power::Management => return,
                Power::Start | Power::Reboot => "running",
                Power::Shutdown => "stopped",
            }
            .into();
            if matches!(power, Power::Shutdown) {
                guest.cpu = 0.0;
                guest.mem = 0;
                guest.uptime = 0;
            } else if matches!(power, Power::Reboot) {
                guest.uptime = 0;
            }
            let upid = format!("demo-task-{}", self.activity.len() + 1);
            self.record_activity(confirmation, upid, "Stopped", Some("OK".into()));
            self.notify("Demo power action completed.", false);
        }
    }

    fn record_activity(
        &mut self,
        action: Confirmation,
        upid: String,
        status: &str,
        exit_status: Option<String>,
    ) {
        self.activity.push(Activity {
            operation: self.management.submitting.take(),
            action,
            upid,
            status: status.into(),
            exit_status,
            refresh_failed: false,
        });
    }

    fn refresh_activity(&mut self, ctx: &egui::Context) {
        self.refresh_tasks(ctx, false);
    }

    fn task_batch(&self) -> Vec<(usize, (String, String))> {
        self.activity
            .iter()
            .enumerate()
            .cycle()
            .skip(self.task_cursor)
            .take(self.activity.len())
            .filter(|(_, task)| task.pending())
            .take(TASK_BATCH)
            .map(|(index, task)| (index, (task.action.node.clone(), task.upid.clone())))
            .collect()
    }

    fn refresh_tasks(&mut self, ctx: &egui::Context, automatic: bool) {
        if let Some(session) = &self.session {
            let batch = self.task_batch();
            if let Some((last, _)) = batch.last() {
                let next = (last + 1) % self.activity.len();
                let tasks = batch.into_iter().map(|(_, task)| task).collect();
                let session = session.clone();
                if self.start_work(
                    ctx,
                    WorkKind::Tasks { automatic },
                    "Refreshing tasks…",
                    move || session.activity(tasks),
                ) {
                    self.task_cursor = next;
                }
                return;
            }
        }
        if !automatic {
            self.notify("No pending tasks to refresh.", false);
        }
    }

    fn console(&mut self, ctx: &egui::Context, node: String, key: GuestKey) {
        if preferences::readonly() { return; }
        if let Some(session) = &self.session {
            let session = session.clone();
            self.start_work(ctx, WorkKind::Console, "Opening console…", move || {
                session.console(&node, key)
            });
        } else {
            self.notify("Demo guests have no live console.", false);
        }
    }
}

impl eframe::App for Desktop {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
        console_window::pump();
        view::sync_theme(ui.ctx(),preferences::theme_mode());
        let timeout = preferences::timeout();
        if timeout > 0 && (self.session.is_some() || !self.parked.is_empty()) {
            let last = self.idle_since.get_or_insert_with(Instant::now);
            if ui.input(|i| !i.events.is_empty()) { *last = Instant::now(); }
            #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
            if self.consoles.take_activity() { *last = Instant::now(); }
            if last.elapsed() >= Duration::from_secs(u64::from(timeout)*60) {
                if let Some(t) = &self.transfer { t.cancel(); }
                *self = Self::default();
                self.notify("Signed out due to inactivity.",false);
            }
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        self.poll();
        self.preference_tick(ui);
        for server in &mut self.parked {
            server.poll();
            server.live_update(ui.ctx(), Instant::now());
        }
        if self.work.is_some() || self.parked.iter().any(|server| server.work.is_some()) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ui.visuals().panel_fill))
            .show_inside(ui, |ui| {
                #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
                if preferences::readonly() {
                    self.consoles.clear();
                    for server in &mut self.parked { server.consoles.clear(); }
                }
                if let Some(transfer) = &self.transfer {
                    let (sent,total,speed) = transfer.status();
                    let eta = total.saturating_sub(sent) as f64 / speed.max(1.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::ProgressBar::new(sent as f32 / total.max(1) as f32).desired_width(155.).show_percentage());
                        ui.label(format!("{:.1} / {:.1} MiB   ·   {:.1} MiB/s   ·   {:.0} s",sent as f64/1048576.,total as f64/1048576.,speed/1048576.,eta));
                        if ui.add_enabled(!transfer.cancelled() && (sent < total || total == 0),egui::Button::new(tr("Cancel"))).clicked() || preferences::readonly() {
                            transfer.cancel();
                        }
                    });
                }
                if self.page != Page::Administration { self.admin.dismiss(); }
                if self.inventory.is_some() {
                    self.workspace(ui, frame);
                } else if self.settings_open {
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(24,16)).show(ui, |ui| self.preferences(ui));
                } else {
                    self.connection(ui);
                }
            });
        self.power_dialog(ui.ctx());
        self.live_update(ui.ctx(), Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auxiliary_pages_are_mutually_exclusive_and_return_to_workspace() {
        let mut app = Desktop::default();
        app.enter_demo(false);
        for page in [Auxiliary::Settings, Auxiliary::Search, Auxiliary::Overview, Auxiliary::GuestOperations, Auxiliary::BackupServer] {
            app.open_auxiliary(page);
            assert!(app.auxiliary_active());
            assert_eq!([app.settings_open, app.finder, app.management.dashboard, app.management.tools, app.pbs_open].into_iter().filter(|open| *open).count(), 1);
        }
        app.navigate(Page::Hosts);
        assert!(app.page == Page::Hosts);
        assert!(!app.auxiliary_active());
        app.open_auxiliary(Auxiliary::Settings);
        app.close_auxiliary();
        assert!(app.page == Page::Hosts);
    }

    #[test]
    fn bundled_brand_icon_decodes() {
        let icon = app_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        assert!(icon.rgba.chunks_exact(4).any(|pixel| pixel[3] == 0));
    }

    #[test]
    fn standalone_demo_lands_on_hosts() {
        let mut app = Desktop::default();
        app.enter_demo(true);
        let snapshot = app.inventory.as_ref().unwrap();

        assert!(app.page == Page::Hosts);
        assert!(matches!(snapshot.membership, Membership::Standalone));
        assert_eq!(snapshot.hosts.len(), 1);
        assert!(
            snapshot
                .guests
                .iter()
                .all(|guest| guest.node == snapshot.hosts[0].0)
        );
    }

    #[test]
    fn cluster_unknown_moves_cluster_page_to_hosts() {
        let mut app = Desktop::default();
        app.enter_demo(false);
        app.page = Page::Cluster;
        let mut snapshot = backend::demo();
        snapshot.membership = Membership::Unknown;
        app.set_inventory(snapshot);

        assert!(app.page == Page::Hosts);
    }

    #[test]
    fn demo_power_action_updates_guest_and_activity() {
        let mut app = Desktop::default();
        app.enter_demo(false);
        let guest = &app.inventory.as_ref().unwrap().guests[0];
        let confirmation = Confirmation {
            key: guest.key.clone(),
            title: guest.title().into(),
            node: guest.node.clone(),
            power: Power::Shutdown,
        };

        app.confirm_power(&egui::Context::default(), confirmation);

        let guest = &app.inventory.as_ref().unwrap().guests[0];
        assert_eq!(guest.status, "stopped");
        assert_eq!(guest.cpu, 0.0);
        assert_eq!(guest.mem, 0);
        assert_eq!(guest.uptime, 0);
        assert_eq!(app.activity[0].upid, "demo-task-1");
        assert_eq!(app.activity[0].exit_status.as_deref(), Some("OK"));
    }

    #[test]
    fn task_refresh_keeps_upid_and_retries_failed_status() {
        let mut app = Desktop::default();
        app.enter_demo(false);
        let guest = &app.inventory.as_ref().unwrap().guests[0];
        app.submitting = Some(Confirmation {
            key: guest.key.clone(),
            title: guest.title().into(),
            node: guest.node.clone(),
            power: Power::Reboot,
        });

        for response in [
            Response::PowerAccepted("UPID:mock".into()),
            Response::ActivityRefreshed(vec![backend::TaskUpdate {
                upid: "UPID:mock".into(),
                status: None,
            }]),
            Response::ActivityRefreshed(vec![backend::TaskUpdate {
                upid: "UPID:mock".into(),
                status: Some(pve::TaskStatus {
                    status: "stopped".into(),
                    exit_status: Some("OK".into()),
                }),
            }]),
        ] {
            let failed =
                matches!(&response, Response::ActivityRefreshed(results) if results[0].status.is_none());
            let (sender, receiver) = mpsc::channel();
            sender.send(response).unwrap();
            app.work = Some(Work {
                kind: WorkKind::Tasks { automatic: false },
                label: "Test",
                receiver,
            });
            app.poll();

            assert_eq!(app.activity[0].upid, "UPID:mock");
            assert_eq!(app.activity[0].refresh_failed, failed);
        }
        assert_eq!(app.activity[0].status, "stopped");
        assert_eq!(app.activity[0].exit_status.as_deref(), Some("OK"));
    }

    fn guest_confirmation(app: &Desktop, index: usize) -> Confirmation {
        let guest = &app.inventory.as_ref().unwrap().guests[index];
        Confirmation {
            key: guest.key.clone(),
            title: guest.title().into(),
            node: guest.node.clone(),
            power: Power::Reboot,
        }
    }

    fn live_inventory() -> Desktop {
        let mut app = Desktop::default();
        app.set_inventory(backend::demo());
        app
    }

    fn deliver(app: &mut Desktop, kind: WorkKind, response: Response) {
        let (sender, receiver) = mpsc::channel();
        sender.send(response).unwrap();
        app.work = Some(Work {
            kind,
            label: "Test",
            receiver,
        });
        app.poll();
    }

    #[test]
    fn reconnect_after_outage_never_replays_commands() {
        let mut app = live_inventory();
        for _ in 0..3 {
            deliver(&mut app, WorkKind::Inventory {automatic:true}, Response::Failed("offline"));
            let due = app.next_inventory.unwrap();
            assert!(matches!(app.next_live_work(due), Some((WorkKind::Inventory { automatic:true }, _))));
            assert!(app.inventory_invalidated && app.submitting.is_none());
        }
        deliver(&mut app, WorkKind::Inventory {automatic:true}, Response::Refreshed(backend::demo()));
        assert!(app.inventory_fresh(Instant::now()) && app.activity.is_empty());
    }

    #[test]
    fn refresh_failure_preserves_inventory_and_disables_power_until_recovered() {
        let mut app = live_inventory();
        let action = guest_confirmation(&app, 0);
        assert!(app.power_allowed(&action.key, &action.node, action.power, Instant::now()));

        deliver(
            &mut app,
            WorkKind::Inventory { automatic: true },
            Response::Failed("offline"),
        );

        assert_eq!(app.inventory.as_ref().unwrap().guests.len(), 7);
        assert_eq!(app.inventory_error, Some("offline"));
        assert!(!app.power_allowed(&action.key, &action.node, action.power, Instant::now()));

        deliver(
            &mut app,
            WorkKind::Inventory { automatic: true },
            Response::Refreshed(backend::demo()),
        );

        assert!(app.inventory_error.is_none());
        assert!(app.power_allowed(&action.key, &action.node, action.power, Instant::now()));
    }

    #[test]
    fn stale_inventory_and_changed_guest_location_block_confirmation() {
        let mut app = live_inventory();
        let action = guest_confirmation(&app, 0);
        let last = app.last_inventory.unwrap();

        assert!(!app.power_allowed(&action.key, &action.node, action.power, last + MAX_INVENTORY_AGE));

        let mut snapshot = backend::demo();
        snapshot.guests[0].node = "pve-south".into();
        app.set_inventory(snapshot);

        assert!(!app.power_allowed(&action.key, &action.node, action.power, Instant::now()));
        app.confirm_power(&egui::Context::default(), action);
        assert!(app.notice.as_ref().is_some_and(|notice| notice.error));
        assert!(app.activity.is_empty());
    }

    #[test]
    fn offline_host_blocks_power_even_with_a_fresh_snapshot() {
        let mut app = live_inventory();
        let action = guest_confirmation(&app, 0);
        let mut snapshot = backend::demo();
        snapshot.hosts[0].1 = "offline".into();
        app.set_inventory(snapshot);
        assert!(!app.power_allowed(&action.key, &action.node, action.power, Instant::now()));
    }

    #[test]
    fn incomplete_task_blocks_duplicate_power_and_completion_requires_refresh() {
        let mut app = live_inventory();
        let action = guest_confirmation(&app, 0);
        let key = action.key.clone();
        let node = action.node.clone();
        app.record_activity(action, "UPID:one".into(), "stopped", None);
        assert!(!app.power_allowed(&key, &node, Power::Reboot, Instant::now()));

        deliver(
            &mut app,
            WorkKind::Tasks { automatic: true },
            Response::ActivityRefreshed(vec![backend::TaskUpdate {
                upid: "UPID:one".into(),
                status: Some(pve::TaskStatus {
                    status: "stopped".into(),
                    exit_status: Some("OK".into()),
                }),
            }]),
        );

        assert!(!app.activity[0].pending());
        assert!(app.inventory_invalidated);
        assert!(!app.power_allowed(&key, &node, Power::Reboot, Instant::now()));
        app.set_inventory(backend::demo());
        assert!(app.power_allowed(&key, &node, Power::Reboot, Instant::now()));
    }

    #[test]
    fn task_results_are_matched_by_upid_and_batches_rotate() {
        let mut app = live_inventory();
        for index in 0..6 {
            let action = guest_confirmation(&app, index);
            app.record_activity(action, format!("UPID:{index}"), "running", None);
        }
        let first = app.task_batch();
        assert_eq!(first.iter().map(|(index, _)| *index).collect::<Vec<_>>(), [0, 1, 2, 3]);
        app.task_cursor = 4;
        let second = app.task_batch();
        assert_eq!(second.iter().map(|(index, _)| *index).collect::<Vec<_>>(), [4, 5, 0, 1]);

        deliver(
            &mut app,
            WorkKind::Tasks { automatic: true },
            Response::ActivityRefreshed(vec![backend::TaskUpdate {
                upid: "UPID:5".into(),
                status: Some(pve::TaskStatus {
                    status: "stopped".into(),
                    exit_status: Some("OK".into()),
                }),
            }]),
        );

        assert!(app.activity[0].pending());
        assert!(!app.activity[5].pending());
        assert!(!app.task_batch().iter().any(|(index, _)| *index == 5));
    }


    #[test]
    fn polling_prioritizes_due_inventory_without_overlapping_confirmation() {
        let mut app = live_inventory();
        let now = Instant::now();
        app.next_inventory = Some(now + INVENTORY_INTERVAL);
        app.next_tasks = Some(now + TASK_INTERVAL);
        let action = guest_confirmation(&app, 0);
        app.record_activity(action, "UPID:one".into(), "running", None);

        assert!(matches!(
            app.next_live_work(now),
            Some((WorkKind::Tasks { automatic: true }, due)) if due == now + TASK_INTERVAL
        ));

        app.next_inventory = Some(now);
        assert!(matches!(
            app.next_live_work(now),
            Some((WorkKind::Inventory { automatic: true }, due)) if due == now
        ));

        app.confirmation = Some(guest_confirmation(&app, 1));
        assert!(app.next_live_work(now).is_none());
        app.confirmation = None;
        app.live_paused = true;
        assert!(app.next_live_work(now).is_none());
    }


    #[test]
    fn switching_parked_workspace_keeps_inventory_and_activity_isolated() {
        let mut app = Desktop::default();
        let mut first = Desktop::default();
        first.enter_demo(false);
        let action = guest_confirmation(&first, 0);
        first.record_activity(action, "first-task".into(), "stopped", Some("OK".into()));
        let mut second = Desktop::default();
        second.enter_demo(true);
        app.parked = vec![first, second];
        app.switch_workspace(0);
        assert_eq!(app.inventory.as_ref().unwrap().guests.len(), 7);
        assert_eq!(app.activity[0].upid, "first-task");
        assert_eq!(app.parked.len(), 1);
        app.disconnect();
        assert_eq!(app.inventory.as_ref().unwrap().hosts.len(), 1);
        assert!(app.activity.is_empty());
    }

    #[test]
    fn switching_is_disabled_during_foreground_operations() {
        let mut app = Desktop::default();
        let (_sender, receiver) = mpsc::channel();
        app.work = Some(Work { kind: WorkKind::Power, label: "Test", receiver });
        assert!(!app.can_switch_workspace());
        app.work.as_mut().unwrap().kind = WorkKind::Inventory { automatic: true };
        assert!(app.can_switch_workspace());
    }

}

#[cfg(test)]
mod session_regression {
    use super::*;
    #[test]
    fn port_distinguishes_workspaces() {
        let mut app = Desktop { base: "https://pve:8006".into(), ..Default::default() };
        let first = app.workspace_label();
        app.base = "https://pve:8443".into();
        assert_ne!(first, app.workspace_label());
    }
    #[test]
    fn expired_task_pauses_polling_and_invalidates_inventory() {
        let mut app = Desktop::default();
        let (tx, receiver) = mpsc::channel();
        app.work = Some(Work { kind: WorkKind::Tasks { automatic: true }, label: "", receiver });
        tx.send(Response::SessionExpired).unwrap();
        app.poll();
        assert!(app.live_paused && app.inventory_invalidated);
    }
}
