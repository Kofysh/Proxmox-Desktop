use super::*;

#[derive(Clone, Debug)]
pub enum Operation {
    Create(String),
    Delete(String),
    Rollback(String),
    Backup(String),
    Migrate(String, bool),
}

#[derive(Deserialize)]
struct Entry { name: String }

fn component(value: &str) -> bool {
    !matches!(value, "" | "." | ".." | "current") &&
        value.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}

fn guest_path<'a>(node: &'a str, kind: MachineKind, id: &'a str) -> Vec<&'a str> {
    vec!["nodes", node, if kind == MachineKind::Qemu { "qemu" } else { "lxc" }, id]
}

impl Client {
    pub fn snapshots(&self, node: &str, kind: MachineKind, id: u64) -> Result<Vec<String>, Error> {
        validate_node(node)?;
        self.renew_if_due()?;
        let vmid = id.to_string();
        let mut path = guest_path(node, kind, &vmid);
        path.push("snapshot");
        let list: Vec<Entry> = read(self.request(Method::GET, &path))?;
        Ok(list.into_iter().map(|e| e.name).filter(|n| component(n)).collect())
    }

    pub fn operate(&self, node: &str, kind: MachineKind, id: u64, op: Operation) -> Result<String, Error> {
        validate_node(node)?;
        self.renew_if_due()?;
        let vmid = id.to_string();
        let mut path = guest_path(node, kind, &vmid);
        let mut method = Method::POST;
        let mut form = Vec::new();
        match &op {
            Operation::Create(name) if component(name) => {
                path.push("snapshot");
                form.push(("snapname", name.as_str()));
            }
            Operation::Delete(name) | Operation::Rollback(name) if component(name) => {
                if !self.snapshots(node, kind, id)?.contains(name) {
                    return Err(Error::InvalidResponse);
                }
                path.extend(["snapshot", name.as_str()]);
                if matches!(&op, Operation::Delete(_)) { method = Method::DELETE; }
                else { path.push("rollback"); }
            }
            Operation::Backup(storage) if component(storage) => {
                path = vec!["nodes", node, "vzdump"];
                form.extend([("vmid", vmid.as_str()), ("storage", storage.as_str()), ("mode", "snapshot")]);
            }
            Operation::Migrate(target, running) if component(target) && target != node => {
                path.push("migrate");
                form.push(("target", target.as_str()));
                if *running {
                    form.push((if kind == MachineKind::Qemu { "online" } else { "restart" }, "1"));
                }
            }
            _ => return Err(Error::InvalidResponse),
        }
        let request = self.request(method, &path);
        let upid: String = read(if form.is_empty() { request } else { request.form(&form) })?;
        if !upid.starts_with("UPID:") { return Err(Error::InvalidResponse); }
        Ok(upid)
    }
}

#[test]
fn rejects_fake_snapshot_and_path_segments() {
    for s in ["current", "", ".", "..", "snap/rollback", "bad?"] { assert!(!component(s)); }
    assert!(component("before-update_3"));
}

#[cfg(test)]
mod wire {
    use super::*;
    use std::{io::{BufRead, BufReader, Read, Write}, net::TcpListener, thread};

    #[test]
    fn outage_recovery_and_mutation_contracts() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = Url::parse(&format!("http://{}/api2/json", listener.local_addr().unwrap())).unwrap();
        let client = Client {
            http: HttpClient::builder().no_proxy().timeout(Duration::from_secs(5))
                .retry(reqwest::retry::never()).build().unwrap(),
            base,
            auth: Arc::new(Mutex::new(Auth::Ticket {
                cookie: sensitive_header("PVEAuthCookie=PVE:fixture").unwrap(),
                csrf: sensitive_header("csrf-test").unwrap(),
                username: "test@pam".into(), renewed_at: Instant::now(),
            })),
        };
        let worker = thread::spawn(move || {
            let mut outage = true;
            for (method, path, body) in [
                ("GET","qemu/101/snapshot",""),
                ("POST","qemu/101/snapshot","snapname=before"),
                ("GET","qemu/101/snapshot",""),
                ("DELETE","qemu/101/snapshot/before",""),
                ("GET","lxc/101/snapshot",""),
                ("POST","lxc/101/snapshot/before/rollback",""),
                ("POST","vzdump","vmid=101&storage=archive&mode=snapshot"),
                ("POST","lxc/101/migrate","target=pve2&restart=1"),
                ("POST","qemu/101/migrate","target=pve2&online=1"),
            ] {
                if outage {
                    outage = false;
                    let (down, _) = listener.accept().unwrap();
                    drop(down);
                }
                let (mut socket,_) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(&socket);
                let mut headers = String::new();
                while !headers.ends_with("\r\n\r\n") {
                    assert!(reader.read_line(&mut headers).unwrap() > 0);
                }
                assert!(headers.starts_with(&format!("{method} /api2/json/nodes/pve1/{path} HTTP/1.1")));
                assert_eq!(headers.to_ascii_lowercase().contains("csrfpreventiontoken: csrf-test"),method != "GET");
                let mut bytes = vec![0;body.len()];
                reader.read_exact(&mut bytes).unwrap();
                assert_eq!(bytes,body.as_bytes());
                let json = if method == "GET" { r#"{"data":[{"name":"current"},{"name":"before"}]}"# }
                    else { r#"{"data":"UPID:pve1:fixture"}"# };
                write!(socket,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",json.len(),json).unwrap();
            }
        });
        use MachineKind::{Qemu,Lxc};
        assert!(client.snapshots("pve1",Qemu,101).is_err());
        assert_eq!(client.snapshots("pve1",Qemu,101).unwrap(),["before"]);
        for (kind, op) in [
            (Qemu,Operation::Create("before".into())),
            (Qemu,Operation::Delete("before".into())),
            (Lxc,Operation::Rollback("before".into())),
            (Qemu,Operation::Backup("archive".into())),
            (Lxc,Operation::Migrate("pve2".into(),true)),
            (Qemu,Operation::Migrate("pve2".into(),true)),
        ] {
            assert_eq!(client.operate("pve1",kind,101,op).unwrap(),"UPID:pve1:fixture");
        }
        worker.join().unwrap();
    }
}
