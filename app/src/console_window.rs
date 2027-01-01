use std::{
    io::{BufRead, Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use url::Url;
use wry::{NewWindowResponse, WebViewBuilder};

const MAX_TICKET_LENGTH: usize = 8192;

fn valid_console_url(input: &str) -> Option<Url> {
    let url = Url::parse(input).ok()?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.fragment().is_some()
    {
        return None;
    }
    let params: Vec<_> = url.query_pairs().collect();
    if params.iter().any(|(key, _)| !matches!(key.as_ref(), "console" | "novnc" | "xtermjs" | "node" | "vmid")) {
        return None;
    }
    let get = |key| params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_ref());
    if get("console") == Some("shell") && get("xtermjs") == Some("1")
        && !get("node")?.is_empty() && params.len() == 3 {
        return Some(url);
    }
    let viewer = matches!((get("console"), get("novnc"), get("xtermjs")),
        (Some("kvm"), Some("1"), None) | (Some("lxc"), None, Some("1")));
    if !viewer || params.len() != 4 || get("node")?.is_empty() || get("vmid")?.parse::<u64>().is_err() {
        return None;
    }
    Some(url)
}

fn navigation_allowed(origin: &url::Origin, candidate: &str) -> bool {
    candidate == "about:blank" || valid_console_url(candidate).is_some_and(|next| {
        &next.origin() == origin && next.username().is_empty() && next.password().is_none()
    })
}

pub struct Viewer(std::process::Child, String, String);
impl Viewer {
    fn command(&mut self,code:u8) {
        if let Some(input)=self.0.stdin.as_mut() { let _=input.write_all(&[code]); }
    }
    pub fn active(&mut self) -> bool { matches!(self.0.try_wait(), Ok(None)) }
}
impl Drop for Viewer {
    fn drop(&mut self) {
        if self.active() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

pub fn launch(url: &Url, ticket: &str) -> Result<Viewer, ()> {
    if valid_console_url(url.as_str()).is_none() || ticket.len() > MAX_TICKET_LENGTH {
        return Err(());
    }
    let mut child = Command::new(std::env::current_exe().map_err(|_| ())?)
        .arg("--console-window")
        .arg(url.as_str())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ())?;
    let wrote = child.stdin.as_mut().is_some_and(|pipe| writeln!(pipe,"{ticket}").is_ok());
    if !wrote {
        let _ = child.kill();
        let _ = child.wait();
        return Err(());
    }
    let Some(mut output) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(());
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut ready = [0];
        let _ = tx.send(output.read_exact(&mut ready).is_ok() && ready[0] == 1);
    });
    if rx.recv_timeout(Duration::from_secs(20)) != Ok(true) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(());
    }
    Ok(Viewer(child,caption(url),url.to_string()))
}

fn caption(url:&Url)->String {
    let params: std::collections::HashMap<_,_> = url.query_pairs().collect();
    format!("{} · {} {}",params["node"],params["console"],params.get("vmid").map(|v|v.as_ref()).unwrap_or(""))
}

pub fn tabs(ui:&mut eframe::egui::Ui, viewers:&mut Vec<Viewer>) {
    if viewers.is_empty() {return;}
    let mut close=None;
    ui.horizontal_wrapped(|ui|{
        ui.strong("Consoles");
        for (i,v) in viewers.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                if ui.button(v.1.as_str()).clicked() {v.command(b's');}
                if ui.small_button("⧉").on_hover_text(crate::tr("Copy console URL")).clicked() { ui.ctx().copy_text(v.2.clone()); }
                if ui.small_button("⛶").on_hover_text(crate::tr("Full screen")).clicked() { v.command(b'f'); }
                if ui.small_button("−").on_hover_text(crate::tr("Minimize")).clicked() { v.command(b'm'); }
                if ui.small_button("×").on_hover_text(crate::tr("Close")).clicked() {close=Some(i);}
            });
        }
    });
    if let Some(i)=close { viewers.remove(i); }
}

