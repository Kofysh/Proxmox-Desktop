mod health;
mod labels;
use labels::label as local;
pub(crate) mod pbs;
use super::*;
mod resources;
pub(crate) use resources::Resources;
use pve::{MachineKind, admin::{ACTIONS, Action, Plan, Values}};
use serde_json::{Value, json};

#[derive(Default)]
pub(super) struct Administration {
    resources: Resources,
    step: usize,
    hardware: Hardware,
    selection: usize,
    load_view: bool,
    inputs: Values,
    filter: String,
    search: String,
    review: Option<Plan>,
    confirmation: String,
    result: Option<Value>,
    error: Option<String>,
    last_task: Option<(String, String)>,
    offset: usize,
}

#[derive(Default)]
struct Hardware {
    storage: String,
    size: u32,
    bridge: String,
    tag: u16,
    firewall: bool,
    ipv4: String,
    gateway: String,
    image: String,
}

fn identifier(value: &str) -> bool {
    !value.is_empty() && value.len() <= 64 && value.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c,b'-'|b'_'|b'.'))
}

impl Hardware {
    fn network(&self, lxc: bool) -> Option<String> {
        if !identifier(&self.bridge) || self.tag > 4094 { return None; }
        let mut line = if lxc {
            let ip = self.ipv4.trim();
            if !matches!(ip,"dhcp"|"manual") {
                let (addr,bits) = ip.split_once('/')?;
                addr.parse::<std::net::Ipv4Addr>().ok()?;
                if bits.parse::<u8>().ok()? > 32 { return None; }
            }
            let mut nic = format!("name=eth0,bridge={},ip={ip}",self.bridge);
            if !self.gateway.is_empty() {
                if matches!(ip,"dhcp"|"manual") { return None; }
                let gw = self.gateway.parse::<std::net::Ipv4Addr>().ok()?;
                nic.push_str(&format!(",gw={gw}"));
            }
            nic
        } else { format!("virtio,bridge={}",self.bridge) };
        if self.tag > 0 { line.push_str(&format!(",tag={}",self.tag)); }
        if self.firewall { line.push_str(",firewall=1"); }
        Some(line)
    }

    fn controls(&mut self, ui: &mut egui::Ui, values: &mut Values, lxc: bool, disk:bool, network:bool, media:bool) -> bool {
        let mut changed = false;
        ui.group(|ui| {
            if disk {
            ui.horizontal_wrapped(|ui| {
                ui.label(local("Stockage"));
                ui.add(egui::TextEdit::singleline(&mut self.storage).desired_width(125.).hint_text("local-lvm"));
                ui.add(egui::DragValue::new(&mut self.size).range(1..=1048576).suffix(" Gio"));
                if ui.add_enabled(identifier(&self.storage) && self.size > 0,egui::Button::new(local("Définir le disque"))).clicked() {
                    values.insert(if lxc { "rootfs" } else { "scsi0" }.into(),format!("{}:{}",self.storage,self.size));
                    changed = true;
                }
            });
            }
            if media {
            ui.horizontal_wrapped(|ui| {
                ui.label(if lxc {local("Modèle")} else {local("Image ISO")});
                ui.add(egui::TextEdit::singleline(&mut self.image).hint_text(if lxc {"local:vztmpl/debian.tar.zst"} else {"local:iso/debian.iso"}));
                if ui.add_enabled(!self.image.is_empty() && !self.image.contains(','), egui::Button::new(local("Utiliser"))).clicked() {
                    if lxc { values.insert("ostemplate".into(),self.image.clone()); }
                    else { values.insert("ide2".into(),format!("{},media=cdrom",self.image)); }
                    changed = true;
                }
            });
            }
            if network {
            ui.horizontal_wrapped(|ui| {
                ui.label("Bridge");
                ui.add(egui::TextEdit::singleline(&mut self.bridge).desired_width(90.).hint_text("vmbr0"));
                ui.label(local("VLAN (0 = aucun)"));
                ui.add(egui::DragValue::new(&mut self.tag).range(0..=4094));
                ui.checkbox(&mut self.firewall,local("Pare-feu"));
            });
            if lxc {
                ui.horizontal_wrapped(|ui| {
                    ui.label("IPv4");
                    ui.add(egui::TextEdit::singleline(&mut self.ipv4).hint_text(local("dhcp ou adresse/CIDR")).desired_width(155.));
                    ui.label(local("Passerelle"));
                    ui.add(egui::TextEdit::singleline(&mut self.gateway).desired_width(115.));
                });
            }
            let network = self.network(lxc);
            if ui.add_enabled(network.is_some(),egui::Button::new(local("Définir net0"))).clicked()
                && let Some(nic) = network {
                values.insert("net0".into(),nic);
                changed = true;
            }
            }
        });
        changed
    }
}

