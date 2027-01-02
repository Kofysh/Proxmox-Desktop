use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, sync::{Mutex, OnceLock, atomic::{AtomicBool, Ordering}}};

#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
struct Profile { server: String, account: String, token: bool }

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
    profiles: Vec<Profile>,
    startup: Option<Profile>,
    additional: Vec<Profile>,
    readonly: bool,
    lock_minutes: u32,
    favorites: Vec<String>,
    theme: u8,
    shortcut: String,
    french: bool,
    updates: bool,
    notifications: bool,
    hidden_metrics: [bool;4],
    shortcuts: [u8;4],
    daily: bool,
    download: bool,
    certificates: std::collections::BTreeMap<String, String>,
}

static READONLY: AtomicBool = AtomicBool::new(false);
pub fn readonly() -> bool { READONLY.load(Ordering::Relaxed) }
static FRENCH: AtomicBool = AtomicBool::new(false);
static SETTINGS: OnceLock<Mutex<Settings>> = OnceLock::new();
static LAST_CHECK: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
static UPDATE: OnceLock<Mutex<String>> = OnceLock::new();

pub fn fr() -> bool { FRENCH.load(Ordering::Relaxed) }

fn path() -> Option<PathBuf> {
    let dir = if cfg!(windows) { std::env::var_os("LOCALAPPDATA").map(PathBuf::from) }
        else { std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(||
            std::env::var_os("HOME").map(|d| PathBuf::from(d).join(".config"))) }?;
    Some(dir.join("ProxmoxDesktop").join("profiles.json"))
}

fn settings() -> &'static Mutex<Settings> {
    SETTINGS.get_or_init(|| {
        let config: Settings = path().and_then(|p| fs::read(p).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        READONLY.store(config.readonly,Ordering::Relaxed);
        FRENCH.store(config.french, Ordering::Relaxed);
        Mutex::new(config)
    })
}

fn save(config: &Settings) -> std::io::Result<()> {
    let file = path().ok_or_else(|| std::io::Error::other("Missing config directory"))?;
    fs::create_dir_all(file.parent().unwrap())?;
    let temp = file.with_extension(format!("{}.tmp",std::process::id()));
    fs::write(&temp, serde_json::to_vec_pretty(config)?)?;
    fs::rename(temp,file)
}

pub(crate) fn certificate_pin(origin: &str) -> Option<String> {
    settings().lock().unwrap().certificates.get(origin).cloned()
}

pub(crate) fn trust_certificate(origin: &str, previous: Option<&str>, fingerprint: &str) -> bool {
    if backend::server_origin(origin).ok().as_deref() != Some(origin) { return false; }
    let mut current = settings().lock().unwrap();
    if current.certificates.get(origin).map(String::as_str) != previous { return false; }
    let mut next = current.clone();
    next.certificates.insert(origin.to_owned(), fingerprint.to_owned());
    if save(&next).is_err() { return false; }
    *current = next;
    true
}

fn version(input: &str) -> Option<[u32;3]> {
    let parts: Vec<_> = input.split('.').map(str::parse::<u32>).collect::<Result<_,_>>().ok()?;
    parts.try_into().ok()
}

fn latest() -> Option<String> {
    let releases: Vec<serde_json::Value> = reqwest::blocking::Client::builder()
        .https_only(true).timeout(Duration::from_secs(10)).user_agent("Proxmox-Desktop-Rust")
        .build().ok()?.get("https://api.github.com/repos/Kofysh/Proxmox-Desktop/releases?per_page=100")
        .send().ok()?.error_for_status().ok()?.json().ok()?;
    let current = version(env!("CARGO_PKG_VERSION"))?;
    let best = releases.iter().filter(|v| v["draft"] == false && v["prerelease"] == false)
        .filter_map(|v| version(v["tag_name"].as_str()?.strip_prefix("v")?)).max();
    Some(match best {
        Some([a,b,c]) if [a,b,c] > current => format!("v{a}.{b}.{c}"),
        Some(_) => tr("Up to date").into(),
        None => tr("No published release").into(),
    })
}

