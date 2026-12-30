use std::io;

pub struct CredentialId {
    server: String,
    principal: String,
    token: bool,
}

impl CredentialId {
    pub fn new(server: &str, principal: &str, token: bool) -> Self {
        Self {
            server: server.to_owned(),
            principal: principal.to_owned(),
            token,
        }
    }

    fn target(&self) -> String {
        format!(
            "ProxmoxDesktop:{}:{}:{}",
            if self.token { "token" } else { "password" },
            hex(self.server.as_bytes()),
            hex(self.principal.as_bytes()),
        )
    }

    pub fn save(&self, secret: &str) -> io::Result<()> {
        if secret.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Empty secret"));
        }
        let encoded = hex(secret.as_bytes());
        platform::save(&self.target(), &encoded)
    }

    pub fn load(&self) -> io::Result<Option<String>> {
        platform::load(&self.target())?
            .map(|encoded| {
                let bytes = unhex(encoded.trim_end_matches(['\r', '\n']))?;
                String::from_utf8(bytes)
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid stored secret"))
            })
            .transpose()
    }

    pub fn forget(&self) -> io::Result<()> {
        platform::forget(&self.target())
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(result, "{byte:02x}");
    }
    result
}

fn unhex(value: &str) -> io::Result<Vec<u8>> {
    if !value.is_ascii() || value.len() % 2 != 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid stored secret"));
    }
    (0..value.len()).step_by(2)
        .map(|index| u8::from_str_radix(&value[index..index + 2], 16)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid stored secret")))
        .collect()
}

#[cfg(windows)]
mod platform {
    use std::{io, ptr, slice};
    use windows_sys::Win32::Security::Credentials::{
        CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };

    fn wide(target: &str) -> Vec<u16> {
        target.encode_utf16().chain([0]).collect()
    }

    pub fn save(target: &str, secret: &str) -> io::Result<()> {
        let mut target = wide(target);
        let mut blob = secret.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: u32::try_from(blob.len())
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Secret too long"))?,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        let success = unsafe { CredWriteW(&credential, 0) };
        let result = if success != 0 { Ok(()) } else { Err(io::Error::last_os_error()) };
        blob.fill(0);
        result
    }

    pub fn load(target: &str) -> io::Result<Option<String>> {
        let target = wide(target);
        let mut credential: *mut CREDENTIALW = ptr::null_mut();
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) } == 0 {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(1168) { Ok(None) } else { Err(error) };
        }
        let value = unsafe {
            let credential_ref = &*credential;
            if credential_ref.CredentialBlob.is_null() || credential_ref.CredentialBlobSize == 0 {
                Vec::new()
            } else {
                slice::from_raw_parts(
                    credential_ref.CredentialBlob,
                    credential_ref.CredentialBlobSize as usize,
                ).to_vec()
            }
        };
        unsafe { CredFree(credential.cast()) };
        String::from_utf8(value).map(Some)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid stored secret"))
    }

    pub fn forget(target: &str) -> io::Result<()> {
        let target = wide(target);
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(1168) { Ok(()) } else { Err(error) }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::{io::{self, Write}, process::{Command, Stdio}};

    pub fn save(target: &str, secret: &str) -> io::Result<()> {
        let mut child = Command::new("secret-tool")
            .args(["store", "--label=Proxmox Desktop", "application", "ProxmoxDesktop", "connection", target])
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        let write = child.stdin.take().ok_or_else(|| io::Error::other("No secret input"))?
            .write_all(secret.as_bytes());
        let status = child.wait()?;
        write?;
        if status.success() { Ok(()) } else { Err(io::Error::other("Keyring refused storage")) }
    }

    pub fn load(target: &str) -> io::Result<Option<String>> {
        let output = Command::new("secret-tool")
            .args(["lookup", "application", "ProxmoxDesktop", "connection", target])
            .stdin(Stdio::null()).output()?;
        if output.status.success() {
            return String::from_utf8(output.stdout).map(Some)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid stored secret"));
        }
        if output.status.code() == Some(1) && output.stderr.is_empty() {
            Ok(None)
        } else {
            Err(io::Error::other("Keyring lookup failed"))
        }
    }

    pub fn forget(target: &str) -> io::Result<()> {
        let output = Command::new("secret-tool")
            .args(["clear", "application", "ProxmoxDesktop", "connection", target])
            .stdin(Stdio::null()).output()?;
        if output.status.success() || (output.status.code() == Some(1) && output.stderr.is_empty()) {
            Ok(())
        } else {
            Err(io::Error::other("Keyring removal failed"))
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use std::io;
    fn unsupported() -> io::Error {
        io::Error::new(io::ErrorKind::Unsupported, "No supported native keyring")
    }
    pub fn save(_: &str, _: &str) -> io::Result<()> { Err(unsupported()) }
    pub fn load(_: &str) -> io::Result<Option<String>> { Err(unsupported()) }
    pub fn forget(_: &str) -> io::Result<()> { Err(unsupported()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_are_bound_to_origin_principal_and_authentication_type() {
        let id = CredentialId::new("https://pve:8006", "user@pam", false);
        assert_ne!(id.target(), CredentialId::new("https://pve:8443", "user@pam", false).target());
        assert_ne!(id.target(), CredentialId::new("https://pve:8006", "other@pam", false).target());
        assert_ne!(id.target(), CredentialId::new("https://pve:8006", "user@pam", true).target());
    }

    #[test]
    fn encoded_secrets_preserve_whitespace_and_unicode() {
        let secret = " leading and trailing\n秘密 ";
        assert_eq!(unhex(&hex(secret.as_bytes())).unwrap(), secret.as_bytes());
        assert!(unhex("invalid").is_err());
    }
}
