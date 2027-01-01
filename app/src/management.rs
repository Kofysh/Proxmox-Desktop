use super::*;
use backend::Kind;
use pve::{MachineKind, Operation};
use std::collections::{VecDeque, HashMap};

#[derive(Default)]
pub(super) struct Management {
    dashboard: bool,
    tools: bool,
    name: String,
    storage: String,
    pub names: Option<(GuestKey, String, Vec<String>)>,
    pub pending: Option<Plan>,
    pub submitting: Option<String>,
    samples: VecDeque<[Option<f64>; 4]>,
    previous: Option<(Instant, HashMap<u64,(u64,u64)>)>,
}

pub(super) struct Plan {
    key: GuestKey,
    node: String,
    title: String,
    status: String,
    label: String,
    op: Operation,
}

fn percent(used: u128, total: u128) -> Option<f64> {
    (total > 0).then(|| 100.0 * used as f64 / total as f64)
}

impl Management {
    pub fn sample(&mut self, snapshot: &Snapshot) {
        let now = Instant::now();
        let guests = &snapshot.guests;
        let mut counters = HashMap::with_capacity(guests.len());
        let mut disk = (0u128, 0u128);
        let mut memory = (0u128, 0u128);
        let mut cpu = 0.0;
        for g in guests {
            cpu += g.cpu_percent();
            memory.0 += g.mem as u128;
            memory.1 += g.maxmem as u128;
            if let [Some(a), Some(b), ..] = g.counters {
                counters.insert(g.key.id, (a, b));
            }
            if let [_, _, Some(a), Some(b)] = g.counters && b > 0 {
                disk.0 += a as u128;
                disk.1 += b as u128;
            }
        }
        let rate = self.previous.as_ref().and_then(|(time, old)| {
            let dt = now.duration_since(*time).as_secs_f64();
            if dt < 0.1 { return None; }
            let mut deltas = counters.iter().filter_map(|(id, (a,b))| {
                let (x,y) = old.get(id)?;
                Some(a.checked_sub(*x)? as f64 + b.checked_sub(*y)? as f64)
            }).peekable();
            deltas.peek()?;
            Some(deltas.sum::<f64>() / dt / 1048576.0)
        });
        self.previous = Some((now, counters));
        if self.samples.len() >= 60 { self.samples.pop_front(); }
        self.samples.push_back([
            (!guests.is_empty()).then(|| cpu / guests.len() as f64),
            percent(memory.0, memory.1), rate, percent(disk.0, disk.1)
        ]);
    }
}

fn graph(ui: &mut egui::Ui, server: &Desktop) {
    let Some(s) = &server.inventory else { return };
    ui.heading(server.workspace_label());
    let running = s.guests.iter().filter(|g| g.status == "running").count();
    let pending = server.activity.iter().filter(|t| t.pending()).count();
    let hosts = s.hosts.len();
    let guests = s.guests.len();
    ui.label(if preferences::fr() {
        format!("{hosts} hôtes · {guests} machines · {running} en marche · {pending} tâches en cours")
    } else {
        format!("{hosts} hosts · {guests} guests · {running} running · {pending} pending tasks")
    });
    if !server.inventory_fresh(Instant::now()) { ui.colored_label(egui::Color32::YELLOW, crate::language::tr("Stale inventory")); }
    let history = &server.management.samples;
    let hidden=preferences::hidden_metrics();
    for (i, label) in [crate::language::tr("Mean guest CPU"), crate::language::tr("Allocated RAM in use"), crate::language::tr("Network RX + TX"), crate::language::tr("Reported disk usage")].iter().enumerate() {
        if hidden[i] {continue;}
        let unit = if i == 2 { "MiB/s" } else { "%" };
        let latest = history.back().and_then(|v| v[i]).map_or("—".into(), |v| format!("{v:.2} {unit}"));
        ui.label(format!("{label}   {latest}"));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 35.0), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4, egui::Color32::from_gray(38));
        let max = history.iter().filter_map(|v| v[i]).fold(if i == 2 { 0.01 } else { 100.0 }, f64::max);
        let mut prev = None;
        for (n, v) in history.iter().enumerate() {
            let point = v[i].map(|y| egui::pos2(rect.left() + rect.width() * n as f32 / history.len().saturating_sub(1).max(1) as f32,
                rect.bottom() - 2.0 - (rect.height()-4.0) * (y / max) as f32));
            if let Some(b) = point {
                let color = egui::Color32::from_rgb(255,133,77);
                painter.circle_filled(b, 1.7, color);
                if let Some(a) = prev { painter.line_segment([a,b], egui::Stroke::new(1.5_f32,color)); }
            }
            prev = point;
        }
    }
    ui.separator();
}

