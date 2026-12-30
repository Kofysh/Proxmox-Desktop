mod credentials;
pub use credentials::CredentialId;

use std::{fmt, io};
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
    BrowserLaunch(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidOrigin => formatter.write_str("Expected a Proxmox HTTP(S) origin"),
            Self::BrowserLaunch(error) => {
                write!(formatter, "Could not open the default browser: {error}")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidOrigin => None,
            Self::BrowserLaunch(error) => Some(error),
        }
    }
}

/// Opens the guest's Proxmox console using the default browser's own session.
///
/// `base` must be an HTTP(S) origin, optionally followed by a single slash.
pub fn open_console(base: &str, node: &str, id: u64, kind: ConsoleKind) -> Result<(), Error> {
    let url = console_url(base, node, id, kind)?;
    open_browser(url.as_str()).map_err(Error::BrowserLaunch)
}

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

#[cfg(windows)]
fn open_browser(url: &str) -> io::Result<()> {
    use std::ptr::null;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide_url: Vec<u16> = url.encode_utf16().chain([0]).collect();
    // SAFETY: wide_url is NUL-terminated and lives through the call.
    // Null optional arguments select the registered default action for the URL.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            null(),
            wide_url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "ShellExecuteW returned {}",
            result as isize
        )))
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn open_browser(url: &str) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    let launcher = "xdg-open";
    #[cfg(target_os = "macos")]
    let launcher = "open";

    let status = std::process::Command::new(launcher).arg(url).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{launcher} exited with {status}")))
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn open_browser(_url: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "No default browser launcher for this platform",
    ))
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
