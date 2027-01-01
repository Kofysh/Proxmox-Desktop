use desktop_platform::ConsoleKind;
use pve::{Client, Error, Inventory, LoginOutcome, MachineKind, PowerAction, TaskStatus, Topology, TotpChallenge};
use url::Url;

pub enum Membership {
    Standalone,
    Cluster { name: String, quorate: bool },
    Unknown,
}

pub struct Snapshot {
    pub membership: Membership,
    pub hosts: Vec<(String, String)>,
    pub guests: Vec<Guest>,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
#[derive(serde::Serialize,serde::Deserialize)]
pub enum Kind {
    #[default]
    Vm,
    Container,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Vm => "VM",
            Self::Container => "LXC",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[derive(serde::Serialize,serde::Deserialize)]
pub struct GuestKey {
    pub kind: Kind,
    pub id: u64,
}

pub struct Guest {
    pub key: GuestKey,
    pub node: String,
    pub name: String,
    pub status: String,
    pub server: String,
    pub cpu: f64,
    pub mem: u64,
    pub maxmem: u64,
    pub uptime: u64,
    pub tags: String,
    pub counters: [Option<u64>; 4],
}

impl Guest {
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            crate::language::tr("Unnamed guest")
        } else {
            &self.name
        }
    }

    pub fn mem_percent(&self) -> f64 {
        if self.maxmem > 0 {
            self.mem as f64 / self.maxmem as f64 * 100.0
        } else {
            0.0
        }
    }

    pub fn cpu_percent(&self) -> f64 {
        self.cpu * 100.0
    }

    pub fn tags(&self) -> impl Iterator<Item = &str> {
        self.tags
            .split(';')
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
    }

    pub fn uptime_label(&self) -> String {
        match self.uptime {
            0 => "—".into(),
            seconds if seconds < 60 => format!("{seconds}s"),
            seconds if seconds < 3600 => format!("{}m", seconds / 60),
            seconds if seconds < 86400 => {
                format!("{}h {}m", seconds / 3600, seconds % 3600 / 60)
            }
            seconds => format!("{}d {}h", seconds / 86400, seconds % 86400 / 3600),
        }
    }
}

pub(crate) fn host_label(base: &str) -> String {
    Url::parse(base)
        .ok()
        .and_then(|url| {
            let host = url.host_str()?.to_owned();
            match url.port() {
                Some(port) => Some(format!("{host}:{port}")),
                None => Some(host),
            }
        })
        .unwrap_or_else(|| base.trim_end_matches('/').to_owned())
}

impl Snapshot {
    fn from_inventory(inventory: Inventory, server: String) -> Self {
        let membership = match inventory.topology {
            Topology::Standalone => Membership::Standalone,
            Topology::Cluster { name, quorate } => Membership::Cluster { name, quorate },
            Topology::Unknown => Membership::Unknown,
        };
        let mut hosts: Vec<_> = inventory
            .nodes
            .into_iter()
            .map(|node| (node.name, node.status))
            .collect();
        hosts.sort_by(|a, b| a.0.cmp(&b.0));
        let mut guests: Vec<_> = inventory
            .machines
            .into_iter()
            .map(|guest| Guest {
                key: GuestKey {
                    kind: match guest.kind {
                        MachineKind::Qemu => Kind::Vm,
                        MachineKind::Lxc => Kind::Container,
                    },
                    id: guest.id,
                },
                node: guest.node,
                name: guest.name,
                status: guest.status,
                server: server.clone(),
                cpu: guest.cpu,
                mem: guest.mem,
                maxmem: guest.maxmem,
                uptime: guest.uptime,
                tags: guest.tags,
                counters: guest.counters,
            })
            .collect();
        guests.sort_by_key(|guest| guest.key.id);
        Self {
            membership,
            hosts,
            guests,
        }
    }
}

pub enum Credentials {
    Password { username: String, password: String },
    Token { id: String, secret: String },
}

#[derive(Clone)]
pub struct Session {
    base: String,
    pub(crate) client: Client,
}

pub struct TaskUpdate {
    pub upid: String,
    pub status: Option<TaskStatus>,
}

#[derive(Clone)]
pub struct SecondFactor {
    base: String,
    challenge: TotpChallenge,
}

pub struct CertificateReview {
    pub origin: String,
    pub fingerprint: String,
    pub previous: Option<String>,
    pub credentials: Credentials,
}

