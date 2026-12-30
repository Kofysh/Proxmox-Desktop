use super::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub type Values = BTreeMap<String, String>;

pub struct Action {
    pub category: &'static str,
    pub label: &'static str,
    method: Method,
    route: &'static str,
    pub fields: Vec<Field>,
    constants: Values,
}

pub struct Field {
    pub name: &'static str,
    pub required: bool,
    pub options: &'static str,
    path: bool,
}

pub static ACTIONS: LazyLock<Vec<Action>> = LazyLock::new(|| {
    include_str!("admin.txt").lines().map(|line| {
        let mut parts = line.split('|');
        let category = parts.next().unwrap();
        let label = parts.next().unwrap();
        let method = Method::from_bytes(parts.next().unwrap().as_bytes()).unwrap();
        let route = parts.next().unwrap();
        let mut fields: Vec<Field> = route.split('/').filter_map(|s| s.strip_prefix(':'))
            .map(|name| Field { name, required: true, options: "", path: true }).collect();
        let mut constants = Values::new();
        for token in parts.next().unwrap_or_default().split_whitespace() {
            if let Some((name, value)) = token.split_once('@') {
                constants.insert(name.into(), value.into());
                continue;
            }
            let required = token.starts_with('!');
            let key = token.trim_start_matches('!');
            let (name, options) = key.split_once('=').unwrap_or((key, ""));
            fields.push(Field { name, required, options, path: false });
        }
        assert!(parts.next().is_none());
        Action { category, label, method, route, fields, constants }
    }).collect()
});

#[derive(Clone, PartialEq, Eq)]
pub struct Plan {
    method: Method,
    path: Vec<String>,
    params: Values,
}

impl Plan {
    pub fn target(&self) -> String { self.path.join("/") }
    pub fn values(&self) -> &Values { &self.params }
    pub fn writes(&self) -> bool { self.method != Method::GET }
    pub fn removal(&self) -> bool { self.method == Method::DELETE }
}

impl Action {
    pub fn writes(&self) -> bool { self.method != Method::GET }

    pub fn guest_type(&self) -> Option<MachineKind> {
        if self.route.contains("/qemu/:guest") { Some(MachineKind::Qemu) }
        else if self.route.contains("/lxc/:guest") { Some(MachineKind::Lxc) }
        else { None }
    }

    pub fn plan(&self, inputs: &Values) -> Result<Plan, String> {
        let mut params = self.constants.clone();
        let mut path_values = Values::new();
        for field in &self.fields {
            let key = field.name;
            let value = inputs.get(key).map(|s| s.trim()).unwrap_or("");
            if value.is_empty() {
                if field.required { return Err(format!("Champ obligatoire · {key}")); }
                continue;
            }
            if value.len() > 8192 || value.chars().any(char::is_control)
                || (field.path && (matches!(value, "." | "..") || value.contains(['/', '?', '#', '%', '\\'])))
                || (key == "node" && validate_node(value).is_err())
                || (key == "snapname" && value == "current")
                || (!field.options.is_empty() && !field.options.split(',').any(|v| v == value))
                || (matches!(key, "guest" | "newid" | "vmid") && !value.parse::<u32>().is_ok_and(|v| (100..=999999999).contains(&v)))
                || (matches!(key, "memory" | "cores" | "sockets" | "mtu" | "timeout") && !value.parse::<u32>().is_ok_and(|v| v > 0))
            {
                return Err(format!("Valeur incorrecte · {key}"));
            }
            if field.path { path_values.insert(key.into(), value.into()); }
            else { params.insert(key.into(), value.into()); }
        }
        let path = self.route.split('/').map(|s| match s.strip_prefix(':') {
            Some(k) => path_values[k].clone(),
            None => s.to_owned(),
        }).collect();
        if self.writes() && self.fields.iter().any(|f| !f.path)
            && params.len() == self.constants.len() && self.method == Method::PUT
        {
            return Err("Indiquez les valeurs à modifier.".into());
        }
        if let Some(disks) = params.get("devices").or_else(||params.get("device")) {
            validate_devices(disks,params.get("raidlevel").map(String::as_str).unwrap_or("single"))?;
        }
        if self.route.ends_with("/upload") && media_name(std::path::Path::new(&params["file"]),&params["content"]).is_none() {
            return Err("Indiquez le chemin absolu d’une ISO ou d’une archive .tar.gz, .tar.xz ou .tar.zst.".into());
        }
        if self.route == "access/acl" && self.writes() &&
            !["users","groups","tokens"].iter().any(|k| params.contains_key(*k)) {
            return Err("Choisissez au moins un utilisateur, groupe ou jeton.".into());
        }
        Ok(Plan { method: self.method.clone(), path, params })
    }
}

