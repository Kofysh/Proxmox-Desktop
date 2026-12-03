use desktop_platform::{ConsoleKind, open_console};
use pve::{Client, Inventory, MachineKind, PowerAction, Topology};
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
}

impl Guest {
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            "Unnamed guest"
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

fn host_label(base: &str) -> String {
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
    client: Client,
}

pub enum Response {
    Connected(Box<Session>, Snapshot),
    Refreshed(Snapshot),
    PowerAccepted(String),
    ActivityRefreshed(Vec<Option<(String, Option<String>)>>),
    ConsoleOpened,
    Failed(&'static str),
}

#[derive(Clone, Copy)]
pub enum Power {
    Start,
    Shutdown,
    Reboot,
}

impl Power {
    pub fn label(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Shutdown => "Shutdown",
            Self::Reboot => "Reboot",
        }
    }

    pub fn available(self, status: &str) -> bool {
        match self {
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
    let client = match credentials {
        Credentials::Password { username, password } => Client::login(&base, &username, &password),
        Credentials::Token { id, secret } => Client::token(&base, &id, &secret),
    };
    let Ok(client) = client else {
        return Response::Failed(
            "Connection failed. Check the server address, certificate, and credentials.",
        );
    };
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
            Power::Start => PowerAction::Start,
            Power::Shutdown => PowerAction::Shutdown,
            Power::Reboot => PowerAction::Reboot,
        };
        match self.client.action(node, kind, key.id, action) {
            Ok(upid) => Response::PowerAccepted(upid),
            Err(_) => Response::Failed(
                "Power request could not be confirmed. Refresh inventory before retrying.",
            ),
        }
    }

    pub fn activity(&self, tasks: Vec<(String, String)>) -> Response {
        let results = tasks
            .into_iter()
            .map(|(node, upid)| {
                self.client
                    .task_status(&node, &upid)
                    .ok()
                    .map(|task| (task.status, task.exit_status))
            })
            .collect();
        Response::ActivityRefreshed(results)
    }

    pub fn console(&self, node: &str, key: GuestKey) -> Response {
        let kind = match key.kind {
            Kind::Vm => ConsoleKind::Qemu,
            Kind::Container => ConsoleKind::Lxc,
        };
        match open_console(&self.base, node, key.id, kind) {
            Ok(()) => Response::ConsoleOpened,
            Err(_) => Response::Failed("Could not open the console in your browser."),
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
