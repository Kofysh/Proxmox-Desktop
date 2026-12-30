use super::*;
use reqwest::{blocking::Client,header::{AUTHORIZATION,HeaderValue},redirect::Policy};

#[derive(Default)]
pub(crate) struct BackupServer {
    url:String,
    token:String,
    secret:String,
    store:String,
    namespace:String,
    status:Option<Result<Value,String>>,
    confirm:String,
    selected:Option<(String,String,i64)>,
}

struct Request {
    url:url::Url,
    header:HeaderValue,
    ns:String,
    selected:Option<(String,String,i64)>,
}

impl BackupServer {
    fn request(&self,verify:bool)->Option<Request> {
        let origin = backend::server_origin(&self.url).ok()?;
        if !identifier(&self.store) || matches!(self.store.as_str(),"."|"..")
            || !self.token.contains('@') || !self.token.contains('!')
            || self.token.contains([':', ' ', '\n']) || self.secret.is_empty() {return None;}
        let mut url = url::Url::parse(&origin).ok()?;
        url.path_segments_mut().ok()?.clear().extend(["api2","json","admin","datastore",self.store.as_str(),if verify {"verify"} else {"snapshots"}]);
        let mut header=HeaderValue::from_str(&format!("PBSAPIToken={}:{}",self.token,self.secret)).ok()?;
        header.set_sensitive(true);
        let selected = if verify {Some(self.selected.clone()?)} else {None};
        Some(Request {url,header,ns:self.namespace.clone(),selected})
    }

    pub(crate) fn complete(&mut self,result:Result<Value,String>) {
        self.status=Some(result);
        self.confirm.clear();
        self.selected=None;
    }

    fn panel(&mut self,ui:&mut egui::Ui,editable:bool,write:bool)->Option<Request> {
        let mut request=None;
        ui.add_enabled_ui(editable, |ui| {
            let mut changed=false;
            for (name,value,hint,secret) in [
                ("HTTPS", &mut self.url, "https://pbs.example:8007",false),
                (tr("Datastore"),&mut self.store,"backup",false),
                ("Namespace",&mut self.namespace,"",false),
                ("Token ID",&mut self.token,"user@pbs!desktop",false),
                (tr("Token secret"),&mut self.secret,"",true),
            ] {
                ui.horizontal_wrapped(|ui|{
                    ui.label(name);
                    changed |= ui.add(egui::TextEdit::singleline(value).password(secret).hint_text(hint)).changed();
                });
            }
            if changed {self.status=None;self.selected=None;self.confirm.clear();}
            ui.horizontal(|ui|{
                if ui.add_enabled(self.request(false).is_some(),egui::Button::new(tr("List backups"))).clicked() {
                    request=self.request(false);
                }
                if ui.button(tr("Disconnect")).clicked() { *self=Self::default(); }
            });
            if let Some(result)=&self.status {
                match result {
                    Err(msg)=>{ui.colored_label(egui::Color32::LIGHT_RED,msg);}
                    Ok(Value::Array(rows))=>{
                        ui.label(format!("{} snapshots",rows.len()));
                        for row in rows {
                            let (Some(kind),Some(id),Some(time))=(row["backup-type"].as_str(),row["backup-id"].as_str(),row["backup-time"].as_i64()) else {continue};
                            let label=format!("{kind}/{id} · {time} · {}",display(&row["verification"]["state"]));
                            if ui.selectable_label(self.selected.as_ref().is_some_and(|(k,n,t)| k==kind && n==id && *t==time),label).clicked() {
                                self.selected=Some((kind.into(),id.into(),time));
                                self.confirm.clear();
                            }
                        }
                    }
                    Ok(v)=>{ui.label(display(v));}
                }
            }
            if let Some((kind,id,time))=&self.selected {
                ui.label(format!("{} · {} · {kind}/{id} · {time}",self.url,self.store));
                ui.label(tr("Type the backup ID to verify the selected snapshot."));
                ui.text_edit_singleline(&mut self.confirm);
                if ui.add_enabled(write && !id.is_empty() && id==&self.confirm,egui::Button::new(tr("Verify snapshot"))).clicked(){
                    request=self.request(true);
                }
            }
        });
        request
    }
}

impl Request {
    fn execute(self)->Result<Value,String> {
        let client=Client::builder().https_only(true).redirect(Policy::none()).timeout(Duration::from_secs(30)).build().map_err(|_|"TLS")?;
        let mut opts=Values::new();
        if !self.ns.is_empty(){opts.insert("ns".into(),self.ns);}
        let req=if let Some((kind,id,time))=self.selected {
            if preferences::readonly() || kind.is_empty() || id.is_empty() || time<=0 {return Err(tr("Read only").into());}
            opts.insert("backup-type".into(),kind);
            opts.insert("backup-id".into(),id);
            opts.insert("backup-time".into(),time.to_string());
            client.post(self.url).form(&opts)
        } else { client.get(self.url).query(&opts) };
        let res=req.header(AUTHORIZATION,self.header).send().map_err(|_|tr("PBS connection failed"))?;
        if !res.status().is_success(){return Err(format!("PBS · HTTP {}",res.status()));}
        let mut data=res.json::<Value>().map_err(|_|"PBS JSON")?;
        if data.get("data").is_none(){return Err("PBS JSON".into());}
        Ok(data["data"].take())
    }
}

impl Desktop {
    pub(crate) fn backup_server(&mut self,ui:&mut egui::Ui) {
        let mut open=self.pbs_open;
        if !open { return; }
        let busy=self.work.is_some();
        let write=!preferences::readonly() && !self.demo && self.session.is_some();
        let mut request=None;
        egui::Window::new("Proxmox Backup Server").open(&mut open).vscroll(true).default_width(470.).show(ui.ctx(),|ui|{
            request=self.pbs.panel(ui,!busy && !self.demo,write);
        });
        self.pbs_open=open;
        if !open {self.pbs=BackupServer::default();return;}
        if let Some(req)=request {
            self.start_work(ui.ctx(),WorkKind::Admin,"PBS…",move||Response::BackupServer(req.execute()));
        }
    }
}

#[test]
fn pbs_requires_one_snapshot_and_never_puts_tokens_in_urls() {
    let mut p=BackupServer{url:"https://pbs.invalid:8007".into(),token:"test@pbs!id".into(),secret:"fixture".into(),store:"store".into(),..Default::default()};
    assert!(p.request(true).is_none());
    let r=p.request(false).unwrap();
    assert!(r.header.is_sensitive());
    assert_eq!(r.url.as_str(),"https://pbs.invalid:8007/api2/json/admin/datastore/store/snapshots");
    p.store="../root".into();
    assert!(p.request(false).is_none());
}
