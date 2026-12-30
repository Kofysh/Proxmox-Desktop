# Windows installer

On Windows, build the x64 executable and compile the script with Inno Setup 6.3 or later. Run these commands from the repository root with `ISCC.exe` on PATH.

```powershell
cargo build --release --target x86_64-pc-windows-msvc --bin proxmox-desktop
ISCC.exe installer\ProxmoxDesktop.iss
```

The installer is written to `target\installer` as `proxmox-desktop-0.1.0-setup-win-x64.exe`. The script defaults to AppVersion 0.1.0, the same version as the `proxmox-desktop` package. Pass `/DAppVersion=...` to override that version or `/DBinaryDir=...` if the executable is in a different directory.

The displayed product name is Proxmox Desktop, and the installed executable is `proxmox-desktop.exe`. The script keeps AppId `{BD582587-4B09-4FBF-AC90-09E8F05F293C}` and `UsePreviousAppDir=yes`, so an upgrade replaces the previous installation in the directory already recorded for that id. New installations use `%LOCALAPPDATA%\Programs\ProxmoxDesktop`. On upgrade, the script removes the previous `proxmox-desktop-rs.exe` and the Start menu shortcut named `Proxmox Desktop (Rust)`. Setup uses the current user's profile and runs without elevation.

QEMU opens the official Proxmox noVNC view. LXC opens the official xterm.js view. The default browser uses its own Proxmox session for the same server. With no valid session, sign in through the standard Proxmox web UI on that server, then reopen the console. Desktop credentials and settings, including any certificate exceptions, are separate from the browser.

The installer is a draft. Windows verification should cover compiling the script, installing and uninstalling as a standard user, upgrading an existing install, launching via the Start menu, and opening both console types in the configured default browser.


## Architecture support

The packages workflow builds and tests x64 and ARM64 for both Windows and
Linux. ARM64 Windows is distributed as a portable ZIP; the Inno Setup
installer above remains x64. Linux generates native DEB, RPM, Arch packages
and Flatpak bundles for each architecture. Package scripts identify the
actual executable architecture rather than trusting its filename.