fn validate_devices(devices:&str,raid:&str)->Result<(),String> {
    let list:Vec<_>=devices.split(',').collect();
    let unique:std::collections::HashSet<_>=list.iter().copied().collect();
    let count=list.len();
    let valid=match raid {
        "single"=>count==1, "mirror"=>count>=2, "raid10"=>count>=4 && count%2==0,
        "raidz"=>count>=3, "raidz2"=>count>=4, "raidz3"=>count>=5, _=>false,
    };
    if !valid || unique.len()!=count || list.iter().any(|d| !d.strip_prefix("/dev/").is_some_and(|s| !s.is_empty() && s.bytes().all(|c|c.is_ascii_alphanumeric()))) {
        return Err("Invalid device selection or RAID layout".into());
    }
    Ok(())
}

fn media_name<'a>(path: &'a std::path::Path, content: &str) -> Option<&'a str> {
    let name = path.file_name()?.to_str()?;
    if !path.is_absolute() || name.len() > 255 || name.starts_with('.')
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_. ".contains(&c)) {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let allowed = match content {
        "iso" => lower.ends_with(".iso"),
        "vztmpl" => [".tar.zst",".tar.gz",".tar.xz"].iter().any(|ext| lower.ends_with(ext)),
        _ => false,
    };
    allowed.then_some(name)
}

fn upload_body(path: &std::path::Path, content: &str, transfer: &Transfer) -> Result<(String,reqwest::blocking::Body),Error> {
    use std::{hash::{BuildHasher,RandomState},io::{Cursor,Read}};
    let filename = media_name(path,content).ok_or(Error::InvalidResponse)?;
    let meta = path.symlink_metadata().map_err(|_| Error::InvalidResponse)?;
    if !meta.is_file() || meta.len() == 0 { return Err(Error::InvalidResponse); }
    let file = std::fs::File::open(path).map_err(|_| Error::InvalidResponse)?;
    let boundary = format!("pveDesktop{:016x}{:016x}", RandomState::new().hash_one(1),RandomState::new().hash_one(2));
    let head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"content\"\r\n\r\n{content}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"filename\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    let tail = format!("\r\n--{boundary}--\r\n");
    let len = meta.len().checked_add((head.len()+tail.len()) as u64).ok_or(Error::InvalidResponse)?;
    let data = Cursor::new(head.into_bytes()).chain(transfer.reader(file.take(meta.len()),meta.len())).chain(Cursor::new(tail.into_bytes()));
    Ok((format!("multipart/form-data; boundary={boundary}"),reqwest::blocking::Body::sized(data,len)))
}

impl Client {
    pub fn administer(&self, plan: &Plan, allow_write: bool) -> Result<Value, Error> {
        self.administer_with_transfer(plan,allow_write,&Transfer::default())
    }