pub enum Response {
    Certificate(Box<CertificateReview>),
    BackupServer(Result<serde_json::Value,String>),
    Resources(crate::admin::Resources),
    Admin(Result<serde_json::Value, String>, bool),
    Connected(Box<Session>, Snapshot),
    SecondFactor(Box<SecondFactor>),
    SessionExpired,
    CredentialLoaded(Option<String>),
    CredentialSaved,
    CredentialForgotten,
    Refreshed(Snapshot),
    PowerAccepted(String),
    SnapshotNames(GuestKey, String, Vec<String>),
    ActivityRefreshed(Vec<TaskUpdate>),
    #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
    Viewer(crate::console_window::Request),
    Failed(&'static str),
}

#[derive(Clone, Copy)]
#[derive(serde::Serialize,serde::Deserialize)]
pub enum Power {
    Management,
    Start,
    Shutdown,
    Reboot,
}

impl Power {
    pub fn label(self) -> &'static str {
        match self {
            Self::Management => crate::language::tr("Guest operation"),
            Self::Start => crate::language::tr("Start"),
            Self::Shutdown => crate::language::tr("Shutdown"),
            Self::Reboot => crate::language::tr("Reboot"),
        }
    }

    pub fn available(self, status: &str) -> bool {
        match self {
            Self::Management => false,
            Self::Start => status.eq_ignore_ascii_case("stopped"),
            Self::Shutdown | Self::Reboot => status.eq_ignore_ascii_case("running"),
        }
    }
}

pub fn server_origin(input: &str) -> Result<String, &'static str> {
    let url = Url::parse(input.trim())
        .map_err(|_| "Enter a server URL such as https://pve.example:8006.")?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Use an HTTPS server origin with no credentials, path, query, or fragment.");
    }
    Ok(url.origin().ascii_serialization())
}

pub fn connect(base: String, credentials: Credentials) -> Response {
    let pin = crate::preferences::certificate_pin(&base);
    let client = match &credentials {
        Credentials::Password { username, password } => Client::login_with_pin(&base, username, password, pin.as_deref()),
        Credentials::Token { id, secret } => Client::token_with_pin(&base, id, secret, pin.as_deref())
            .map(LoginOutcome::Authenticated),
    };
    match client {
        Ok(LoginOutcome::Authenticated(client)) => connected(base, client),
        Ok(LoginOutcome::SecondFactor(challenge)) => Response::SecondFactor(Box::new(SecondFactor {
            base,
            challenge,
        })),
        Err(Error::Transport(error)) if error.is_connect() => {
            match pve::inspect_certificate(&base) {
                Some(fingerprint) if pin.as_ref() != Some(&fingerprint) => Response::Certificate(Box::new(CertificateReview {
                    origin: base, fingerprint, previous: pin, credentials,
                })),
                _ => Response::Failed("Connection failed. Check the server address and network."),
            }
        }
        Err(Error::InvalidCredentials) => {
            Response::Failed("Check the username, realm, or API token format.")
        }
        Err(_) => Response::Failed(
            "Connection failed. Check the server address, certificate, and credentials.",
        ),
    }
}

impl SecondFactor {
    pub fn complete(&self, otp: &str) -> Response {
        match self.challenge.complete(otp) {
            Ok(client) => connected(self.base.clone(), client),
            Err(Error::InvalidOtp) => Response::Failed("Enter the six-digit authenticator code."),
            Err(_) => Response::Failed(
                "Second-factor authentication failed. Check your code, or cancel and sign in again.",
            ),
        }
    }
}

fn connected(base: String, client: Client) -> Response {
    let Ok(inventory) = client.inventory() else {
        return Response::Failed(
            "Could not load inventory. Check connectivity, credentials, and inventory permissions.",
        );
    };
    let server = host_label(&base);
    Response::Connected(
        Box::new(Session { base, client }),
        Snapshot::from_inventory(inventory, server),
    )
}

impl Session {
    pub fn refresh(&self) -> Response {
        match self.client.inventory() {
            Ok(inventory) => Response::Refreshed(Snapshot::from_inventory(
                inventory,
                host_label(&self.base),
            )),
            Err(error) if error.session_expired() => Response::SessionExpired,
            Err(_) => {
                Response::Failed("Refresh failed. Check connectivity and inventory permissions.")
            }
        }
    }

    pub fn power(&self, node: &str, key: GuestKey, power: Power) -> Response {
        let kind = match key.kind {
            Kind::Vm => MachineKind::Qemu,
            Kind::Container => MachineKind::Lxc,
        };
        let action = match power {
            Power::Management => return Response::Failed("Invalid power action."),
            Power::Start => PowerAction::Start,
            Power::Shutdown => PowerAction::Shutdown,
            Power::Reboot => PowerAction::Reboot,
        };
        match self.client.action(node, kind, key.id, action) {
            Ok(upid) => Response::PowerAccepted(upid),
            Err(e) if e.session_expired() => Response::SessionExpired,
            Err(_) => Response::Failed(
                "Power request could not be confirmed. Refresh inventory before retrying.",
            ),
        }
    }