fn check(ctx: &egui::Context, download: bool) {
    *LAST_CHECK.get_or_init(Default::default).lock().unwrap()=Some(Instant::now());
    let result = UPDATE.get_or_init(Default::default);
    let mut status = result.lock().unwrap();
    if status.as_str() == "…" { return; }
    *status = "…".into();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let mut message = latest().unwrap_or_else(|| tr("Update check failed").into());
        if download && message.starts_with("v") {
            let detail = match download_update(&message) {
                Some(file) => format!("{} · {}",tr("Verified download"),file.display()),
                None => tr("Download or verification failed").to_owned(),
            };
            message.push_str("\n");
            message.push_str(&detail);
        }
        *result.lock().unwrap() = message;
        ctx.request_repaint();
    });
}

pub fn finished(id: u64, success: bool, server: &str) {
    if !settings().lock().unwrap().notifications { return; }
    let message = format!("{} · #{} · {}",server, id,if success { tr("Task completed") } else { tr("Task failed") });
    thread::spawn(move || {
        use std::process::Command;
        #[cfg(target_os = "linux")]
        let _ = Command::new("notify-send").args(["--app-name=Proxmox Desktop","--","Proxmox Desktop",&message]).status();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = Command::new("powershell.exe").creation_flags(0x08000000)
                .env("PVE_NOTICE", message)
                .args(["-NoProfile","-NonInteractive","-Command",r#"Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; $n=New-Object System.Windows.Forms.NotifyIcon; $n.Icon=[System.Drawing.SystemIcons]::Information; $n.Visible=$true; $n.ShowBalloonTip(4000,'Proxmox Desktop',$env:PVE_NOTICE,[System.Windows.Forms.ToolTipIcon]::Info); Start-Sleep -Seconds 5; $n.Dispose()"#]).status();
        }
    });
}

impl Desktop {
    fn apply_profile(&mut self, profile: &Profile) {
        self.secret.clear();
        self.cancel_otp();
        self.base = profile.server.clone();
        self.identity = profile.account.clone();
        self.token_auth = profile.token;
    }

    pub fn startup(&mut self, ctx: &egui::Context) {
        let cfg = settings().lock().unwrap().clone();
        if cfg.updates { check(ctx, cfg.download); }
        let mut profiles = cfg.startup.into_iter().chain(cfg.additional)
            .filter(|p| cfg.profiles.contains(p) && backend::server_origin(&p.server).is_ok());
        if let Some(first) = profiles.next() { self.open_saved(ctx,first); }
        for p in profiles {
            let mut other = Desktop::default();
            other.open_saved(ctx,p);
            self.parked.push(other);
        }
    }

    fn open_saved(&mut self, ctx: &egui::Context, p: Profile) {
        {
            self.apply_profile(&p);
            if let Some(id) = self.credential_id() {
                self.start_work(ctx, WorkKind::Connect, "Connecting…", move || {
                    let Ok(Some(secret)) = id.load() else { return Response::Failed("Unlock the keyring or sign in manually."); };
                    let credentials = if p.token { Credentials::Token { id:p.account,secret } }
                        else { Credentials::Password { username:p.account,password:secret } };
                    backend::connect(p.server,credentials)
                });
            }
        }
    }

    pub fn preference_tick(&mut self, ui: &mut egui::Ui) {
        let cfg = settings().lock().unwrap();
        if cfg.daily {
            let due=LAST_CHECK.get_or_init(Default::default).lock().unwrap().is_none_or(|last|last.elapsed()>=Duration::from_secs(86400));
            if due { check(ui.ctx(), cfg.download); }
            ui.ctx().request_repaint_after(Duration::from_secs(3600));
        }
        if self.inventory.is_some() && self.confirmation.is_none() && self.management.pending.is_none() {
            let keys=[egui::Key::Num1,egui::Key::Num2,egui::Key::Num3,egui::Key::Num4,egui::Key::Num5,egui::Key::Num6,egui::Key::Num7,egui::Key::Num8,egui::Key::Num9];
            for (i,page) in [Page::Inventory,Page::Administration,Page::Hosts,Page::Activity].into_iter().enumerate(){
                if let Some(key)=keys.get(cfg.shortcuts[i].wrapping_sub(1) as usize)
                    && ui.input_mut(|input|input.consume_key(egui::Modifiers::ALT,*key)) { self.navigate(page); }
            }
            let key = match cfg.shortcut.as_str() { "J" => egui::Key::J, "P" => egui::Key::P, _ => egui::Key::K };
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL,key)) {
                if self.finder { self.close_auxiliary(); } else { self.open_auxiliary(crate::Auxiliary::Search); }
            }
        }
        drop(cfg);
        crate::tray::poll(ui, &mut self.tray);
    }

    pub fn search_button(&mut self, ui: &mut egui::Ui) {
        let cfg = settings().lock().unwrap();
        let key = if cfg.shortcut.is_empty() { "K" } else { cfg.shortcut.as_str() };
        if ui.add_sized([ui.available_width(), 32.0], egui::Button::new(format!("{}  Ctrl+{key}", tr("Search")))).clicked() {
            self.open_auxiliary(crate::Auxiliary::Search);
        }
    }

    pub fn preferences(&mut self, ui: &mut egui::Ui) {
        if !self.settings_open { return; }
        if crate::view::auxiliary_header(ui, tr("Settings")) {
            self.close_auxiliary();
            return;
        }
        let mut cfg = settings().lock().unwrap();
        let mut changed = false;
        egui::ScrollArea::vertical().id_salt("desktop_preferences").auto_shrink([false,false])
            .show(ui, |ui| {
                ui.set_max_width(1050.0);
                use crate::view::{card, dropdown, setting_row, toggle};
                card(ui, |ui| {
                    ui.heading(tr("Appearance"));
                    setting_row(ui, tr("Theme"), 200.0, |ui| {
                        let themes = [tr("Dark"), tr("Light"), tr("System")];
                        dropdown(ui, "theme", themes.get(cfg.theme as usize).copied().unwrap_or(themes[0]), 200.0, |ui| {
                            for (n,label) in themes.into_iter().enumerate() {
                                if crate::view::menu_choice(ui, cfg.theme == n as u8, label) {
                                    changed |= cfg.theme != n as u8;
                                    cfg.theme = n as u8;
                                    ui.close();
                                }
                            }
                        });
                    });
                    setting_row(ui, tr("Language"), 200.0, |ui| {
                        dropdown(ui, "locale", if cfg.french { "Français" } else { "English" }, 200.0, |ui| {
                            for (value,label) in [(false,"English"),(true,"Français")] {
                                if crate::view::menu_choice(ui,cfg.french == value,label) {
                                    changed |= cfg.french != value;
                                    cfg.french = value;
                                    ui.close();
                                }
                            }
                        });
                    });
                });
                card(ui, |ui| {
                    ui.heading(tr("Navigation"));
                    setting_row(ui, tr("Search shortcut"), 200.0, |ui| {
                        dropdown(ui,"search_shortcut",format!("Ctrl+{}",if cfg.shortcut.is_empty() {"K"} else {cfg.shortcut.as_str()}),200.0,|ui| {
                            for key in ["K","P","J"] {
                                if crate::view::menu_choice(ui,cfg.shortcut == key,format!("Ctrl+{key}")) {
                                    changed |= cfg.shortcut != key;
                                    cfg.shortcut = key.into();
                                    ui.close();
                                }
                            }
                        });
                    });
                    ui.separator();
                    egui::CollapsingHeader::new(tr("Navigation shortcuts")).show(ui,|ui| {
                        for (i,key) in ["Inventory","Administration","Hosts","Activity"].iter().enumerate() {
                            setting_row(ui,tr(key),200.0,|ui| {
                                let index=cfg.shortcuts[i];
                                dropdown(ui,("navkey",i),if index==0 {"—".into()}else{format!("Alt+{index}")},200.0,|ui|{
                                    for n in 0..=9 {
                                        if n!=0 && index!=n && cfg.shortcuts.contains(&n) {continue;}
                                        if crate::view::menu_choice(ui,index==n,if n==0 {"—".into()}else{format!("Alt+{n}")}) {
                                            changed |= index!=n;
                                            cfg.shortcuts[i]=n;
                                            ui.close();
                                        }
                                    }
                                });
                            });
                        }
                    });
                    egui::CollapsingHeader::new(tr("Dashboard")).show(ui,|ui| {
                        for (i,key) in ["Mean guest CPU","Allocated RAM in use","Network RX + TX","Reported disk usage"].iter().enumerate() {
                            let mut visible=!cfg.hidden_metrics[i];
                            if toggle(ui,&mut visible,tr(key)) {cfg.hidden_metrics[i]=!visible;changed=true;}
                        }
                    });
                });
                card(ui, |ui| {
                    ui.heading(tr("Security"));
                    changed |= toggle(ui,&mut cfg.readonly,tr("Read only"));
                    setting_row(ui,tr("Sign out after inactivity (minutes, 0 disables)"),140.0,|ui| {
                        changed |= ui.add_sized([130.0,36.0],egui::DragValue::new(&mut cfg.lock_minutes).range(0..=1440)).changed();
                    });
                    ui.separator();
                    egui::CollapsingHeader::new(tr("Trusted certificates")).show(ui, |ui| {
                        let mut remove = None;
                        if cfg.certificates.is_empty() { ui.label(tr("No trusted server certificates")); }
                        for (origin, fingerprint) in &cfg.certificates {
                            ui.push_id(origin, |ui| {
                                ui.strong(origin);
                                ui.add(egui::Label::new(egui::RichText::new(fingerprint).monospace().size(12.0)).wrap().selectable(true));
                                if ui.button(tr("Forget certificate")).clicked() { remove = Some(origin.clone()); }
                                ui.separator();
                            });
                        }
                        if let Some(origin) = remove { cfg.certificates.remove(&origin); changed = true; }
                    });
                });
                card(ui, |ui| {
                    ui.heading(tr("Updates and notifications"));
                    changed |= toggle(ui,&mut cfg.notifications,tr("Task notifications"));
                    changed |= toggle(ui,&mut cfg.updates,tr("Check for updates at startup"));
                    changed |= toggle(ui,&mut cfg.daily,tr("Check for updates daily"));
                    changed |= toggle(ui,&mut cfg.download,tr("Download portable updates"));
                    ui.separator();
                    if ui.add(crate::view::primary(tr("Check now"))).clicked() { check(ui.ctx(), cfg.download); }
                    let status = UPDATE.get_or_init(Default::default).lock().unwrap().clone();
                    if !status.is_empty() { ui.label(status); }
                });
                if self.inventory.is_none() && self.work.is_none() && self.second_factor.is_none() && self.certificate_review.is_none() {
                    card(ui, |ui| {
                        ui.heading(tr("Profiles"));
                        let current = backend::server_origin(&self.base).ok().filter(|_| !self.identity.trim().is_empty())
                            .map(|server| Profile { server,account:self.identity.trim().into(),token:self.token_auth });
                        if let Some(p) = current && !cfg.profiles.contains(&p) && ui.button(tr("Save profile")).clicked() {
                            cfg.profiles.push(p);
                            changed = true;
                        }
                        ui.label(tr("Startup requires a saved keyring credential."));
                        for p in cfg.profiles.clone() {
                            ui.horizontal_wrapped(|ui| {
                                let name = format!("{} · {}{}",p.server,p.account,if p.token {" (API)"} else {""});
                                if ui.button(name).clicked() { self.apply_profile(&p); }
                                let mut auto = cfg.startup.as_ref() == Some(&p) || cfg.additional.contains(&p);
                                if ui.checkbox(&mut auto,tr("Startup")).changed() {
                                    cfg.additional.retain(|v| v != &p);
                                    if cfg.startup.as_ref() == Some(&p) { cfg.startup = None; }
                                    if auto { cfg.additional.push(p.clone()); }
                                    changed = true;
                                }
                                if ui.button(tr("Remove")).clicked() {
                                    cfg.profiles.retain(|v| v != &p);
                                    cfg.additional.retain(|v| v != &p);
                                    if cfg.startup.as_ref() == Some(&p) { cfg.startup = None; }
                                    changed = true;
                                }
                            });
                        }
                    });
                }
                card(ui, |ui| { crate::tray::minimize_button(ui,&mut self.tray); });
            });
        if changed {
            READONLY.store(cfg.readonly,Ordering::Relaxed);
            FRENCH.store(cfg.french,Ordering::Relaxed);
            if save(&cfg).is_err() { self.notify("Could not save preferences.",true); }
        }
    }
}

