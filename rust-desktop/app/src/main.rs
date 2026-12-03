#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod backend;
mod machine_query;
mod view;

use std::{sync::mpsc, thread};

use backend::{Credentials, GuestKey, Membership, Power, Response, Session, Snapshot};
use eframe::egui;
use machine_query::Sort;

fn main() -> eframe::Result {
    let standalone_demo = std::env::args().any(|arg| arg == "--demo-standalone");
    let demo = standalone_demo || std::env::args().any(|arg| arg == "--demo");
    let icon = eframe::icon_data::from_png_bytes(include_bytes!(
        "../../installer/linux/icons/hicolor/256x256/apps/io.github.Kofysh.ProxmoxDesktop.png"
    ))
    .expect("bundled application icon");
    eframe::run_native(
        "Proxmox Desktop",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(icon)
                .with_app_id("io.github.Kofysh.ProxmoxDesktop")
                .with_inner_size([1100.0, 730.0])
                .with_min_inner_size([420.0, 480.0]),
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(move |cc| {
            view::theme(&cc.egui_ctx);
            let mut app = Desktop::default();
            if demo {
                app.enter_demo(standalone_demo);
            }
            Ok(Box::new(app))
        }),
    )
}

#[derive(Default, PartialEq, Copy, Clone)]
enum Page {
    #[default]
    Inventory,
    Hosts,
    Cluster,
    Activity,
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
            Self::Any => "Any status",
            Self::Running => "Running",
            Self::Stopped => "Stopped",
        }
    }
}

struct Notice {
    message: &'static str,
    error: bool,
}

struct Work {
    label: &'static str,
    receiver: mpsc::Receiver<Response>,
}

struct Activity {
    action: Confirmation,
    upid: String,
    status: String,
    exit_status: Option<String>,
    refresh_failed: bool,
}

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
}

impl Desktop {
    fn start_work(
        &mut self,
        ctx: &egui::Context,
        label: &'static str,
        job: impl FnOnce() -> Response + Send + 'static,
    ) {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let spawn = thread::Builder::new()
            .name("proxmox-io".into())
            .spawn(move || {
                let response = job();
                let _ = sender.send(response);
                ctx.request_repaint();
            });
        self.notice = None;
        match spawn {
            Ok(_) => self.work = Some(Work { label, receiver }),
            Err(_) => self.notify("Could not start the background operation.", true),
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
        self.work = None;
        match response {
            Response::Connected(session, snapshot) => {
                self.session = Some(*session);
                self.land(snapshot);
            }
            Response::Refreshed(snapshot) => {
                self.set_inventory(snapshot);
                self.notify("Inventory refreshed.", false);
            }
            Response::PowerAccepted(upid) => {
                if let Some(action) = self.submitting.take() {
                    self.record_activity(action, upid, "Submitted", None);
                }
                self.notify(
                    "Power request accepted. Check Activity for task status.",
                    false,
                );
            }
            Response::ActivityRefreshed(results) => {
                for (task, result) in self
                    .activity
                    .iter_mut()
                    .filter(|task| task.exit_status.is_none())
                    .zip(results)
                {
                    task.refresh_failed = result.is_none();
                    if let Some((status, exit_status)) = result {
                        task.status = status;
                        task.exit_status = exit_status;
                    }
                }
            }
            Response::Failed(message) => {
                self.submitting = None;
                self.notify(message, true);
            }
            Response::ConsoleOpened => self.notify("Console opened in your browser.", false),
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
        self.inventory = Some(snapshot);
    }

    fn notify(&mut self, message: &'static str, error: bool) {
        self.notice = Some(Notice { message, error });
    }

    fn connect(&mut self, ctx: &egui::Context) {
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
        self.start_work(ctx, "Connecting and loading inventory…", move || {
            backend::connect(base, credentials)
        });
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
        self.secret.clear();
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

    fn disconnect(&mut self) {
        *self = Self {
            base: std::mem::take(&mut self.base),
            ..Self::default()
        };
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        if let Some(session) = &self.session {
            let session = session.clone();
            self.start_work(ctx, "Refreshing inventory…", move || session.refresh());
        } else if self.demo {
            self.notify("Demo inventory refreshed.", false);
        }
    }

    fn confirm_power(&mut self, ctx: &egui::Context, confirmation: Confirmation) {
        let power = confirmation.power;
        if let Some(session) = &self.session {
            let session = session.clone();
            let node = confirmation.node.clone();
            let key = confirmation.key.clone();
            self.start_work(ctx, "Submitting power request…", move || {
                session.power(&node, key, power)
            });
            if self.work.is_some() {
                self.submitting = Some(confirmation);
            }
        } else if let Some(guest) = self.inventory.as_mut().and_then(|snapshot| {
            snapshot
                .guests
                .iter_mut()
                .find(|guest| guest.key == confirmation.key)
        }) {
            guest.status = match power {
                Power::Start | Power::Reboot => "running",
                Power::Shutdown => "stopped",
            }
            .into();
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
            action,
            upid,
            status: status.into(),
            exit_status,
            refresh_failed: false,
        });
    }

    fn refresh_activity(&mut self, ctx: &egui::Context) {
        if let Some(session) = &self.session {
            let tasks: Vec<_> = self
                .activity
                .iter()
                .filter(|task| task.exit_status.is_none())
                .map(|task| (task.action.node.clone(), task.upid.clone()))
                .collect();
            if !tasks.is_empty() {
                let session = session.clone();
                self.start_work(ctx, "Refreshing tasks…", move || session.activity(tasks));
                return;
            }
        }
        self.notify("No pending tasks to refresh.", false);
    }

    fn console(&mut self, ctx: &egui::Context, node: String, key: GuestKey) {
        if let Some(session) = &self.session {
            let session = session.clone();
            self.start_work(ctx, "Opening console…", move || {
                session.console(&node, key)
            });
        } else {
            self.notify("Demo guests have no live console.", false);
        }
    }
}

impl eframe::App for Desktop {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        if self.work.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ui.visuals().panel_fill))
            .show_inside(ui, |ui| {
                if self.inventory.is_some() {
                    self.workspace(ui);
                } else {
                    self.connection(ui);
                }
            });
        self.power_dialog(ui.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

        assert_eq!(app.inventory.as_ref().unwrap().guests[0].status, "stopped");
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
            Response::ActivityRefreshed(vec![None]),
            Response::ActivityRefreshed(vec![Some(("stopped".into(), Some("OK".into())))]),
        ] {
            let failed =
                matches!(&response, Response::ActivityRefreshed(results) if results[0].is_none());
            let (sender, receiver) = mpsc::channel();
            sender.send(response).unwrap();
            app.work = Some(Work {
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
}