    pub fn activity(&self, tasks: Vec<(String, String)>) -> Response {
        let results = std::thread::scope(|scope| {
            let workers: Vec<_> = tasks
                .into_iter()
                .map(|(node, upid)| {
                    let task_id = upid.clone();
                    let worker = std::thread::Builder::new()
                        .spawn_scoped(scope, move || self.client.task_status(&node, &upid))
                        .ok();
                    (task_id, worker)
                })
                .collect();
            workers
                .into_iter()
                .map(|(upid, worker)| {
                    let result = worker.and_then(|worker| worker.join().ok());
                    if matches!(&result, Some(Err(e)) if e.session_expired()) {
                        return Err(());
                    }
                    Ok(TaskUpdate { upid, status: result.and_then(Result::ok) })
                })
                .collect::<Result<Vec<_>, ()>>()
        });
        match results {
            Ok(tasks) => Response::ActivityRefreshed(tasks),
            Err(()) => Response::SessionExpired,
        }
    }

    pub fn terminal(&self, node: &str) -> Response {
        self.viewer(node, 0, ConsoleKind::Shell)
    }

    pub fn console(&self, node: &str, key: GuestKey) -> Response {
        let kind = match key.kind {
            Kind::Vm => ConsoleKind::Qemu,
            Kind::Container => ConsoleKind::Lxc,
        };
        self.viewer(node, key.id, kind)
    }

    fn viewer(&self, node: &str, id: u64, kind: ConsoleKind) -> Response {
        #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
        {
            let Ok(url) = desktop_platform::console_url(&self.base, node, id, kind) else {
                return Response::Failed("Invalid console URL.");
            };
            let ticket = match self.client.console_ticket() {
                Ok(ticket) => ticket.unwrap_or_default(),
                Err(Error::SessionExpired) => return Response::SessionExpired,
                Err(_) => return Response::Failed("Could not retrieve the console session."),
            };
            let certificate = match crate::preferences::certificate_pin(&self.base) {
                Some(pin) => match pve::approved_certificate(&self.base, &pin) {
                    Ok(der) => Some(der),
                    Err(_) => return Response::Failed("Console certificate changed or could not be verified. Reconnect and verify it."),
                },
                None => None,
            };
            match crate::console_window::Request::new(url, ticket, certificate) {
                Some(request) => Response::Viewer(request),
                None => Response::Failed("Invalid console session."),
            }
        }
        #[cfg(not(all(feature = "embedded-console", any(windows, target_os = "linux"))))]
        {
            let _ = (node, id, kind);
            Response::Failed("Integrated consoles are unavailable in this build.")
        }
    }

    pub fn display_name(&self) -> &str {
        &self.base
    }
}

pub fn demo() -> Snapshot {
    let server = String::from("demo.lab");
    let hosts = vec![
        ("pve-north".into(), "online".into()),
        ("pve-south".into(), "online".into()),
    ];
    let guests = [
        (
            101,
            Kind::Vm,
            "build-runner",
            "pve-north",
            "running",
            "ci; build",
            0.42,
            6_442_450_944u64,
            8_589_934_592,
            86_400,
        ),
        (
            102,
            Kind::Vm,
            "staging-web",
            "pve-north",
            "running",
            "prod; frontend",
            0.18,
            2_147_483_648,
            4_294_967_296,
            12_600,
        ),
        (
            103,
            Kind::Vm,
            "archive",
            "pve-south",
            "stopped",
            "storage",
            0.0,
            0,
            17_179_869_184,
            0,
        ),
        (
            104,
            Kind::Vm,
            "workstation",
            "pve-south",
            "stopped",
            "desktop",
            0.0,
            0,
            16_106_127_360,
            0,
        ),
        (
            201,
            Kind::Container,
            "metrics",
            "pve-north",
            "running",
            "observability",
            0.07,
            268_435_456,
            536_870_912,
            345_600,
        ),
        (
            202,
            Kind::Container,
            "edge-proxy",
            "pve-south",
            "running",
            "prod; edge",
            0.11,
            134_217_728,
            268_435_456,
            7_200,
        ),
        (
            203,
            Kind::Container,
            "sandbox",
            "pve-south",
            "stopped",
            "lab",
            0.0,
            0,
            268_435_456,
            0,
        ),
    ]
    .into_iter()
    .map(
        |(id, kind, name, node, status, tags, cpu, mem, maxmem, uptime)| Guest {
            key: GuestKey { kind, id },
            name: name.into(),
            node: node.into(),
            status: status.into(),
            server: server.clone(),
            cpu,
            mem,
            maxmem,
            uptime,
            tags: tags.into(),
            counters: [None; 4],
        },
    )
    .collect();
    Snapshot {
        membership: Membership::Cluster {
            name: "Northstar Lab".into(),
            quorate: true,
        },
        hosts,
        guests,
    }
}
