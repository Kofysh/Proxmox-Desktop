use super::*;

#[derive(Default,Clone)]
pub(crate) struct Resources {
    pub node: String,
    pub next: String,
    pub storage: Vec<(String,String)>,
    pub unused: Vec<String>,
    pub bridges: Vec<String>,
    pub media: Vec<String>,
    pub pci: Vec<String>,
    pub partial: bool,
}

impl Resources {
    pub fn demo(node: String) -> Self {
        Self {
            node, next:"900".into(),
            storage:vec![("local".into(),"iso,vztmpl,backup".into()),("local-lvm".into(),"images,rootdir".into())],
            unused:vec!["/dev/sdb".into(),"/dev/sdc".into()],
            bridges:vec!["vmbr0".into(),"vmbr1".into()],
            media:vec!["local:iso/debian.iso".into(),"local:vztmpl/debian.tar.zst".into()],
            pci:vec!["0000:03:00.0".into()],partial:false,
        }
    }

    pub fn load(client:&pve::Client,node:String)->Self {
        let mut data = Self {node:node.clone(),..Self::default()};
        let get = |category:&str,label:&str,storage:&str,content:&str| {
            let action = ACTIONS.iter().find(|a| a.category==category && a.label==label && !a.writes())?;
            let input = Values::from([("node".into(),node.clone()),("storage".into(),storage.into()),("content".into(),content.into())]);
            client.administer(&action.plan(&input).ok()?,false).ok()
        };
        data.next = get("Datacenter","Prochain identifiant","","").map(|v| display(&v)).unwrap_or_default();
        let mut list = |category:&str,label:&str,storage:&str,content:&str| {
            if let Some(Value::Array(rows)) = get(category,label,storage,content) { rows }
            else { data.partial = true; Vec::new() }
        };
        for s in list("Stockage","Utilisation","","") {
            if s["active"] == 0 || s["enabled"] == 0 { continue; }
            if let (Some(name),Some(types)) = (s["storage"].as_str(),s["content"].as_str()) {
                data.storage.push((name.into(),types.into()));
                for kind in ["iso","vztmpl"] {
                    if types.split(',').any(|t| t == kind) {
                        for file in list("Stockage","Contenu",name,kind) {
                            if let Some(id) = file["volid"].as_str() { data.media.push(id.into()); }
                        }
                    }
                }
            }
        }
        for row in list("Réseau","Interfaces","","") {
            if matches!(row["type"].as_str(),Some("bridge"|"OVSBridge")) && let Some(n) = row["iface"].as_str() {
                data.bridges.push(n.into());
            }
        }
        for row in list("Disques","Disques inutilisés","","") {
            if let Some(dev)=row["devpath"].as_str() {data.unused.push(dev.to_owned());}
        }
        for row in list("Matériel","Périphériques PCI","","") {
            if let Some(id) = row["id"].as_str() { data.pci.push(id.into()); }
        }
        data
    }
}

fn action(category:&str,label:&str)->usize {
    ACTIONS.iter().position(|a| a.category==category && a.label==label).expect("unknown navigation target")
}

impl Administration {
    pub fn demo_wizard(&mut self) {
        self.open_for("VM","Créer une VM","pve-north");
        self.step=2;
        self.hardware.storage="local-lvm".into();
        self.hardware.image="local:iso/debian.iso".into();
        self.inputs.insert("vmid".into(),"900".into());
        self.inputs.insert("name".into(),"test-debian".into());
        self.inputs.insert("cores".into(),"2".into());
        self.inputs.insert("memory".into(),"2048".into());
        self.discovered(Resources::demo("pve-north".into()));
    }

    fn open_for(&mut self,category:&str,label:&str,node:&str) {
        self.choose(action(category,label));
        self.inputs.insert("node".into(),node.into());
        self.inputs.remove("guest");
    }

    fn migrate_to(&mut self, snapshot:&Snapshot, key:&GuestKey, target:&str) {
        let Some(g)=snapshot.guests.iter().find(|g| &g.key==key) else { return };
        if g.node == target || !snapshot.hosts.iter().any(|(n,s)| n==target && s=="online") {return;}
        self.open_for(key.kind.label(),"Migrer",&g.node);
        self.inputs.insert("guest".into(),key.id.to_string());
        self.inputs.insert("target".into(),target.into());
        if g.status=="running" {
            self.inputs.insert(if key.kind == backend::Kind::Vm {"online"} else {"restart"}.into(),"1".into());
        }
    }