#[test]
fn release_versions_are_numeric() {
    assert!(version("0.10.0") > version("0.9.9"));
    assert_eq!(version("0.1.0-rc"),None);
}

#[test]
fn profile_roundtrip_excludes_runtime_credentials() {
    let profile = Profile { server:"https://pve:8006".into(),account:"user@pam".into(),token:false };
    let config = Settings { profiles: vec![profile.clone()],startup:Some(profile), ..Default::default() };
    let json = serde_json::to_string(&config).unwrap();
    assert!(!json.contains("secret") && !json.contains("password"));
    let loaded: Settings = serde_json::from_str(&json).unwrap();
    assert!(loaded.startup == config.startup && loaded.profiles == config.profiles);
}

impl Desktop {
    fn history_path(&self) -> Option<PathBuf> {
        let session = self.session.as_ref()?;
        let key = format!("{}\0{}\0{}",session.display_name(), self.identity.trim(), self.token_auth);
        let mut file = path()?.with_file_name("tasks");
        let encoded = key.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
        for chunk in encoded.as_bytes().chunks(120) {
            file.push(std::str::from_utf8(chunk).ok()?);
        }
        Some(file.join("history.json"))
    }

    pub fn restore_history(&mut self) {
        if let Some(file) = self.history_path()
            && let Ok(data) = fs::read(file)
            && let Ok(mut tasks) = serde_json::from_slice::<Vec<Activity>>(&data) {
            tasks.retain(|t| t.upid.starts_with("UPID:"));
            self.activity = tasks;
            self.next_tasks = Some(Instant::now());
        }
    }