fn caption(key: &str) -> &str {
    local(match key {
        "file" => "Fichier local", "content" => "Contenu",
        "node" => "Nœud", "guest" => "Machine", "vmid" => "ID de la machine",
        "newid" => "Nouvel ID", "name" => "Nom", "memory" => "RAM (Mio)",
        "cores" => "Cœurs", "sockets" => "Sockets", "swap" => "Swap (Mio)",
        "hostname" => "Nom d’hôte", "ostemplate" => "Modèle ou archive",
        "storage" => "Stockage", "target" => "Destination", "rootfs" => "Volume racine",
        "timeframe" => "Période", "userid" => "Utilisateur", "enable" => "Activer",
        "description" => "Description", "onboot" => "Démarrage automatique",
        "snapname" => "Snapshot", "iface" => "Interface", "pool" => "Pool",
        "size" => "Taille", "disk" => "Disque", "service" => "Service",
        "path" => "Chemin", "gateway" => "Passerelle", "schedule" => "Calendrier",
        "command" => "Commande", "upid" => "Identifiant de tâche",
        "unprivileged" => "Non privilégié", "archive" => "Archive",
        _ => key,
    })
}

fn hint(key: &str, lxc: bool) -> &'static str {
    match key {
        "file" => local("Glissez un fichier ou saisissez son chemin"),
        "vmid" | "newid" => "101",
        "memory" => "2048",
        "cores" => "2",
        "rootfs" | "scsi0" => "local-lvm:32",
        "ide2" => "local:iso/debian.iso,media=cdrom",
        "ostemplate" => "local:vztmpl/debian.tar.zst",
        "archive" => "backup:backup/vzdump-qemu-….vma.zst",
        "net0" if lxc => "name=eth0,bridge=vmbr0,ip=dhcp",
        "net0" => "virtio,bridge=vmbr0",
        "userid" => "nom@pve",
        "size" => "+10G", "schedule" => "daily",
        "cidr" => "192.0.2.10/24",
        "target" => "pve02", "path" => "/vms/101",
        "bridge_ports" => "eno1", "disk" => "scsi0",
        _ => "",
    }
}

fn display(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "—".into(),
        _ => value.to_string(),
    }
}

fn redact(value: &mut Value) {
    match value {
        Value::Object(obj) => for (key, v) in obj {
            let k = key.to_ascii_lowercase();
            if ["password","secret","ticket","private-key","fingerprint-key","sshkeys"].iter().any(|part| k.contains(part))
                || matches!(k.as_str(), "key" | "token" | "product-key") {
                *v = Value::String("••••".into());
            } else { redact(v); }
        },
        Value::Array(rows) => rows.iter_mut().for_each(redact),
        _ => {}
    }
}

fn render_object(ui: &mut egui::Ui, value: &Value) {
    if let Some(obj) = value.as_object() {
        egui::Grid::new(ui.id().with("properties")).striped(true).num_columns(2).show(ui, |ui| {
            for (key, v) in obj {
                ui.strong(caption(key));
                ui.add(egui::Label::new(display(v)).wrap().selectable(true));
                ui.end_row();
            }
        });
    } else { ui.label(display(value)); }
}