    pub(crate) fn tree(&mut self,ui:&mut egui::Ui,snapshot:&Snapshot) {
        ui.separator();
        if ui.button("Datacenter").on_hover_text(tr("Resources")).clicked() { self.choose(0); }
        egui::ScrollArea::vertical().id_salt("physical-tree").max_height((ui.available_height()-94.).max(60.)).show(ui,|ui|{
            for (name,status) in &snapshot.hosts {
                let r=egui::CollapsingHeader::new(format!("{} {name}",if status=="online"{"●"}else{"○"}))
                    .id_salt(("host",name)).default_open(true).show(ui,|ui|{
                    if ui.small_button(tr("Summary")).clicked() { self.open_for("Nœuds","Résumé",name); }
                    if ui.small_button(tr("Storage")).clicked() { self.open_for("Stockage","Utilisation",name); }
                    if self.resources.node == *name {
                        for (pool,_) in self.resources.storage.clone() {
                            if ui.small_button(pool.as_str()).clicked() {
                                self.open_for("Stockage","Contenu",name);
                                self.inputs.insert("storage".into(),pool);
                            }
                        }
                    }
                    for g in snapshot.guests.iter().filter(|g| g.node == *name) {
                        let label=format!("{} {}  {}",g.key.kind.label(),g.key.id,g.title());
                        let item=ui.add(egui::Label::new(label.clone()).truncate().sense(egui::Sense::click_and_drag())).on_hover_text(label);
                        item.dnd_set_drag_payload(g.key.clone());
                        if item.clicked() { self.guest(name,&g.key); }
                    }
                });
                if let Some(key)=r.header_response.dnd_release_payload::<GuestKey>() { self.migrate_to(snapshot,&key,name); }
            }
        });
    }

    pub(crate) fn discovered(&mut self, resources:Resources) {
        if self.inputs.get("node")!=Some(&resources.node) { return; }
        self.resources=resources;
        self.invalidate();
    }

    pub(super) fn suggest(&mut self,ui:&mut egui::Ui,a:&Action) {
        if self.resources.node.is_empty() || self.inputs.get("node")!=Some(&self.resources.node) {return;}
        let lxc=a.category=="LXC";
        if self.resources.partial { ui.weak(tr("Some resources are unavailable with this account.")); }
        let mut changed=false;
        ui.horizontal_wrapped(|ui|{
            if !self.resources.next.is_empty() && a.fields.iter().any(|f| f.name=="vmid")
                && matches!(a.label,"Créer une VM"|"Créer un conteneur")
                && ui.button(format!("ID {}",self.resources.next)).clicked() {
                self.inputs.insert("vmid".into(),self.resources.next.clone());
                changed=true;
            }
            if a.fields.iter().any(|f| matches!(f.name,"scsi0"|"rootfs"|"ide2")) {
                crate::view::dropdown(ui,"resource_storage",tr("Storage"),180.0,|ui|{
                    for (n,types) in &self.resources.storage {
                        if types.split(',').any(|t| t == if lxc {"rootdir"} else {"images"}) && ui.button(n.as_str()).clicked() {
                            self.hardware.storage=n.clone(); ui.close();
                        }
                    }
                });
                crate::view::dropdown(ui,"resource_media",if lxc {tr("Template")} else {"ISO"},180.0,|ui|{
                    for image in &self.resources.media {
                        if image.contains(if lxc {":vztmpl/"}else{":iso/"}) && ui.button(image.as_str()).clicked() {
                            self.hardware.image=image.clone();
                            self.inputs.insert(if lxc {"ostemplate"}else{"ide2"}.into(),if lxc {image.clone()}else{format!("{image},media=cdrom")});
                            changed=true;ui.close();
                        }
                    }
                });
            }
            if a.fields.iter().any(|f| f.name=="net0") {
                crate::view::dropdown(ui,"resource_bridge","Bridge",155.0,|ui|{
                    for n in &self.resources.bridges {
                        if ui.button(n.as_str()).clicked() {self.hardware.bridge=n.clone();ui.close();}
                    }
                });
            }
            if a.category=="Disques" && a.writes() {
                let key=if a.fields.iter().any(|f| f.name=="devices") {"devices"}else{"device"};
                let value=self.inputs.entry(key.to_string()).or_default();
                for disk in &self.resources.unused {
                    let mut selected=value.split(',').any(|dev|dev==disk);
                    if ui.checkbox(&mut selected,disk.as_str()).changed(){
                        let mut devices:Vec<_>=value.split(',').filter(|v| !v.is_empty() && *v!=disk.as_str()).map(str::to_string).collect();
                        if key=="device" {devices.clear();}
                        if selected { devices.push(disk.clone()); }
                        *value=devices.join(",");
                        changed=true;
                    }
                }
            }
            if a.label=="PCI et USB" {
                crate::view::dropdown(ui,"resource_pci","PCI",155.0,|ui|{
                    for id in &self.resources.pci {
                        if ui.button(id.as_str()).clicked() {self.inputs.insert("hostpci0".into(),id.clone());changed=true;ui.close();}
                    }
                });
            }
        });
        if changed {self.invalidate();}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_only_prepares_migration_to_a_different_online_host() {
        let snapshot=backend::demo();
        let g=&snapshot.guests[0];
        let mut state=Administration::default();
        state.migrate_to(&snapshot,&g.key,&g.node);
        assert!(state.inputs.is_empty());
        let target=&snapshot.hosts.iter().find(|(host,_)|host!=&g.node).unwrap().0;
        state.migrate_to(&snapshot,&g.key,target);
        assert_eq!(state.inputs["target"],*target);
        assert_eq!(state.inputs["node"],g.node);
        assert!(state.review.is_none());
        assert!(!state.load_view);
    }
}