fn api_kind(key: &GuestKey) -> MachineKind {
    match key.kind { Kind::Vm => MachineKind::Qemu, Kind::Container => MachineKind::Lxc }
}

impl Desktop {
    pub fn management_actions(&mut self, ui: &mut egui::Ui) {
        if self.inventory.is_none() { return; }
        if ui.add_sized([ui.available_width(), 32.0], egui::Button::new(crate::language::tr("All servers")).selected(self.management.dashboard)).clicked() {
            self.management.dashboard = !self.management.dashboard;
        }
        if self.session.is_some() {
            if ui.add_sized([ui.available_width(), 32.0], egui::Button::new("Proxmox Backup Server").selected(self.pbs_open)).clicked() {
                self.pbs_open = !self.pbs_open;
            }
            if ui.add_sized([ui.available_width(), 32.0], egui::Button::new(crate::language::tr("Guest operations")).selected(self.management.tools)).clicked() {
                self.management.tools = !self.management.tools;
            }
        }
        if self.page == Page::Inventory
            && let Some(g) = self.inventory.as_ref().and_then(|s| s.guests.iter().find(|g| Some(&g.key) == self.selected.as_ref()))
            && ui.add_enabled(self.work.is_none(), egui::Button::new(crate::language::tr("Configuration")).min_size(egui::vec2(ui.available_width(), 32.0))).clicked() {
            self.admin.guest(&g.node,&g.key);
            self.page = Page::Administration;
        }
    }