fn history(ui: &mut egui::Ui, rows: &[Value]) {
    if rows.len() < 2 || rows.first().and_then(|r| r.get("time")).is_none() { return; }
    for (field,title,scale,unit) in [
        ("cpu","Processeur",100.0,"%"),
        ("mem","Mémoire",1.0/1073741824.0,"Gio"),
        ("memused","Mémoire",1.0/1073741824.0,"Gio"),
        ("used","Utilisation",1.0/1073741824.0,"Gio"),
        ("netin","Réception",1.0/1048576.0,"Mio/s"),
        ("netout","Émission",1.0/1048576.0,"Mio/s"),
        ("diskread","Lecture",1.0/1048576.0,"Mio/s"),
        ("diskwrite","Écriture",1.0/1048576.0,"Mio/s"),
    ] {
        let series: Vec<_> = rows.iter().map(|r| r[field].as_f64().map(|v| v*scale)).collect();
        let Some(last) = series.iter().rev().flatten().next() else { continue; };
        let peak = series.iter().flatten().copied().fold(0.0_f64,f64::max);
        ui.label(format!("{}   {last:.2} {unit}     ·     Max. {peak:.2} {unit}",local(title)));
        let (rect,_) = ui.allocate_exact_size(egui::vec2(ui.available_width(),56.),egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect,4,ui.visuals().faint_bg_color);
        let mut previous = None;
        for (index,sample) in series.iter().enumerate() {
            let at = sample.map(|v| egui::pos2(
                rect.left()+rect.width()*index as f32/(series.len()-1) as f32,
                rect.bottom()-3.-(rect.height()-6.)*(v/peak.max(0.00001)).clamp(0.,1.) as f32,
            ));
            if let (Some(a),Some(b)) = (previous,at) {
                painter.line_segment([a,b],egui::Stroke::new(1.7_f32,egui::Color32::from_rgb(235,114,52)));
            }
            previous = at;
        }
    }
}

fn render_result(ui: &mut egui::Ui, result: &Value, filter: &mut String, offset: &mut usize) {
    let Some(rows) = result.as_array() else { return render_object(ui, result); };
    history(ui, rows);
    if ui.add(egui::TextEdit::singleline(filter).hint_text(local("Filtrer les résultats"))).changed() {
        *offset = 0;
    }
    let needle = filter.to_lowercase();
    let filtered: Vec<_> = if needle.is_empty() {Vec::new()} else {
        rows.iter().filter(|row| display(row).to_lowercase().contains(&needle)).collect()
    };
    let count=if needle.is_empty(){rows.len()}else{filtered.len()};
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{} {}", count, tr("results")));
        if ui.add_enabled(*offset > 0, egui::Button::new(local("Précédent"))).clicked() { *offset = offset.saturating_sub(40); }
        if ui.add_enabled(*offset + 40 < count, egui::Button::new(local("Suivant"))).clicked() { *offset += 40; }
    });
    let keys = ["vmid","id","name","node","status","type","hostname","title","target","storage","volid","iface","userid","groupid","roleid","service","sid","path","devpath","model","time","cpu","mem","total","used","avail","action","comment","text","t","upid"];
    for i in *offset..count.min(*offset+40) {
        let row=if needle.is_empty(){&rows[i]}else{filtered[i]};
        let title = keys.iter().filter_map(|k| row.get(k)).filter(|v| !v.is_null())
            .take(6).map(display).collect::<Vec<_>>().join("    ·    ");
        let title = if title.is_empty() { display(row) } else { title };
        egui::CollapsingHeader::new(title.chars().take(170).collect::<String>())
            .id_salt(("row",i)).show(ui, |ui| render_object(ui,row));
    }
}

impl Administration {
    fn choose(&mut self, index: usize) {
        let task = self.last_task.take();
        let resources = std::mem::take(&mut self.resources);
        let same_kind = ACTIONS[self.selection].guest_type() == ACTIONS[index].guest_type();
        let guest = self.inputs.get("guest").cloned();
        let node = self.inputs.get("node").cloned();
        *self = Self { resources, selection: index, last_task: task, load_view: !ACTIONS[index].writes(), ..Self::default() };
        if ACTIONS[index].category != "HA" && let Some(node) = node {
            self.inputs.insert("node".into(),node);
        }
        if same_kind && let Some(id) = guest { self.inputs.insert("guest".into(),id); }
        self.hardware.size = 32;
        self.hardware.ipv4 = "dhcp".into();
    }

    pub fn create_guest(&mut self, kind: backend::Kind) {
        let (category, label) = match kind {
            backend::Kind::Vm => ("VM", "Créer une VM"),
            backend::Kind::Container => ("LXC", "Créer un conteneur"),
        };
        if let Some(index) = ACTIONS.iter().position(|a| a.category == category && a.label == label) {
            self.choose(index);
            self.inputs.remove("guest");
        }
    }

