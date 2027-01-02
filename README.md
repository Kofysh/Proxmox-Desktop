<p align="center">
  <img src="docs/assets/logo.svg" width="88" alt="">
</p>
<h1 align="center">Proxmox Desktop</h1>
<p align="center">
  A cross-platform desktop client for Proxmox VE on Windows and Linux. Manage virtual machines, LXC containers, storage, networking and backups.<br>
  <a href="https://github.com/Kofysh/Proxmox-Desktop/releases">Releases</a> ·
  <a href="docs/installation.md">Installation en français</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

[![Guest inventory with node filters and controls for the selected guest](docs/screenshots/inventory.png)](docs/screenshots/inventory.png)

## Explore the workspace

Choose a demo on the sign-in screen to explore a standalone host or a cluster without connecting to a server. Select a guest to open its console or review power controls. Switch to the cluster view to check membership and quorum. The sidebar groups server switching, search, monitoring and management tools. Settings, search, server overview, guest operations and Proxmox Backup Server are full pages inside the same window. Open Settings from the bottom of the navigation or sign-in page. Create VM and container wizards from the workspace actions; the guest details offer configuration, console and power controls.

| Sign in | Cluster topology |
| --- | --- |
| [![Sign-in screen and demo options](docs/screenshots/login.png)](docs/screenshots/login.png) | [![Cluster members and quorum](docs/screenshots/cluster.png)](docs/screenshots/cluster.png) |
| **Host resources** | **Standalone server** |
| [![Host list and resource usage](docs/screenshots/hosts.png)](docs/screenshots/hosts.png) | [![Single-server inventory](docs/screenshots/standalone.png)](docs/screenshots/standalone.png) |

<details>
<summary>Light theme · Interface en français</summary>

[![Inventaire en français, thème clair](docs/screenshots/light.png)](docs/screenshots/light.png)

</details>

[![Application settings window](docs/screenshots/settings.png)](docs/screenshots/settings.png)

Screenshots use simulated data. The 0.1.7 interface refreshes settings cards, menus, switches and form controls.

## Native administration

Select **Administration** in the Rust client to manage the active server through its Proxmox VE API session. Browse resources, configure guests, import installation media or review a backup schedule. Before a write, check the target and parameter summary and type the requested confirmation. Demo and read-only sessions cannot apply changes.

[![Native administration workspace with resource navigation and guest inventory](docs/screenshots/administration.png)](docs/screenshots/administration.png)

[![Guided virtual machine creation](docs/screenshots/wizard.png)](docs/screenshots/wizard.png)

Private and self-signed Proxmox certificates can be approved in the desktop client using their SHA-256 fingerprint. The application rejects a changed certificate until you independently verify and approve it.

[Guide 0.1.7 en français](docs/Proxmox-Desktop-01.md) · [Wiki](https://github.com/Kofysh/Proxmox-Desktop/wiki) · [Available operations](crates/pve/src/admin.txt) · [Development builds](https://github.com/Kofysh/Proxmox-Desktop/actions/workflows/packages.yml)

## Windows and Linux 0.1.7

**[Windows and Linux downloads](https://github.com/Kofysh/Proxmox-Desktop/releases)** · [Installation guide](docs/installation.md)

| Platform | Package |
| --- | --- |
| Windows | x64 installer or portable ZIP (x64 and ARM64) |
| Linux with Flatpak | Flatpak bundle |
| Debian / Ubuntu | DEB |
| Fedora / openSUSE | RPM |
| Arch Linux | Native Arch package |
| Linux portable | tar.gz |

## Build from source

Windows and Linux share the same Rust workspace. Install stable Rust and the [platform prerequisites](docs/installation.md), then run

```sh
cargo test --locked --workspace
cargo run --locked -- --demo --administration
```

The demo uses sample inventory. NoVNC, LXC and host shells open as tabs in the main window, without an external browser or a second window. The desktop reuses the exact approved certificate for the console without installing it in the OS. Windows requires WebView2; Linux requires GTK 3, WebKitGTK 4.1 and X11 or XWayland. Pure Wayland sessions without XWayland can use the native administration views, but not the integrated console.

## License

[MIT](LICENSE) © 2026 Baki Sagir (Kofysh). The bundled [Inter 4.1](app/fonts/inter-OFL.txt) font by the Inter Project Authors is distributed under the SIL Open Font License. The Semibold face is instantiated from the original variable font (weight 600, optical size 14).