pub fn run(input: &str) -> Result<(), Box<dyn std::error::Error>> {
    let url = valid_console_url(input).ok_or("Invalid HTTPS console URL")?;
    let mut ticket = String::new();
    let mut input = std::io::BufReader::new(std::io::stdin());
    input.by_ref().take((MAX_TICKET_LENGTH+2) as u64).read_line(&mut ticket)?;
    let controlled=ticket.ends_with('\n');
    if controlled {ticket.pop();}
    let (tx,rx)=mpsc::channel();
    if controlled {
        thread::spawn(move || {
            let mut cmd=[0];
            while input.read_exact(&mut cmd).is_ok() {
                if tx.send(cmd[0]).is_err(){return;}
            }
            let _=tx.send(b'q');
        });
    }
    if ticket.len() > MAX_TICKET_LENGTH || (!ticket.is_empty()
        && (!ticket.starts_with("PVE:") || ticket.starts_with("PVE:!tfa!")
            || ticket.bytes().any(|b| !b.is_ascii_graphic() || matches!(b, b';' | b','))))
    {
        return Err("Invalid console ticket".into());
    }
    let event_loop = EventLoop::new();
    let icon = crate::app_icon();
    let icon = tao::window::Icon::from_rgba(icon.rgba, icon.width, icon.height).ok();
    let window = WindowBuilder::new()
        .with_window_icon(icon)
        .with_title(format!("Proxmox Desktop — {}",caption(&url)))
        .with_inner_size(LogicalSize::new(1024.0, 700.0))
        .build(&event_loop)?;
    let origin = url.origin();
    let builder = WebViewBuilder::new()
        .with_incognito(true)
        .with_navigation_handler(move |candidate| navigation_allowed(&origin, &candidate))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny);
    #[cfg(windows)]
    let webview = builder.build(&window)?;
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().ok_or("No GTK container")?)?
    };
    if !ticket.is_empty() {
        let cookie = wry::cookie::Cookie::build(("PVEAuthCookie", ticket))
            .domain(url.host_str().ok_or("No server host")?.trim_matches(['[', ']']).to_owned())
            .path("/")
            .secure(true)
            .http_only(false)
            .same_site(wry::cookie::SameSite::Lax)
            .build();
        webview.set_cookie(&cookie)?;
    }
    webview.load_url(url.as_str())?;
    std::io::stdout().write_all(&[1])?;
    std::io::stdout().flush()?;
    event_loop.run(move |event, _, control_flow| {
        let _keep_alive = (&window, &webview);
        *control_flow = ControlFlow::WaitUntil(std::time::Instant::now()+Duration::from_millis(150));
        while let Ok(command)=rx.try_recv() {
            match command {
                b's'=>{window.set_minimized(false);window.set_focus();}
                b'm'=>window.set_minimized(true),
                b'f'=>{
                    window.set_minimized(false);
                    let mode=window.fullscreen().is_none().then(||tao::window::Fullscreen::Borderless(window.current_monitor()));
                    window.set_fullscreen(mode);
                }
                b'q'=>*control_flow=ControlFlow::Exit,
                _=>{}
            }
        }
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *control_flow = ControlFlow::Exit;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restricts_navigation_to_same_https_origin() {
        let origin = Url::parse("https://pve:8006").unwrap().origin();
        assert!(navigation_allowed(&origin, "https://pve:8006/?console=kvm&novnc=1&node=pve&vmid=100"));
        for url in [
            "https://pve:8006/",
            "https://pve:8006/?console=kvm",
            "https://pve:443/",
            "https://other:8006/",
            "http://pve:8006/",
            "https://user@pve:8006/",
            "file:///etc/hosts",
        ] {
            assert!(!navigation_allowed(&origin, url), "{url}");
        }
    }

    #[test]
    fn only_accepts_https_guest_console_urls() {
        assert!(valid_console_url("https://pve:8006/?console=shell&xtermjs=1&node=pve").is_some());
        assert!(valid_console_url("https://pve:8006/?console=kvm&novnc=1&vmid=100&node=pve").is_some());
        assert!(valid_console_url("https://pve:8006/?console=lxc&xtermjs=1&vmid=100&node=pve").is_some());
        for url in [
            "http://pve:8006/?console=kvm&novnc=1&vmid=100&node=pve",
            "https://user:pass@pve:8006/?console=kvm&novnc=1&vmid=100&node=pve",
            "https://pve:8006/?console=kvm&novnc=1&vmid=100&node=pve&token=secret",
            "https://pve:8006/?console=kvm&novnc=1&vmid=100&vmid=200",
        ] {
            assert!(valid_console_url(url).is_none());
        }
    }
}