    pub fn guest(&mut self, node: &str, key: &GuestKey) {
        let category = key.kind.label();
        let label = if key.kind == backend::Kind::Vm { "Matériel et options" } else { "Configuration" };
        if let Some(index) = ACTIONS.iter().position(|a| a.category == category && a.label == label) {
            self.choose(index);
        } else { return; }
        self.inputs.insert("node".into(),node.into());
        self.inputs.insert("guest".into(),key.id.to_string());
    }

    pub fn dismiss(&mut self) {
        self.confirmation.clear();
        self.review = None;
    }

    fn invalidate(&mut self) {
        self.result = None;
        self.error = None;
        self.review = None;
        self.confirmation.clear();
        self.offset = 0;
        self.filter.clear();
    }

    fn fields(&mut self, ui: &mut egui::Ui, action: &Action, inventory: &Snapshot) {
        let mut changed = false;
        let create = matches!(action.label,"Créer une VM"|"Créer un conteneur");
        if create {
            ui.horizontal_wrapped(|ui| {
                for (i,key) in ["1 · General","2 · CPU & RAM","3 · Disks & media","4 · Network","5 · Review"].iter().enumerate() {
                    if ui.selectable_label(self.step==i,tr(key)).clicked() { self.step=i; self.dismiss(); }
                }
            });
        }
        let disk = (create && self.step==2) || action.label=="Disques et lecteurs";
        let network = (create && self.step==3) || matches!(action.label,"Cartes réseau"|"Réseau et DNS");
        if disk || network {
            changed = self.hardware.controls(ui,&mut self.inputs,action.category == "LXC",disk,network,disk);
        }
        if create && self.step == 4 {
            for (key,value) in &self.inputs {
                if !value.is_empty() { ui.label(format!("{}   {value}", caption(key))); }
            }
        }
        for f in &action.fields {
            let key = f.name;
            if create && self.step != match key {
                "cores"|"memory"|"cpu"|"sockets"|"swap" => 1,
                "ide2"|"rootfs"|"ostemplate"|"scsi0"|"virtio0"|"sata0"|"boot"|"scsihw" => 2,
                "net0"|"nameserver"|"searchdomain"|"ssh-public-keys" => 3,
                _ => 0,
            } { continue; }
            let node = self.inputs.get("node").cloned().unwrap_or_default();
            let value = self.inputs.entry(key.to_string()).or_default();
            let before = value.clone();
            if key == "file" && ui.is_enabled()
                && let Some(path) = ui.ctx().input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
                && let Some(text) = path.to_str() {
                *value = text.to_owned();
            }
            let mut options = Vec::new();
            if key == "node" || key == "target" {
                for (n,status) in &inventory.hosts {
                    if key == "target" && n == &node { continue; }
                    options.push((n.clone(), format!("{n} · {status}")));
                }
            } else if key == "guest" {
                for g in &inventory.guests {
                    if g.node == node && (g.key.kind == backend::Kind::Vm) == (action.guest_type() == Some(MachineKind::Qemu)) {
                        options.push((g.key.id.to_string(), format!("{} · {} · {}",g.key.id,g.title(),g.status)));
                    }
                }
            } else if !f.options.is_empty() {
                options.extend(f.options.split(',').map(|s| (s.to_string(),match s {
                    "0" => local("Non").into(), "1" => local("Oui").into(), "hour" => "1 h".into(),
                    "day" => "24 h".into(), "week" => local("7 jours").into(), "month" => local("1 mois").into(),
                    "year" => local("1 an").into(), _ => s.to_owned(),
                })));
            }
            if key == "node" && action.category != "HA" && value.is_empty() && let Some((n,_)) = options.first() { *value = n.clone(); }
            ui.horizontal_wrapped(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(155., 30.), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_width(155.);
                    ui.add(egui::Label::new(format!("{}{}",caption(key),if f.required {" *"} else {""})).truncate()).on_hover_text(key);
                });
                if key=="proto" && action.category=="Pare-feu" {
                    egui::ComboBox::from_id_salt("protocol").selected_text(if value.is_empty() {"Any"}else{value.as_str()}).show_ui(ui,|ui|{
                        for option in ["","tcp","udp","icmp","icmpv6","sctp","esp","ah","gre"] {
                            ui.selectable_value(value,option.to_owned(),if option.is_empty() {"Any"} else {option});
                        }
                    });
                } else if matches!(key, "node"|"guest"|"target") || !f.options.is_empty() {
                    let text = options.iter().find(|(k,_)| k == value).map(|(_,s)|s.clone()).unwrap_or_else(||local("Sélectionner").into());
                    egui::ComboBox::from_id_salt(key).width(210.).selected_text(text).show_ui(ui, |ui| {
                        if !f.required { ui.selectable_value(value,String::new(),local("Par défaut")); }
                        for (v,s) in options { ui.selectable_value(value,v,s); }
                    });
                } else {
                    ui.add(egui::TextEdit::singleline(value).desired_width(295.).hint_text(hint(key,action.category == "LXC")));
                }
            });
            if *value != before {
                changed = true;
                if key == "node" {
                    self.inputs.remove("guest");
                    self.inputs.remove("target");
                }
                self.load_view = !action.writes() && matches!(key, "node" | "guest" | "timeframe");
            }
        }
        if create {
            ui.horizontal(|ui|{
                if ui.add_enabled(self.step>0,egui::Button::new(tr("Previous"))).clicked() { self.step-=1;self.dismiss(); }
                if ui.add_enabled(self.step<4,egui::Button::new(tr("Next"))).clicked() { self.step+=1;self.dismiss(); }
            });
        }
        if changed { self.invalidate(); }
    }

    pub(crate) fn quick_list(&mut self, ui: &mut egui::Ui) -> bool {
        let mut next = None;
        egui::CollapsingHeader::new(tr("Quick access")).id_salt("quick_access_inline")
            .default_open(false).show(ui, |ui| {
                for (section, categories) in [
                    ("Infrastructure", &["Datacenter", "Cluster", "Nœuds", "VM", "LXC"][..]),
                    ("Management", &["Stockage", "Disques", "Réseau", "SDN", "Sauvegardes", "Accès", "Pare-feu"][..]),
                    ("Monitoring", &["HA", "Réplication", "Ceph", "Mises à jour", "Tâches", "Matériel", "Notifications"][..]),
                ] {
                    ui.weak(tr(section));
                    for category in categories {
                        if let Some(index) = ACTIONS.iter().position(|a| a.category == *category) {
                            if crate::view::navigation_action(ui, local(category), ACTIONS[self.selection].category == *category) {
                                next = Some(index);
                            }
                        }
                    }
                }
            });
        if let Some(index) = next { self.choose(index); true } else { false }
    }

    pub(crate) fn quick_menu(&mut self, ui: &mut egui::Ui) -> bool {
        let mut next = None;
        ui.menu_button(tr("Quick access"), |ui| {
            egui::ScrollArea::vertical().id_salt("quick_access_popup").max_height(380.0).show(ui, |ui| {
            for (section, categories) in [
                ("Infrastructure", &["Datacenter", "Cluster", "Nœuds", "VM", "LXC"][..]),
                ("Management", &["Stockage", "Disques", "Réseau", "SDN", "Sauvegardes", "Accès", "Pare-feu"][..]),
                ("Monitoring", &["HA", "Réplication", "Ceph", "Mises à jour", "Tâches", "Matériel", "Notifications"][..]),
            ] {
                ui.strong(tr(section));
                for category in categories {
                    if let Some(index) = ACTIONS.iter().position(|a| a.category == *category) {
                        if ui.button(local(category)).clicked() { next = Some(index); ui.close(); }
                    }
                }
                ui.separator();
            }
            });
        });
        if let Some(index) = next { self.choose(index); true } else { false }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        let mut next = None;
        let active = &ACTIONS[self.selection];
        crate::view::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Category"));
                egui::ComboBox::from_id_salt("admin_category").selected_text(local(active.category)).width(180.0).height(280.0).show_ui(ui, |ui| {
                    let mut last = "";
                    for (index, a) in ACTIONS.iter().enumerate() {
                        if last == a.category { continue; }
                        last = a.category;
                        if ui.selectable_label(active.category == a.category, local(a.category)).clicked() { next = Some(index); }
                    }
                });
                ui.menu_button(local(active.label), |ui| {
                    egui::ScrollArea::vertical().id_salt("admin_operation_menu").max_height(380.0).show(ui, |ui| {
                        for writes in [false, true] {
                            ui.strong(tr(if writes { "Changes" } else { "Read operations" }));
                            for (index, a) in ACTIONS.iter().enumerate() {
                                if a.category == active.category && a.writes() == writes {
                                    if ui.selectable_label(index == self.selection, local(a.label)).clicked() {
                                        next = Some(index); ui.close();
                                    }
                                }
                            }
                            ui.separator();
                        }
                    });
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(tr("Search operations")).desired_width(245.0));
                if !self.search.is_empty() && ui.button("×").clicked() { self.search.clear(); }
                if let Some((node, upid)) = self.last_task.clone() && ui.button(local("Journal de la dernière tâche")).clicked() {
                    self.choose(ACTIONS.iter().position(|a| a.category == "Tâches" && a.label == "Journal").unwrap());
                    self.inputs.insert("node".into(), node);
                    self.inputs.insert("upid".into(), upid);
                }
            });
            let needle = self.search.trim().to_lowercase();
            if !needle.is_empty() {
                egui::ScrollArea::vertical().id_salt("admin_search_results").max_height(200.0).show(ui, |ui| {
                    for (index, a) in ACTIONS.iter().enumerate() {
                        let title = format!("{} · {}", local(a.category), local(a.label));
                        if title.to_lowercase().contains(&needle) && ui.selectable_label(index == self.selection, title).clicked() {
                            next = Some(index);
                        }
                    }
                });
            }
        });
        if let Some(index) = next { self.choose(index); self.search.clear(); }
    }

    pub fn history_entry(&self, value: &Value) -> Option<Activity> {
        let upid = value.as_str()?.strip_prefix("UPID:")?;
        let node = upid.split(':').next()?.to_string();
        let action = &ACTIONS[self.selection];
        let id = ["newid", "guest", "vmid"].iter().find_map(|k| self.inputs.get(*k)?.parse::<u64>().ok())?;
        let kind = if action.category == "LXC" || action.guest_type() == Some(MachineKind::Lxc) || action.label.ends_with("LXC") {
            backend::Kind::Container
        } else { backend::Kind::Vm };
        Some(Activity {
            operation: Some(action.label.into()),
            action: Confirmation { key: GuestKey {kind,id}, title: format!("{} · {id}",action.category),node,power:Power::Management },
            upid: value.as_str()?.into(), status:"Submitted".into(),exit_status:None,refresh_failed:false,
        })
    }

    pub fn complete(&mut self, result: Result<Value,String>) {
        self.invalidate();
        match result {
            Err(message) => self.error = Some(message),
            Ok(mut value) => {
                if let Some(upid) = value.as_str().filter(|v| v.starts_with("UPID:"))
                    && let Some(node) = upid.split(':').nth(1) {
                    self.last_task = Some((node.into(),upid.into()));
                }
                redact(&mut value);
                self.result = Some(value);
            }
        }
    }
}