    pub fn administer_with_transfer(&self, plan:&Plan, allow_write:bool, transfer:&Transfer) -> Result<Value,Error> {
        if plan.writes() && !allow_write { return Err(Error::InvalidCredentials); }
        self.renew_if_due()?;
        let path: Vec<_> = plan.path.iter().map(String::as_str).collect();
        if plan.writes() && let ["nodes", node, kind @ ("qemu" | "lxc"), id, tail @ ..] = path.as_slice() {
            let current: Value = read(self.request(Method::GET, &["nodes", node, kind, id, "status", "current"]))?;
            if current.get("vmid").and_then(Value::as_u64).is_some_and(|v| v.to_string() != *id)
                || (tail.is_empty() && plan.removal() && current["status"] != "stopped") {
                return Err(Error::InvalidResponse);
            }
            if let ["snapshot", name, ..] = tail {
                let guest = if *kind == "qemu" { MachineKind::Qemu } else { MachineKind::Lxc };
                let names = self.snapshots(node, guest, id.parse().map_err(|_| Error::InvalidResponse)?)?;
                if !names.iter().any(|s| s.as_str() == *name) { return Err(Error::InvalidResponse); }
            }
        }
        if plan.writes() && let ["nodes",node,"disks",_] = path.as_slice() {
            let disks=plan.params.get("device").or_else(||plan.params.get("devices")).ok_or(Error::InvalidResponse)?;
            let available:Vec<Value>=read(self.request(Method::GET,&["nodes",node,"disks","list"]).query(&[("type","unused")]))?;
            for dev in disks.split(',') {
                if !available.iter().any(|d| d["devpath"]==dev && d["used"].as_str().unwrap_or("").is_empty()
                    && d["mounted"]!=true && d["mounted"]!=1 && d["gpt"]!=true && d["gpt"]!=1) {
                    return Err(Error::InvalidResponse);
                }
            }
        }
        let req = self.request(plan.method.clone(), &path);
        if matches!(path.as_slice(), ["nodes", _, "storage", _, "upload"]) {
            let (kind, body) = upload_body(std::path::Path::new(&plan.params["file"]),&plan.params["content"],transfer)?;
            return read(req.header(reqwest::header::CONTENT_TYPE,kind).timeout(Duration::from_secs(3600)).body(body));
        }
        if plan.method == Method::GET || plan.method == Method::DELETE {
            read(req.query(&plan.params))
        } else {
            read(req.form(&plan.params))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn action(label: &str) -> &'static Action {
        ACTIONS.iter().find(|a| a.label == label).unwrap()
    }

    #[test]
    fn all_operations_have_unique_fields_and_fixed_routes() {
        let mut names = std::collections::HashSet::new();
        for a in ACTIONS.iter() {
            assert!(names.insert((a.category,a.label)));
            let mut input = Values::new();
            for f in &a.fields {
                let value = if f.options.is_empty() { "101" } else { f.options.split(',').next().unwrap() };
                assert!(input.insert(f.name.into(), value.into()).is_none());
            }
            for key in ["device","devices"] {
                if input.contains_key(key) { input.insert(key.into(),"/dev/sda".into()); }
            }
            if input.contains_key("file") {
                input.insert("file".into(),std::env::temp_dir().join("test.iso").to_string_lossy().into_owned());
            }
            input.insert("force".into(),"1".into());
            let plan = a.plan(&input).unwrap();
            assert!(!plan.params.contains_key("force"));
            assert!(!plan.target().contains(':'));
            assert_eq!(plan.writes(),a.writes());
        }
    }

    #[test]
    fn validates_storage_layouts_before_writes() {
        assert!(validate_devices("/dev/sda,/dev/sdb","mirror").is_ok());
        assert!(validate_devices("/dev/sda,/dev/sda","mirror").is_err());
        assert!(validate_devices("/dev/sda,/dev/sdb","raid10").is_err());
        assert!(validate_devices("/dev/../bad","single").is_err());
    }

    #[test]
    fn checks_media_type_and_streams_only_the_basename() {
        let path = std::env::temp_dir().join(format!("desktop-{}.iso",std::process::id()));
        assert!(media_name(&path,"vztmpl").is_none());
        assert!(media_name(std::path::Path::new("not-absolute.iso"),"iso").is_none());
        std::fs::write(&path,b"local-fixture").unwrap();
        let (kind,mut body) = upload_body(&path,"iso",&Transfer::default()).unwrap();
        let data = std::str::from_utf8(body.buffer().unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(kind.starts_with("multipart/form-data; boundary="));
        assert!(data.contains("local-fixture"));
        assert!(!data.contains(path.to_str().unwrap()));
    }

    #[test]
    fn refuses_unsafe_or_incomplete_targets() {
        let a = action("Supprimer la VM");
        for bad in ["..", "%2e", "x/y", "x?y", "x\\y", ""] {
            assert!(a.plan(&Values::from([("node".into(),bad.into()),("guest".into(),"101".into())])).is_err());
        }
        assert!(a.plan(&Values::new()).is_err());
        let opts = Values::from([("node".into(),"pve".into()),("guest".into(),"101".into())]);
        assert_eq!(a.plan(&opts).unwrap().target(),"nodes/pve/qemu/101");
        assert!(action("CPU et mémoire").plan(&opts).is_err());
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    use std::{io::{Read, Write}, net::TcpListener, thread};

    #[test]
    fn checks_status_before_writing_and_never_deletes_a_running_guest() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = Url::parse(&format!("http://{}/api2/json",listener.local_addr().unwrap())).unwrap();
        let client = Client {
            base,
            http: HttpClient::builder().no_proxy().timeout(Duration::from_secs(3)).build().unwrap(),
            auth: Arc::new(Mutex::new(Auth::Ticket {
                cookie: sensitive_header("PVEAuthCookie=PVE:fixture").unwrap(),
                csrf: sensitive_header("fixture").unwrap(),
                username: "test@pam".into(), renewed_at: Instant::now(),
            })),
        };
        let fixture = thread::spawn(move || {
            for i in 0..3 {
                let (mut socket,_) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let mut buf = vec![];
                let mut byte = [0];
                while !buf.ends_with(b"\r\n\r\n") {
                    socket.read_exact(&mut byte).unwrap();
                    buf.push(byte[0]);
                }
                let headers = String::from_utf8(buf).unwrap().to_ascii_lowercase();
                let body = if i == 2 {
                    assert!(headers.starts_with("put /api2/json/nodes/pve/qemu/101/config "));
                    assert!(headers.contains("csrfpreventiontoken: fixture"));
                    let mut form = [0; 11];
                    socket.read_exact(&mut form).unwrap();
                    assert_eq!(&form,b"memory=4096");
                    r#"{"data":null}"#
                } else {
                    assert!(headers.starts_with("get /api2/json/nodes/pve/qemu/101/status/current "));
                    assert!(!headers.contains("csrfpreventiontoken"));
                    r#"{"data":{"vmid":101,"status":"running"}}"#
                };
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
            }
        });
        let fields = Values::from([("node".into(),"pve".into()),("guest".into(),"101".into()),("memory".into(),"4096".into())]);
        let build = |label: &str| ACTIONS.iter().find(|a| a.label == label).unwrap().plan(&fields).unwrap();
        let delete = build("Supprimer la VM");
        assert!(matches!(client.administer(&delete,false),Err(Error::InvalidCredentials)));
        assert!(matches!(client.administer(&delete,true),Err(Error::InvalidResponse)));
        assert!(client.administer(&build("CPU et mémoire"),true).unwrap().is_null());
        fixture.join().unwrap();
    }
}
