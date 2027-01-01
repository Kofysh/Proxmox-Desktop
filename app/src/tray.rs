use std::{process::{Child,Command,Stdio},time::Duration};
use super::{egui,tr};

pub struct Tray(Child, Option<std::path::PathBuf>);
impl Drop for Tray {
    fn drop(&mut self) {
        let _=self.0.kill();
        let _=self.0.wait();
        if let Some(path) = self.1.take() { let _ = std::fs::remove_file(path); }
    }
}

fn launch()->std::io::Result<Tray> {
    #[cfg(target_os="linux")]
    let (mut command, temporary_icon) = {
        use std::io::Write;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let path = std::env::temp_dir().join(format!("proxmox-desktop-{}-{stamp}.png", std::process::id()));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
        if let Err(error) = file.write_all(include_bytes!("../../installer/linux/icons/hicolor/64x64/apps/io.github.Kofysh.ProxmoxDesktop.png")) {
            let _ = std::fs::remove_file(&path);
            return Err(error);
        }
        let mut c = Command::new("yad");
        c.args(["--notification", "--image"]).arg(&path).args(["--text=Proxmox Desktop", "--command=quit"]);
        (c, Some(path))
    };
    #[cfg(windows)]
    let (mut command, temporary_icon)={
        use std::os::windows::process::CommandExt;
        let mut c=Command::new("powershell.exe");
        c.env("PROXMOX_DESKTOP_EXE", std::env::current_exe()?);
        c.creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-STA","-Command",r#"
            Add-Type -AssemblyName System.Windows.Forms
            Add-Type -AssemblyName System.Drawing
            $tray = New-Object System.Windows.Forms.NotifyIcon
            $icon = [System.Drawing.Icon]::ExtractAssociatedIcon($env:PROXMOX_DESKTOP_EXE)
            $tray.Icon = $icon
            $tray.Text = 'Proxmox Desktop'
            $tray.add_Click({ [System.Windows.Forms.Application]::ExitThread() })
            $tray.Visible = $true
            try { [System.Windows.Forms.Application]::Run() } finally { $tray.Dispose(); $icon.Dispose() }
        "#]);
        (c, None)
    };
    #[cfg(any(target_os="linux",windows))]
    {
        match command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(child) => return Ok(Tray(child, temporary_icon)),
            Err(error) => {
                if let Some(path) = temporary_icon { let _ = std::fs::remove_file(path); }
                return Err(error);
            }
        }
    }
    #[cfg(not(any(target_os="linux",windows)))]
    Err(std::io::Error::other("Tray not supported"))
}

pub fn poll(ui:&mut egui::Ui,tray:&mut Option<Tray>) {
    if let Some(icon)=tray {
        let minimized=ui.input(|i|i.viewport().minimized);
        if !matches!(icon.0.try_wait(),Ok(None)) || minimized==Some(false) && ui.input(|i| i.focused) {
            *tray=None;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
        } else { ui.ctx().request_repaint_after(Duration::from_millis(300)); }
    }
}

pub fn minimize_button(ui:&mut egui::Ui,tray:&mut Option<Tray>) {
    if tray.is_none() && ui.button(tr("Minimize to tray")).clicked() {
        *tray=launch().ok();
        if tray.is_some() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            ui.ctx().request_repaint_after(Duration::from_millis(400));
        } else {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }
}
