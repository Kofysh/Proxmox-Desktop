mod credentials;
pub use credentials::CredentialId;

use std::fmt;
use url::{Host, Url};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleKind {
    Qemu,
    Lxc,
    Shell,
}

#[derive(Debug)]
pub enum Error {
    InvalidOrigin,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidOrigin => formatter.write_str("Expected a Proxmox HTTP(S) origin"),
        }
    }
}

impl std::error::Error for Error {}

pub fn console_url(base: &str, node: &str, id: u64, kind: ConsoleKind) -> Result<Url, Error> {
    let (scheme, rest) = base.split_once("://").ok_or(Error::InvalidOrigin)?;
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    // Check the original input before the URL parser normalizes it.
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        || authority.is_empty()
        || authority.contains(['/', '\\', '@', '?', '#'])
        || authority.ends_with(':')
        || authority
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(Error::InvalidOrigin);
    }

    let mut url = Url::parse(base).map_err(|_| Error::InvalidOrigin)?;
    if let Some(Host::Domain(domain)) = url.host()
        && !domain
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(Error::InvalidOrigin);
    }
    let (console, viewer) = match kind {
        ConsoleKind::Qemu => ("kvm", "novnc"),
        ConsoleKind::Lxc => ("lxc", "xtermjs"),
        ConsoleKind::Shell => ("shell", "xtermjs"),
    };
    url.query_pairs_mut()
        .append_pair("console", console)
        .append_pair(viewer, "1");
    if kind != ConsoleKind::Shell {
        url.query_pairs_mut().append_pair("vmid", &id.to_string());
    }
    url.query_pairs_mut().append_pair("node", node);
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_qemu_novnc_url() {
        let url =
            console_url("https://pve.example:8006", "node-1", 100, ConsoleKind::Qemu).unwrap();
        assert_eq!(
            url.as_str(),
            "https://pve.example:8006/?console=kvm&novnc=1&vmid=100&node=node-1"
        );
    }

    #[test]
    fn builds_lxc_xtermjs_url_with_encoded_node() {
        let url = console_url(
            "https://[2001:db8::1]:8006/",
            "nœud &node=other#?",
            u64::MAX,
            ConsoleKind::Lxc,
        )
        .unwrap();
        assert_eq!(
            url.as_str(),
            "https://[2001:db8::1]:8006/?console=lxc&xtermjs=1&vmid=18446744073709551615&node=n%C5%93ud+%26node%3Dother%23%3F"
        );
    }

    #[test]
    fn rejects_invalid_or_non_origin_bases() {
        for base in [
            "",
            "pve.example:8006",
            "ftp://pve.example",
            "file:///etc/passwd",
            "https:////pve.example",
            "https://",
            "https://[::1",
            "https://pve.example:65536",
            "https://pve.example:",
            "https://pve.example%22",
            "https://user:p%40ss@pve.example",
            "https://@pve.example",
            "https://pve.example/?token=secret",
            "https://pve.example/#secret",
            "https://pve.example/api2/json",
            "https://pve.example/a/..",
            "https://pve.example//",
            "https://pve.example\\",
            "https://pve.exa\tmple",
            " https://pve.example",
        ] {
            assert!(
                matches!(
                    console_url(base, "node", 100, ConsoleKind::Qemu),
                    Err(Error::InvalidOrigin)
                ),
                "{base:?}"
            );
        }
    }
}