    pub fn management_ui(&mut self, ui: &mut egui::Ui) {
        if self.inventory.is_none() { return; }
        let context = ui.ctx().clone(); let ctx = &context;
        let mut dashboard = self.management.dashboard;
        egui::Window::new(crate::language::tr("Server overview")).open(&mut dashboard).default_width(430.0).vscroll(true).show(ctx, |ui| {
            graph(ui,self);
            for server in &self.parked { graph(ui,server); }
        });
        self.management.dashboard = dashboard;
        let Some(session) = self.session.clone() else { return };
        let Some(snapshot) = &self.inventory else { return };
        let fresh = self.inventory_fresh(Instant::now());
        let mut tools = self.management.tools;
        let mut fetch = None;
        egui::Window::new(crate::language::tr("Guest operations")).open(&mut tools).vscroll(true).show(ctx, |ui| {
            let Some(g) = snapshot.guests.iter().find(|g| Some(&g.key) == self.selected.as_ref()) else {
                ui.label(crate::language::tr("Select a guest in Inventory."));
                return;
            };
            ui.heading(format!("{} {} · {} · {}", g.key.kind.label(),g.key.id,g.title(),g.node));
            let ready = !preferences::readonly() && self.work.is_none() && fresh
                && !self.activity.iter().any(|t| t.pending() && t.action.key == g.key)
                && snapshot.hosts.iter().any(|(n,s)| n == &g.node && s == "online");
            if !ready { ui.label(crate::language::tr("Wait for pending work or refresh the inventory.")); }
            ui.add_enabled_ui(ready, |ui| {
                let mut selected = None;
                ui.label(crate::language::tr("Snapshot name"));
                ui.text_edit_singleline(&mut self.management.name);
                let name = self.management.name.trim();
                if ui.add_enabled(!name.is_empty(), egui::Button::new(crate::language::tr("Create snapshot"))).clicked() {
                    selected = Some((if preferences::fr() { format!("Créer l’instantané {name}") } else { format!("Create snapshot {name}") }, Operation::Create(name.into())));
                }
                if ui.button(crate::language::tr("List snapshots")).clicked() { fetch = Some((g.key.clone(),g.node.clone())); }
                if let Some((key,node,names)) = &self.management.names && key == &g.key && node == &g.node {
                    if names.is_empty() { ui.label(crate::language::tr("No snapshots")); }
                    for name in names {
                        ui.horizontal(|ui| {
                            ui.label(name);
                            if ui.button(crate::language::tr("Restore")).clicked() {
                                selected = Some((if preferences::fr() { format!("Restaurer {name} et perdre les modifications ultérieures") } else { format!("Restore {name} and discard subsequent changes") }, Operation::Rollback(name.clone())));
                            }
                            if ui.button(crate::language::tr("Delete")).clicked() {
                                selected = Some((if preferences::fr() { format!("Supprimer définitivement l’instantané {name}") } else { format!("Permanently delete snapshot {name}") }, Operation::Delete(name.clone())));
                            }
                        });
                    }
                }
                ui.separator();
                ui.label(crate::language::tr("Backup storage ID"));
                ui.text_edit_singleline(&mut self.management.storage);
                let storage = self.management.storage.trim();
                if ui.add_enabled(!storage.is_empty(), egui::Button::new(crate::language::tr("Back up now"))).clicked() {
                    selected = Some((if preferences::fr() { format!("Sauvegarder sur {storage} en mode snapshot") } else { format!("Back up to {storage} in snapshot mode") }, Operation::Backup(storage.into())));
                }
                ui.separator();
                ui.label(crate::language::tr("Migration target"));
                for (target,state) in &snapshot.hosts {
                    if target == &g.node || state != "online" { continue; }
                    let running = g.status == "running";
                    let mode = match (running, g.key.kind, preferences::fr()) {
                        (false, _, true) => "hors ligne", (false, _, false) => "offline",
                        (_, Kind::Vm, true) => "en ligne", (_, Kind::Vm, false) => "online",
                        (_, _, true) => "redémarrage du conteneur", _ => "restart container",
                    };
                    if ui.add_enabled(running || g.status == "stopped", egui::Button::new(format!("{target} · {mode}"))).clicked() {
                        selected = Some((if preferences::fr() { format!("Migrer vers {target} ({mode})") } else { format!("Migrate to {target} ({mode})") }, Operation::Migrate(target.clone(),running)));
                    }
                }
                if let Some((label, op)) = selected {
                    self.management.pending = Some(Plan { key:g.key.clone(),node:g.node.clone(),title:g.title().into(),status:g.status.clone(),label,op });
                }
            });
        });
        self.management.tools = tools;
        if let Some((key,node)) = fetch {
            let client = session.client.clone();
            self.start_work(ctx, WorkKind::Console,crate::language::tr("Loading snapshots…"),move || {
                match client.snapshots(&node,api_kind(&key),key.id) {
                    Ok(list) => Response::SnapshotNames(key,node,list),
                    Err(e) if e.session_expired() => Response::SessionExpired,
                    Err(_) => Response::Failed(crate::language::tr("Cannot load snapshots. Check permissions.")),
                }
            });
        }
        let Some(plan) = self.management.pending.as_ref() else { return };
        let mut accept = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::new("guest-operation")).show(ctx, |ui| {
            ui.heading(&plan.label);
            ui.label(format!("{} · {} {} · {} · {}",self.workspace_label(),plan.key.kind.label(),plan.key.id,plan.title,plan.node));
            if matches!(plan.op, Operation::Rollback(_)) { ui.label(crate::language::tr("The guest may stop. Unsaved data will be lost.")); }
            cancel = ui.button(crate::language::tr("Cancel")).clicked();
            accept = ui.add_enabled(self.work.is_none(), egui::Button::new(crate::language::tr("Confirm"))).clicked();
        });
        if cancel || modal.should_close() { self.management.pending = None; return; }
        if !accept { return; }
        let Some(plan) = self.management.pending.take() else { return };
        let valid = !preferences::readonly() && self.inventory_fresh(Instant::now()) && self.inventory.as_ref().is_some_and(|s| {
            s.guests.iter().any(|g| g.key == plan.key && g.node == plan.node && g.status == plan.status && g.title() == plan.title)
            && s.hosts.iter().any(|(n,state)| n == &plan.node && state == "online")
            && match &plan.op {
                Operation::Migrate(target,_) => s.hosts.iter().any(|(n,state)| n == target && state == "online"),
                _ => true,
            }
        }) && !self.activity.iter().any(|t| t.pending() && t.action.key == plan.key);
        if !valid { self.notify(crate::language::tr("Guest or host state changed. Refresh first."), true); return; }
        let key = plan.key.clone();
        let node = plan.node.clone();
        if self.start_work(ctx,WorkKind::Power,crate::language::tr("Submitting task…"),move || {
            match session.client.operate(&node,api_kind(&key),key.id,plan.op) {
                Ok(upid) => Response::PowerAccepted(upid),
                Err(e) if e.session_expired() => Response::SessionExpired,
                Err(_) => Response::Failed(crate::language::tr("Task not confirmed. Check Proxmox tasks before retrying.")),
            }
        }) {
            self.management.names = None;
            self.management.submitting = Some(plan.label);
            self.submitting = Some(Confirmation {key:plan.key,title:plan.title,node:plan.node,power:Power::Management});
        }
    }
}