impl Desktop {
    pub fn administration(&mut self, ui: &mut egui::Ui) {
        let Some(snapshot) = self.inventory.as_ref() else { return; };
        let available = self.work.is_none();
        let origin = self.workspace_label();
        let writable = self.session.is_some() && !self.demo && !preferences::readonly()
            && self.inventory_fresh(Instant::now()) && self.confirmation.is_none() && self.management.pending.is_none();
        let state = &mut self.admin;
        let mut send = None;
        let mut discover = None;
        egui::ScrollArea::vertical().id_salt("native_admin").show(ui, |ui| {
            ui.add_enabled_ui(available, |ui| state.menu(ui));
            let action = &ACTIONS[state.selection];
            ui.separator();
            ui.heading(format!("{}   /   {}",local(action.category),local(action.label)));
            ui.small(&origin);
            if state.selection == 0 && state.result.is_none() && state.error.is_none() && self.demo {
                state.result = Some(Value::Array(snapshot.guests.iter().map(|g| json!({
                    "vmid":g.key.id,"name":g.title(),"node":g.node,"status":g.status,"type":g.key.kind.label()
                })).collect()));
            }
            if self.demo { ui.label(local("Démonstration · aucune requête envoyée au serveur.")); }
            crate::view::card(ui, |ui| {
              ui.add_enabled_ui(available, |ui| {
                let creation = matches!(action.label,"Créer une VM"|"Créer un conteneur");
                if creation && let Some(n) = snapshot.hosts.first() {
                    state.inputs.entry("node".into()).or_insert_with(||n.0.clone());
                }
                if let Some(node)=state.inputs.get("node").cloned().filter(|n|!n.is_empty())
                    && matches!(action.category,"VM"|"LXC"|"Stockage"|"Disques") {
                    let automatic = creation && state.resources.node!=node;
                    if ui.button(tr("Discover resources")).clicked() || automatic { discover=Some(node); }
                    state.suggest(ui,action);
                }
                state.fields(ui, action, snapshot);
              });
            });
            let plan = action.plan(&state.inputs);
            let mut invalid = false;
            if action.writes() && action.guest_type().is_some() && self.activity.iter().any(|t| {
                t.pending() && state.inputs.get("guest") == Some(&t.action.key.id.to_string())
            }) {
                invalid = true;
                ui.label(local("Une tâche est déjà en cours pour cette machine."));
            }
            if let Some(kind) = action.guest_type() {
                invalid |= !snapshot.guests.iter().any(|g| {
                    state.inputs.get("node") == Some(&g.node)
                        && state.inputs.get("guest") == Some(&g.key.id.to_string())
                        && (kind == MachineKind::Qemu) == (g.key.kind == backend::Kind::Vm)
                });
            }
            if matches!(action.category,"HA"|"Ceph"|"Cluster") && action.writes() {
                ui.label(local("Une opération sur le cluster peut affecter plusieurs machines."));
            }
            if action.writes() && !writable { ui.label(local("Modifications indisponibles · vérifiez le mode et l’état de l’inventaire.")); }
            if let Err(message) = &plan { ui.weak(message); }
            let ready = !matches!(action.label,"Créer une VM"|"Créer un conteneur") || state.step==4;
            let can_run = ready && available && !invalid && (!action.writes() || writable) && plan.is_ok();
            if !writable || invalid { state.review = None; state.confirmation.clear(); }
            let auto = state.load_view && !self.demo && can_run && !action.writes();
            if let Some(review) = state.review.clone() {
                ui.group(|ui| {
                    ui.strong(format!("{} · {}",origin,review.target()));
                    for (key,value) in review.values() { ui.label(format!("{} = {}",caption(key),value)); }
                    if matches!(action.category,"Réseau"|"Pare-feu"|"SDN"|"Nœuds") {
                        ui.label(local("Cette opération peut couper votre accès au serveur."));
                    }
                    if review.removal() { ui.colored_label(egui::Color32::LIGHT_RED,local("Suppression potentiellement irréversible.")); }
                    if action.category=="Disques" {
                        ui.colored_label(egui::Color32::LIGHT_RED,tr("Data on the selected disks will be lost. Verify each device path."));
                    }
                    let check = state.inputs.get("devices").or_else(||state.inputs.get("device")).or_else(||state.inputs.get("guest")).or_else(||state.inputs.get("vmid"))
                        .or_else(||state.inputs.get("node").filter(|_| review.target().starts_with("nodes/")))
                        .cloned().unwrap_or_else(||"CONFIRMER".into());
                    ui.label(if preferences::fr(){format!("Saisissez « {check} » pour autoriser cette opération.")}else{format!("Type {check} to confirm this operation.")});
                    ui.text_edit_singleline(&mut state.confirmation);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(can_run && state.confirmation == check && plan.as_ref().ok() == Some(&review),
                            egui::Button::new(local("Confirmer"))).clicked() { send = Some(review); }
                        if ui.button(local("Annuler")).clicked() { state.invalidate(); }
                    });
                });
            } else if (ui.add_enabled(can_run, crate::view::primary(if action.writes() { local("Vérifier les changements") } else { local("Consulter") })).clicked() || auto)
                && let Ok(plan) = plan {
                state.invalidate();
                if action.writes() { state.review = Some(plan); }
                else { send = Some(plan); }
            }
            if let Some(err) = &state.error { ui.colored_label(egui::Color32::LIGHT_RED,err); }
            if let Some(data) = &state.result {
                ui.separator();
                if action.writes() { ui.strong("Requête acceptée par le serveur."); }
                if action.label=="SMART" { health::status(ui,data); }
                if !data.is_null() { render_result(ui, data, &mut state.filter, &mut state.offset); }
            }
        });
        if let Some(node)=discover && send.is_none() {
            if self.demo { state.discovered(Resources::demo(node)); }
            else if let Some(session)=self.session.clone() {
                self.start_work(ui.ctx(),WorkKind::Admin,tr("Discover resources"),move || Response::Resources(Resources::load(&session.client,node)));
            }
            return;
        }
        if let Some(plan) = send {
            state.load_view = false;
            state.invalidate();
            if self.demo {
                if state.selection == 0 {
                    state.result = Some(Value::Array(snapshot.guests.iter().map(|g| json!({
                        "vmid":g.key.id,"name":g.title(),"node":g.node,"status":g.status,"type":g.key.kind.label()
                    })).collect()));
                } else { state.error = Some(local("Connectez un serveur pour consulter ces données.").into()); }
                return;
            }
            let Some(session) = self.session.clone() else { return; };
            let write = plan.writes();
            if write && !writable { return; }
            let transfer = pve::Transfer::default();
            if plan.values().contains_key("file") { self.transfer = Some(transfer.clone()); }
            self.start_work(ui.ctx(), WorkKind::Admin, "Administration…", move || {
                let result = match session.client.administer_with_transfer(&plan, !preferences::readonly(), &transfer) {
                    Err(_) if transfer.cancelled() => Err(tr("Transfer cancelled. Check the destination.").into()),
                    Ok(value) => Ok(value),
                    Err(e) if e.session_expired() => return Response::SessionExpired,
                    Err(pve::Error::Http(s)) if s.as_u16() == 403 => Err(local("Permissions insuffisantes pour cette opération.").into()),
                    Err(pve::Error::Http(s)) if s.as_u16() == 400 => Err(local("Paramètres refusés par le serveur. Vérifiez les valeurs et formats.").into()),
                    Err(e) => Err(format!("{e} · vérifiez l’état du serveur avant de réessayer.")),
                };
                Response::Admin(result,write)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simulate_all_admin_forms() {
        let ctx=egui::Context::default();
        let demo=backend::demo();
        let mut state=Administration::default();
        for (i,a) in ACTIONS.iter().enumerate() {
            state.choose(i);
            assert!(state.review.is_none());
            assert!(!state.load_view || !a.writes());
            assert!(!local(a.category).is_empty() && !local(a.label).is_empty());
            let _=ctx.run(egui::RawInput::default(),|ctx|{
                egui::Window::new("Preview").show(ctx,|ui|{
                    state.fields(ui,a,&demo);
                });
            });
        }
    }

    #[test]
    fn creation_buttons_select_the_correct_wizard_without_submitting() {
        let mut state = Administration::default();
        for (kind, label) in [(backend::Kind::Vm, "Créer une VM"), (backend::Kind::Container, "Créer un conteneur")] {
            state.create_guest(kind);
            assert_eq!(ACTIONS[state.selection].label, label);
            assert_eq!(state.step, 0);
            assert!(!state.load_view && state.review.is_none());
        }
    }

    #[test]
    fn builds_guest_network_without_injected_properties() {
        let mut config = Hardware { bridge:"vmbr0".into(),tag:10,firewall:true,ipv4:"dhcp".into(),..Hardware::default() };
        assert_eq!(config.network(true).unwrap(),"name=eth0,bridge=vmbr0,ip=dhcp,tag=10,firewall=1");
        assert_eq!(config.network(false).unwrap(),"virtio,bridge=vmbr0,tag=10,firewall=1");
        config.ipv4 = "10.0.0.5/48".into();
        assert!(config.network(true).is_none());
        config.bridge = "vmbr0,rate=500".into();
        assert!(config.network(false).is_none());
    }

    #[test]
    fn clears_confirmation_and_sensitive_results() {
        let mut value = json!([{"password":"secret","nested":{"ticket":"secret"},"name":"pve"}]);
        redact(&mut value);
        assert!(!value.to_string().contains("secret"));
        let mut state = Administration::default();
        state.confirmation = "101".into();
        state.result = Some(value);
        state.choose(1);
        assert!(state.confirmation.is_empty() && state.result.is_none());
    }
}
