//! Blocking client for the Proxmox VE JSON API.

pub mod admin;
mod tls;
pub use tls::{approved_certificate, inspect_certificate};
mod transfers;
pub use transfers::Transfer;
mod operations;
pub use operations::Operation;

use std::{
    fmt,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{
    Method, StatusCode, Url,
    blocking::{Client as HttpClient, RequestBuilder, Response},
    header::{ACCEPT, AUTHORIZATION, COOKIE, HeaderValue},
    redirect::Policy,
};
use serde::{Deserialize, de::DeserializeOwned};

#[derive(Debug, Clone, PartialEq)]
pub struct Inventory {
    pub topology: Topology,
    pub nodes: Vec<Node>,
    pub machines: Vec<Machine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Topology {
    Standalone,
    Cluster { name: String, quorate: bool },
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Node {
    #[serde(rename = "node")]
    pub name: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Machine {
    pub id: u64,
    pub node: String,
    pub kind: MachineKind,
    pub name: String,
    pub status: String,
    pub cpu: f64,
    pub mem: u64,
    pub maxmem: u64,
    pub uptime: u64,
    pub tags: String,
    pub counters: [Option<u64>; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MachineKind {
    Qemu,
    Lxc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Start,
    Shutdown,
    Reboot,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TaskStatus {
    pub status: String,
    #[serde(rename = "exitstatus")]
    pub exit_status: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    InvalidBase,
    InvalidCredentials,
    SecondFactorRequired,
    InvalidOtp,
    SessionExpired,
    InvalidNode,
    InvalidTaskId,
    Transport(reqwest::Error),
    Http(StatusCode),
    InvalidResponse,
    InvalidCertificate,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBase => formatter.write_str("Expected an HTTPS Proxmox URL"),
            Self::InvalidCredentials => formatter.write_str("Invalid Proxmox credentials"),
            Self::SecondFactorRequired => formatter.write_str("Proxmox requires a second factor"),
            Self::InvalidOtp => formatter.write_str("Enter a six-digit TOTP code"),
            Self::SessionExpired => formatter.write_str("The Proxmox session has expired"),
            Self::InvalidNode => formatter.write_str("Invalid Proxmox node name"),
            Self::InvalidTaskId => formatter.write_str("Invalid Proxmox task ID"),
            Self::Transport(error) => write!(formatter, "Proxmox request failed: {error}"),
            Self::Http(status) => write!(formatter, "Proxmox returned HTTP {status}"),
            Self::InvalidResponse => formatter.write_str("Invalid Proxmox API response"),
            Self::InvalidCertificate => formatter.write_str("Invalid certificate fingerprint"),
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    pub fn session_expired(&self) -> bool {
        matches!(self, Self::SessionExpired | Self::Http(StatusCode::UNAUTHORIZED))
    }
}

#[derive(Clone)]
pub struct Client {
    http: HttpClient,
    base: Url,
    auth: Arc<Mutex<Auth>>,
}

const RENEW_INTERVAL: Duration = Duration::from_secs(90 * 60);

enum Auth {
    Ticket {
        cookie: HeaderValue,
        csrf: HeaderValue,
        username: String,
        renewed_at: Instant,
    },
    Token(HeaderValue),
}

pub enum LoginOutcome {
    Authenticated(Client),
    SecondFactor(TotpChallenge),
}

#[derive(Clone)]
pub struct TotpChallenge {
    http: HttpClient,
    base: Url,
    username: String,
    ticket: HeaderValue,
}

impl TotpChallenge {
    pub fn complete(&self, otp: &str) -> Result<Client, Error> {
        let response = totp_response(otp)?;
        let challenge = self.ticket.to_str().map_err(|_| Error::InvalidResponse)?;
        let ticket: Ticket = read(
            self.http
                .post(endpoint(&self.base, &["access", "ticket"]))
                .header(ACCEPT, "application/json")
                .form(&[
                    ("username", self.username.as_str()),
                    ("password", response.as_str()),
                    ("tfa-challenge", challenge),
                ]),
        )?;
        Client::from_ticket(self.http.clone(), self.base.clone(), &self.username, ticket)
    }
}

fn totp_response(otp: &str) -> Result<String, Error> {
    let otp = otp.trim();
    if otp.len() != 6 || !otp.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Error::InvalidOtp);
    }
    Ok(format!("totp:{otp}"))
}

fn ticket_auth(ticket: Ticket, username: &str, now: Instant) -> Result<Auth, Error> {
    if ticket.ticket.starts_with("PVE:!tfa!") {
        return Err(Error::SecondFactorRequired);
    }
    if !ticket.ticket.starts_with("PVE:") || ticket.ticket.len() <= 4 || ticket.ticket.contains(';') {
        return Err(Error::InvalidResponse);
    }
    let csrf = ticket.csrf.filter(|value| !value.is_empty()).ok_or(Error::InvalidResponse)?;
    Ok(Auth::Ticket {
        cookie: sensitive_header(&format!("PVEAuthCookie={}", ticket.ticket))
            .map_err(|_| Error::InvalidResponse)?,
        csrf: sensitive_header(&csrf).map_err(|_| Error::InvalidResponse)?,
        username: username.to_owned(),
        renewed_at: now,
    })
}

fn renewal_due(auth: &Auth, now: Instant) -> bool {
    matches!(auth, Auth::Ticket { renewed_at, .. }
        if now.saturating_duration_since(*renewed_at) >= RENEW_INTERVAL)
}

impl Client {
    /// Signs in with a realm-qualified name such as `user@pam`.
    /// The base URL includes HTTPS and the port if it differs from 443.
    pub fn login(base: &str, username: &str, password: &str) -> Result<LoginOutcome, Error> {
        Self::login_with_pin(base, username, password, None)
    }

    pub fn login_with_pin(base: &str, username: &str, password: &str, pin: Option<&str>) -> Result<LoginOutcome, Error> {
        let (user, realm) = username
            .trim()
            .split_once('@')
            .ok_or(Error::InvalidCredentials)?;
        if user.is_empty() || realm.is_empty() || realm.contains('@') || password.is_empty() {
            return Err(Error::InvalidCredentials);
        }

        let (http, base) = transport_with_pin(base, pin)?;
        let ticket: Ticket = read(
            http.post(endpoint(&base, &["access", "ticket"]))
                .header(ACCEPT, "application/json")
                .form(&[("username", username.trim()), ("password", password)]),
        )?;
        if ticket.ticket.starts_with("PVE:!tfa!") {
            return Ok(LoginOutcome::SecondFactor(TotpChallenge {
                http,
                base,
                username: username.trim().to_owned(),
                ticket: sensitive_header(&ticket.ticket).map_err(|_| Error::InvalidResponse)?,
            }));
        }
        Self::from_ticket(http, base, username.trim(), ticket).map(LoginOutcome::Authenticated)
    }

    fn from_ticket(
        http: HttpClient,
        base: Url,
        username: &str,
        ticket: Ticket,
    ) -> Result<Self, Error> {
        Ok(Self {
            http,
            base,
            auth: Arc::new(Mutex::new(ticket_auth(ticket, username, Instant::now())?)),
        })
    }

    fn renew_if_due(&self) -> Result<(), Error> {
        let mut auth = self.auth.lock().map_err(|_| Error::InvalidResponse)?;
        if !renewal_due(&auth, Instant::now()) {
            return Ok(());
        }
        let Auth::Ticket { cookie, username, .. } = &*auth else {
            return Ok(());
        };
        let password = cookie.to_str().ok()
            .and_then(|value| value.strip_prefix("PVEAuthCookie="))
            .ok_or(Error::InvalidResponse)?;
        let ticket: Ticket = read(
            self.http
                .post(endpoint(&self.base, &["access", "ticket"]))
                .header(ACCEPT, "application/json")
                .form(&[("username", username.as_str()), ("password", password)]),
        ).map_err(|error| match error {
            Error::Http(StatusCode::UNAUTHORIZED) => Error::SessionExpired,
            other => other,
        })?;
        let renewed = ticket_auth(ticket, username, Instant::now())?;
        *auth = renewed;
        Ok(())
    }

    pub fn console_ticket(&self) -> Result<Option<String>, Error> {
        self.renew_if_due()?;
        let auth = self.auth.lock().map_err(|_| Error::InvalidResponse)?;
        match &*auth {
            Auth::Ticket { cookie, .. } => cookie.to_str().ok()
                .and_then(|value| value.strip_prefix("PVEAuthCookie="))
                .map(|ticket| Some(ticket.to_owned()))
                .ok_or(Error::InvalidResponse),
            Auth::Token(_) => Ok(None),
        }
    }

    /// Authenticates with a token ID of the form `user@realm!tokenid`.
    pub fn token(base: &str, token_id: &str, secret: &str) -> Result<Self, Error> {
        Self::token_with_pin(base, token_id, secret, None)
    }

    pub fn token_with_pin(base: &str, token_id: &str, secret: &str, pin: Option<&str>) -> Result<Self, Error> {
        let (user, suffix) = token_id.split_once('@').ok_or(Error::InvalidCredentials)?;
        let (realm, token) = suffix.split_once('!').ok_or(Error::InvalidCredentials)?;
        if [user, realm, token, secret].iter().any(|part| {
            part.is_empty()
                || part.bytes().any(|byte| {
                    !byte.is_ascii_graphic() || matches!(byte, b'@' | b'!' | b'=' | b',' | b';')
                })
        }) {
            return Err(Error::InvalidCredentials);
        }

        let (http, base) = transport_with_pin(base, pin)?;
        let client = Self {
            http,
            base,
            auth: Arc::new(Mutex::new(Auth::Token(sensitive_header(&format!(
                "PVEAPIToken={token_id}={secret}"
            ))?))),
        };
        let _: Vec<Node> = read(client.request(Method::GET, &["nodes"]))?;
        Ok(client)
    }

    pub fn inventory(&self) -> Result<Inventory, Error> {
        self.renew_if_due()?;
        let (nodes, resources, cluster_status) = std::thread::scope(|scope| {
            let nodes = scope.spawn(|| read::<Vec<Node>>(self.request(Method::GET, &["nodes"])));
            let resources = scope.spawn(|| read::<Vec<Guest>>(
                self.request(Method::GET, &["cluster", "resources"])
                    .query(&[("type", "vm")]),
            ));
            let status = scope.spawn(|| read::<Vec<ClusterStatus>>(
                self.request(Method::GET, &["cluster", "status"]),
            ));
            (nodes.join(), resources.join(), status.join())
        });
        let mut nodes = nodes.map_err(|_| Error::InvalidResponse)??;
        nodes.sort_by(|left, right| left.name.cmp(&right.name));
        let mut machines: Vec<Machine> = resources.map_err(|_| Error::InvalidResponse)??
            .into_iter().map(Machine::from).collect();
        machines.sort_by(|left, right| (&left.node, left.id).cmp(&(&right.node, right.id)));
        let topology = match cluster_status.map_err(|_| Error::InvalidResponse)? {
            Ok(entries) => topology(&entries),
            Err(Error::Http(StatusCode::FORBIDDEN | StatusCode::NOT_FOUND)) => Topology::Unknown,
            Err(error) => return Err(error),
        };

        Ok(Inventory {
            topology,
            nodes,
            machines,
        })
    }

    /// Submits one power action and returns the server's task UPID.
    pub fn action(
        &self,
        node: &str,
        kind: MachineKind,
        id: u64,
        action: PowerAction,
    ) -> Result<String, Error> {
        validate_node(node)?;
        self.renew_if_due()?;

        let kind = match kind {
            MachineKind::Qemu => "qemu",
            MachineKind::Lxc => "lxc",
        };
        let action = match action {
            PowerAction::Start => "start",
            PowerAction::Shutdown => "shutdown",
            PowerAction::Reboot => "reboot",
        };
        read(self.request(
            Method::POST,
            &["nodes", node, kind, &id.to_string(), "status", action],
        ))
    }

    pub fn task_status(&self, node: &str, upid: &str) -> Result<TaskStatus, Error> {
        validate_node(node)?;
        if matches!(upid, "" | "." | "..") {
            return Err(Error::InvalidTaskId);
        }
        self.renew_if_due()?;
        read(self.request(Method::GET, &["nodes", node, "tasks", upid, "status"]))
    }

    fn request(&self, method: Method, path: &[&str]) -> RequestBuilder {
        let include_csrf = method != Method::GET;
        let request = self
            .http
            .request(method, endpoint(&self.base, path))
            .header(ACCEPT, "application/json");
        let auth = self.auth.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match &*auth {
            Auth::Ticket { cookie, csrf, .. } => {
                let request = request.header(COOKIE, cookie.clone());
                if include_csrf {
                    return request.header("csrfpreventiontoken", csrf.clone());
                }
                request
            }
            Auth::Token(value) => request.header(AUTHORIZATION, value.clone()),
        }
    }
}

fn validate_node(node: &str) -> Result<(), Error> {
    if matches!(node, "" | "." | "..")
        || !node
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(Error::InvalidNode);
    }
    Ok(())
}

#[cfg(test)]
fn transport(base: &str) -> Result<(HttpClient, Url), Error> {
    transport_with_pin(base, None)
}

fn http_builder() -> reqwest::blocking::ClientBuilder {
    HttpClient::builder().https_only(true).redirect(Policy::none())
        .retry(reqwest::retry::never()).timeout(Duration::from_secs(20))
}

fn transport_with_pin(base: &str, pin: Option<&str>) -> Result<(HttpClient, Url), Error> {
    let base = api_base(base)?;
    let mut builder = http_builder();
    if let Some(pin) = pin {
        builder = builder.use_preconfigured_tls(tls::pinned(pin)?);
    }
    let http = builder.build()
        .map_err(|error| Error::Transport(error.without_url()))?;
    Ok((http, base))
}

fn api_base(base: &str) -> Result<Url, Error> {
    let mut url = Url::parse(base).map_err(|_| Error::InvalidBase)?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Error::InvalidBase);
    }
    let path = url.path().trim_end_matches('/');
    if path.ends_with("/api2/json") {
        let path = path.to_owned();
        url.set_path(&path);
    } else {
        url.set_path(&format!("{path}/api2/json"));
    }
    Ok(url)
}

fn endpoint(base: &Url, segments: &[&str]) -> Url {
    const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');

    let mut path = base.path().to_owned();
    for segment in segments {
        path.push('/');
        path.extend(utf8_percent_encode(segment, PATH_SEGMENT));
    }
    let mut url = base.clone();
    url.set_path(&path);
    url
}

fn sensitive_header(value: &str) -> Result<HeaderValue, Error> {
    let mut header = HeaderValue::from_str(value).map_err(|_| Error::InvalidCredentials)?;
    header.set_sensitive(true);
    Ok(header)
}

fn read<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, Error> {
    let response = request
        .send()
        .map_err(|error| Error::Transport(error.without_url()))?;
    decode(response)
}

fn decode<T: DeserializeOwned>(response: Response) -> Result<T, Error> {
    if !response.status().is_success() {
        return Err(Error::Http(response.status()));
    }
    response
        .json::<Envelope<T>>()
        .map(|envelope| envelope.data)
        .map_err(|error| {
            if error.is_decode() {
                Error::InvalidResponse
            } else {
                Error::Transport(error.without_url())
            }
        })
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
}

#[derive(Deserialize)]
struct Ticket {
    ticket: String,
    #[serde(rename = "CSRFPreventionToken")]
    csrf: Option<String>,
}

#[derive(Deserialize)]
struct Guest {
    vmid: u64,
    node: String,
    #[serde(rename = "type")]
    kind: MachineKind,
    name: Option<String>,
    status: Option<String>,
    #[serde(default)]
    cpu: f64,
    #[serde(default)]
    mem: u64,
    #[serde(default)]
    maxmem: u64,
    #[serde(default)]
    uptime: u64,
    #[serde(default)]
    tags: Option<String>,
    netin: Option<u64>, netout: Option<u64>, disk: Option<u64>, maxdisk: Option<u64>,
}

impl From<Guest> for Machine {
    fn from(guest: Guest) -> Self {
        Self {
            id: guest.vmid,
            node: guest.node,
            kind: guest.kind,
            name: guest
                .name
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| guest.vmid.to_string()),
            status: guest.status.unwrap_or_else(|| "unknown".into()),
            cpu: guest.cpu,
            mem: guest.mem,
            maxmem: guest.maxmem,
            uptime: guest.uptime,
            tags: guest.tags.unwrap_or_default(),
            counters: [guest.netin, guest.netout, guest.disk, guest.maxdisk],
        }
    }
}

#[derive(Deserialize)]
struct ClusterStatus {
    #[serde(rename = "type")]
    kind: String,
    name: Option<String>,
    quorate: Option<ApiBool>,
    nodeid: Option<u64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ApiBool {
    Bool(bool),
    Number(u8),
}

fn topology(entries: &[ClusterStatus]) -> Topology {
    if let Some(cluster) = entries.iter().find(|entry| entry.kind == "cluster") {
        let Some(name) = cluster.name.as_ref().filter(|name| !name.is_empty()) else {
            return Topology::Unknown;
        };
        let quorate = match cluster.quorate {
            Some(ApiBool::Bool(value)) => value,
            Some(ApiBool::Number(0)) => false,
            Some(ApiBool::Number(1)) => true,
            _ => return Topology::Unknown,
        };
        return Topology::Cluster {
            name: name.clone(),
            quorate,
        };
    }
    // Proxmox synthesizes nodeid 0 for the local node when no cluster is configured.
    if matches!(entries, [node] if node.kind == "node" && node.nodeid == Some(0)) {
        Topology::Standalone
    } else {
        Topology::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_topology(json: &str) -> Topology {
        let envelope: Envelope<Vec<ClusterStatus>> = serde_json::from_str(json).unwrap();
        topology(&envelope.data)
    }

    #[test]
    fn configured_single_node_cluster_remains_a_cluster() {
        assert_eq!(
            parse_topology(
                r#"{"data":[{"type":"cluster","name":"lab","nodes":1,"quorate":0},
                   {"type":"node","nodeid":1,"name":"host-a"}]}"#
            ),
            Topology::Cluster {
                name: "lab".into(),
                quorate: false,
            }
        );
        assert_eq!(
            parse_topology(r#"{"data":[{"type":"cluster","name":"lab","quorate":true}]}"#),
            Topology::Cluster {
                name: "lab".into(),
                quorate: true,
            }
        );
    }

    #[test]
    fn distinguishes_standalone_from_incomplete_topology() {
        assert_eq!(
            parse_topology(r#"{"data":[{"type":"node","nodeid":0,"local":1,"name":"host-a"}]}"#),
            Topology::Standalone
        );
        for json in [
            r#"{"data":[]}"#,
            r#"{"data":[{"type":"node","nodeid":1,"name":"host-a"}]}"#,
            r#"{"data":[{"type":"cluster","name":"lab","quorate":2}]}"#,
            r#"{"data":[{"type":"cluster","name":"lab"},{"type":"node","nodeid":0}]}"#,
        ] {
            assert_eq!(parse_topology(json), Topology::Unknown);
        }
    }

    #[test]
    fn parses_qemu_and_lxc_with_optional_guest_metadata() {
        let envelope: Envelope<Vec<Guest>> = serde_json::from_str(
            r#"{"data":[{"vmid":100,"node":"host-a","type":"qemu","name":"debian","status":"running"},
                 {"vmid":101,"node":"host-b","type":"lxc"}]}"#,
        )
        .unwrap();
        let machines: Vec<_> = envelope.data.into_iter().map(Machine::from).collect();
        assert_eq!(
            machines,
            [
                Machine {
                    id: 100,
                    node: "host-a".into(),
                    kind: MachineKind::Qemu,
                    name: "debian".into(),
                    status: "running".into(),
                    cpu: 0.0,
                    mem: 0,
                    maxmem: 0,
                    uptime: 0,
                    tags: String::new(),
                    counters: [None; 4],
                },
                Machine {
                    id: 101,
                    node: "host-b".into(),
                    kind: MachineKind::Lxc,
                    name: "101".into(),
                    status: "unknown".into(),
                    cpu: 0.0,
                    mem: 0,
                    maxmem: 0,
                    uptime: 0,
                    tags: String::new(),
                    counters: [None; 4],
                }
            ]
        );
    }

    #[test]
    fn parses_guest_metrics_and_tags() {
        let envelope: Envelope<Vec<Guest>> = serde_json::from_str(
            r#"{"data":[{"vmid":100,"node":"host-a","type":"qemu","name":"debian",
                 "status":"running","cpu":0.25,"mem":512,"maxmem":1024,"uptime":90,
                 "tags":"prod; frontend"}]}"#,
        )
        .unwrap();
        let machine = Machine::from(envelope.data.into_iter().next().unwrap());
        assert_eq!(machine.cpu, 0.25);
        assert_eq!(machine.mem, 512);
        assert_eq!(machine.maxmem, 1024);
        assert_eq!(machine.uptime, 90);
        assert_eq!(machine.tags, "prod; frontend");
    }

    #[test]
    fn validates_and_normalizes_base_urls() {
        for input in [
            "http://host.invalid:8006",
            "https://example:example@host.invalid",
            "https://host.invalid/?next=elsewhere",
            "https://host.invalid/#fragment",
        ] {
            assert!(matches!(api_base(input), Err(Error::InvalidBase)));
        }
        for input in [
            "https://host.invalid:8006/pve/",
            "https://host.invalid:8006/pve/api2/json/",
        ] {
            let url = endpoint(&api_base(input).unwrap(), &["nodes", "host-a"]);
            assert_eq!(
                url.as_str(),
                "https://host.invalid:8006/pve/api2/json/nodes/host-a"
            );
        }
    }

    #[test]
    fn encodes_task_id_as_one_path_segment() {
        let base = api_base("https://host.invalid:8006").unwrap();
        let url = endpoint(
            &base,
            &[
                "nodes",
                "host-a",
                "tasks",
                "UPID:host-a:user@pam!token:/%?#",
                "status",
            ],
        );
        assert_eq!(
            url.as_str(),
            "https://host.invalid:8006/api2/json/nodes/host-a/tasks/UPID%3Ahost-a%3Auser%40pam%21token%3A%2F%25%3F%23/status"
        );
    }

    #[test]
    fn parses_running_and_stopped_tasks() {
        for (json, status, exit_status) in [
            (r#"{"data":{"status":"running"}}"#, "running", None),
            (
                r#"{"data":{"status":"stopped","exitstatus":"OK"}}"#,
                "stopped",
                Some("OK"),
            ),
        ] {
            let envelope: Envelope<TaskStatus> = serde_json::from_str(json).unwrap();
            assert_eq!(envelope.data.status, status);
            assert_eq!(envelope.data.exit_status.as_deref(), exit_status);
        }
    }

    #[test]
    fn ticket_headers_are_sensitive_and_csrf_is_only_sent_for_post() {
        let (http, base) = transport("https://host.invalid").unwrap();
        let client = Client {
            http,
            base,
            auth: Arc::new(Mutex::new(Auth::Ticket {
                cookie: sensitive_header("PVEAuthCookie=PVE:fixture").unwrap(),
                csrf: sensitive_header("fixture").unwrap(),
                username: "fixture@pam".into(),
                renewed_at: Instant::now(),
            })),
        };
        let read_request = client.request(Method::GET, &["nodes"]).build().unwrap();
        assert!(read_request.headers()[COOKIE].is_sensitive());
        assert_eq!(client.console_ticket().unwrap().as_deref(), Some("PVE:fixture"));
        assert!(!read_request.headers().contains_key("csrfpreventiontoken"));
        let write_request = client.request(Method::POST, &["nodes"]).build().unwrap();
        assert!(write_request.headers()["csrfpreventiontoken"].is_sensitive());
        assert!(matches!(
            client.action("../host", MachineKind::Qemu, 100, PowerAction::Start),
            Err(Error::InvalidNode)
        ));
    }

    #[test]
    fn api_token_header_is_sensitive_and_needs_no_csrf() {
        let (http, base) = transport("https://host.invalid").unwrap();
        let client = Client {
            http,
            base,
            auth: Arc::new(Mutex::new(Auth::Token(sensitive_header("PVEAPIToken=fixture@pam!fixture=fixture").unwrap()))),
        };
        let request = client.request(Method::POST, &["nodes"]).build().unwrap();
        assert!(request.headers()[AUTHORIZATION].is_sensitive());
        assert!(!request.headers().contains_key(COOKIE));
        assert!(!request.headers().contains_key("csrfpreventiontoken"));
        assert_eq!(client.console_ticket().unwrap(), None);
    }

    #[test]
    fn totp_requires_exactly_six_ascii_digits() {
        assert_eq!(totp_response(" 001234 ").unwrap(), "totp:001234");
        for invalid in ["", "12345", "1234567", "123x56", "１２３４５６"] {
            assert!(matches!(totp_response(invalid), Err(Error::InvalidOtp)));
        }
    }

    #[test]
    fn challenge_cannot_be_used_as_an_authenticated_ticket() {
        let ticket = Ticket {
            ticket: "PVE:!tfa!fixture".into(),
            csrf: Some("fixture".into()),
        };
        assert!(matches!(ticket_auth(ticket, "user@pam", Instant::now()), Err(Error::SecondFactorRequired)));
    }

    #[test]
    fn only_password_sessions_need_renewal() {
        let now = Instant::now();
        let auth = ticket_auth(
            Ticket { ticket: "PVE:fixture".into(), csrf: Some("csrf".into()) },
            "user@pam",
            now,
        ).unwrap();
        assert!(!renewal_due(&auth, now + RENEW_INTERVAL - Duration::from_secs(1)));
        assert!(renewal_due(&auth, now + RENEW_INTERVAL));
        let token = Auth::Token(sensitive_header("PVEAPIToken=fixture").unwrap());
        assert!(!renewal_due(&token, now + RENEW_INTERVAL));
    }

}