    pub fn persist_history(&mut self) {
        let Some(file) = self.history_path() else { return };
        let mut keep = 200;
        let mut tasks: Vec<_> = self.activity.iter().rev().filter(|task| {
            if task.pending() { return true; }
            if keep == 0 { return false; }
            keep -= 1;
            true
        }).collect();
        tasks.reverse();
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(file.parent().unwrap())?;
            let tmp = file.with_extension(format!("{}.tmp",std::process::id()));
            fs::write(&tmp,serde_json::to_vec(&tasks)?)?;
            fs::rename(tmp,file)
        };
        if write().is_err() { self.notify("Could not save task history.",true); }
    }
}

pub fn hidden_metrics()->[bool;4]{settings().lock().unwrap().hidden_metrics}
pub fn timeout() -> u32 { settings().lock().unwrap().lock_minutes }

pub fn theme_mode() -> u8 { settings().lock().unwrap().theme }

impl Desktop {
    pub fn finder_ui(&mut self,ui: &mut egui::Ui) {
        if self.inventory.is_none() { return; }
        let mut cfg = settings().lock().unwrap();
        if !self.finder { return; }
        if crate::view::auxiliary_header(ui, tr("Search all servers")) {
            self.close_auxiliary();
            return;
        }
        let mut choice = None;
        let mut changed = false;
        let mut query = std::mem::take(&mut self.query);
        ui.vertical(|ui| {
            let input = ui.add(egui::TextEdit::singleline(&mut query).desired_width(ui.available_width()));
            if ui.memory(|m| m.focused().is_none()) { input.request_focus(); }
            let q = query.to_lowercase();
            let mut rows = vec![];
            for (index, server) in std::iter::once(&*self).chain(self.parked.iter()).enumerate() {
                let Some(inv) = &server.inventory else { continue };
                let host = server.workspace_label();
                for guest in std::iter::once(None).chain(inv.guests.iter().map(Some)) {
                    let label = guest.map_or_else(||host.clone(),|g| format!("{} · {} {} · {} · {}",host,g.key.kind.label(),g.key.id,g.title(),g.node));
                    let id = guest.map_or_else(||host.clone(),|g|format!("{host}/{}-{}",g.key.kind.label(),g.key.id));
                    if label.to_lowercase().contains(&q) || guest.is_some_and(|g|g.tags.to_lowercase().contains(&q)) {
                        rows.push((!cfg.favorites.contains(&id),index,id,label,guest.map(|g|g.key.clone())));
                    }
                }
            }
            rows.sort_by_key(|r| r.0);
            egui::ScrollArea::vertical().id_salt("search_results").show(ui,|ui| {
                for (other,index,id,label,key) in rows {
                    ui.horizontal(|ui| {
                        if ui.button(if other {"☆"} else {"★"}).clicked() {
                            if other { cfg.favorites.push(id); } else { cfg.favorites.retain(|v|v != &id); }
                            changed = true;
                        }
                        if ui.selectable_label(false,label).clicked() { choice = Some((index,key)); }
                    });
                }
            });
        });
        if changed && save(&cfg).is_err() { self.notify("Could not save preferences.",true); }
        drop(cfg);
        self.query = query;
        self.finder = !ui.input(|i|i.key_pressed(egui::Key::Escape));
        if let Some((index,key)) = choice && self.can_switch_workspace() {
            if index > 0 {
                if !self.parked[index-1].can_switch_workspace() { return; }
                self.switch_workspace(index-1);
            }
            self.close_auxiliary();
            self.query.clear();
            self.search.clear();
            self.status = Status::Any;
            self.kind = None;
            self.page = if key.is_some() {Page::Inventory} else {Page::Hosts};
            self.selected = key;
        }
    }
}

