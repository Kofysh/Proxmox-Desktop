use std::{process::{Child,Command,Stdio},time::Duration};
use super::{egui,tr};

pub struct Tray(Child);
impl Drop for Tray {
    fn drop(&mut self) {
        let _=self.0.kill();
        let _=self.0.wait();
    }
}

fn launch()->std::io::Result<Child> {
    #[cfg(target_os="linux")]
    let mut command={
        let mut c=Command::new("yad");
        c.args(["--notification","--image=computer","--text=Proxmox Desktop","--command=quit"]);
        c
    };
    #[cfg(windows)]
    let mut command={
        use std::os::windows::process::CommandExt;
        let mut c=Command::new("powershell.exe");
        c.creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-STA","-Command",r#"
            Add-Type -AssemblyName System.Windows.Forms
            Add-Type -AssemblyName System.Drawing
            $tray = New-Object System.Windows.Forms.NotifyIcon
            $tray.Icon = [System.Drawing.SystemIcons]::Application
            $tray.Text = 'Proxmox Desktop'
            $tray.add_Click({ [System.Windows.Forms.Application]::ExitThread() })
            $tray.Visible = $true
            try { [System.Windows.Forms.Application]::Run() } finally { $tray.Dispose() }
        "#]);
        c
    };
    #[cfg(any(target_os="linux",windows))]
    return command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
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
        *tray=launch().ok().map(Tray);
        if tray.is_some() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            ui.ctx().request_repaint_after(Duration::from_millis(400));
        } else {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }
}