fn verified(mut stream: impl std::io::Read, mut out: impl std::io::Write, expected: &str) -> Option<()> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut block = [0; 65536];
    let mut size = 0usize;
    loop {
        let n = stream.read(&mut block).ok()?;
        if n == 0 { break; }
        size += n;
        if size > 256 * 1024 * 1024 { return None; }
        hash.update(&block[..n]);
        out.write_all(&block[..n]).ok()?;
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    (size > 0 && digest == expected).then_some(())
}

fn download_update(tag: &str) -> Option<PathBuf> {
    use std::io::Read;
    let [a,b,c] = version(tag.strip_prefix("v")?)?;
    let arch = match std::env::consts::ARCH { "x86_64" => "x64", "aarch64" => "arm64", _ => return None };
    let suffix = match std::env::consts::OS {
        "linux" => format!("linux-{arch}.tar.gz"),
        "windows" => format!("windows-{arch}.zip"),
        _ => return None,
    };
    let edition = if cfg!(feature="embedded-console") { "embedded-" } else { "" };
    let name = format!("proxmox-desktop-{a}.{b}.{c}-{edition}{suffix}");
    let base = format!("https://github.com/Kofysh/Proxmox-Desktop/releases/download/v{a}.{b}.{c}");
    let client = reqwest::blocking::Client::builder().https_only(true).timeout(Duration::from_secs(180)).build().ok()?;
    let get = |file: &str| client.get(format!("{base}/{file}")).send().ok()?.error_for_status().ok();
    let mut sums = String::new();
    get("SHA256SUMS")?.take(65537).read_to_string(&mut sums).ok()?;
    if sums.len() > 65536 { return None; }
    let expected = sums.lines().find_map(|line| line.strip_suffix(&format!("  {name}")))?;
    let dir = path()?.with_file_name("updates");
    fs::create_dir_all(&dir).ok()?;
    let dest = dir.join(name.as_str());
    if let Ok(existing) = fs::File::open(&dest) {
        verified(existing, std::io::sink(), expected)?;
        return Some(dest);
    }
    let response = get(&name)?;
    let part = dir.join(format!("{name}.{}.part",std::process::id()));
    let output = fs::File::create_new(&part).ok()?;
    if verified(response, output, expected).is_none() || fs::rename(&part,&dest).is_err() {
        let _ = fs::remove_file(part);
        return None;
    }
    Some(dest)
}

#[test]
fn rejects_partial_or_modified_updates() {
    let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    for data in ["", "ab", "abd", "abc"] {
        assert_eq!(verified(data.as_bytes(), std::io::sink(), digest).is_some(), data == "abc");
    }
}
