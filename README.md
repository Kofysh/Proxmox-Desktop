# Proxmox Desktop

<div align="center">

**A polished native Windows client for Proxmox VE**

[![Build](https://github.com/Kofysh/Proxmox-Desktop/actions/workflows/build.yml/badge.svg)](https://github.com/Kofysh/Proxmox-Desktop/actions/workflows/build.yml)
[![Release](https://github.com/Kofysh/Proxmox-Desktop/actions/workflows/release.yml/badge.svg)](https://github.com/Kofysh/Proxmox-Desktop/actions/workflows/release.yml)
[![.NET](https://img.shields.io/badge/.NET-10-512BD4?style=flat-square&logo=dotnet)](https://dotnet.microsoft.com/download/dotnet/10.0)
[![Windows](https://img.shields.io/badge/Windows-10%2B-0078D4?style=flat-square&logo=windows)](https://www.microsoft.com/windows)
[![License](https://img.shields.io/badge/License-MIT-green?style=flat-square)](LICENSE)

</div>

## Overview

**Proxmox Desktop** is a native WinUI 3 application for managing Proxmox VE infrastructure from a clean, focused Windows interface. It brings the most common administration tasks together in one dashboard for virtual machines, LXC containers, nodes, storage, tasks and consoles.

The project is built with **.NET 10**, **WinUI 3**, **Windows App SDK**, **MVVM**, **WebView2** and the Proxmox VE REST API. The interface is designed for fast daily administration while keeping authentication and local secret storage aligned with Windows capabilities.

## Highlights

- Modern dark Windows interface inspired by professional desktop utilities.
- Native Proxmox VE authentication with password, TOTP and API tokens.
- Server endpoint validation before credentials are submitted.
- VM and LXC overview with status, node, VMID and resource information.
- Quick power actions: start, stop, restart, suspend, resume and reset.
- Integrated NoVNC and xterm.js web consoles through WebView2.
- Embedded web consoles use a password-authenticated Proxmox session. API-token connections support API operations but must reconnect with a username, password and realm to use these consoles.
- Click a VM or LXC to open its details and live console inside the main window.
- Embedded SPICE preview for VMs, using a bundled HTML5 client and a local TLS bridge; no Virt-Viewer installation is required.
- Activity logging and visible connection diagnostics.
- Dedicated application User-Agent and standard API request headers.
- Windows DPAPI protection for locally stored secrets.
- Self-contained Windows installer; no separate .NET installation is required.

## Screens and navigation

The dashboard provides live machine inventory, resource metrics, search by name,
VMID, node, server or tag, and combined type, state, server and node filters.
Virtual machines and Containers navigation apply the corresponding type filter.
Reset filters returns to the complete inventory. Sorting supports name, VMID,
CPU, memory, status and uptime.

Graceful shutdown and force stop are separate actions. Shutdown, reboot and
forceful power operations require confirmation. Machines marked as locked do
not accept power actions through the dashboard.

The local activity panel records refresh failures and submitted power requests.
A failed inventory request retains the last known machines and displays an
outdated-data warning. Nodes, Storage, Network, Backups and Users navigation
are disabled until their dedicated views are implemented. The activity log is
local to this session; it is not the Proxmox task history.

## Download and installation

Download the latest installer from the [Releases page](../../releases):

```text
ProxmoxDesktop-<version>-setup-win-x64.exe
```

The installer is self-contained and installs the Windows application for the current user. Current releases distribute the installer only; no portable package is included.

### Requirements

- Windows 10 version 1809 (build 17763) or Windows 11.
- 64-bit Windows.
- Network access to the Proxmox VE API.
- WebView2 Runtime for integrated web consoles.
- A SPICE display configured on the VM and network access to the Proxmox SPICE proxy (normally port 3128) for embedded SPICE. HTTPS access on port 443 alone does not provide this TCP connection; use a reachable address or VPN. LXC uses noVNC/xterm.js.

## Authentication

### Username and password

Enter the Proxmox server address, port, realm, username and password. The default Proxmox API port is `8006`. If TOTP is enabled, the application requests the one-time code during login.

### API token

Use the Proxmox token identifier format:

```text
user@realm!tokenid
```

The token secret is never stored as plain text. Locally persisted secrets are protected with Windows DPAPI.

### Reverse proxies

The application connects directly to the Proxmox API using native HTTP requests. A reverse proxy must forward the Proxmox API routes, including:

```text
/api2/json/version
/api2/json/access/domains
/api2/json/access/ticket
/api2/json/*
```

If a proxy requires an external browser session or an interactive access gateway, native Proxmox credentials alone cannot bypass that policy. For the most reliable setup, expose the Proxmox API through a route that allows native API authentication.

## Minimal permissions

A dedicated Proxmox account commonly needs the following permissions:

| Permission | Purpose |
| --- | --- |
| `VM.Audit` | List and inspect virtual machines and containers |
| `VM.Console` | Open VM and container consoles |
| `VM.PowerMgmt` | Perform power operations |

Add node, storage, task or user permissions according to the administration features required by your deployment.

## Build from source

From the repository root in PowerShell:

```powershell
dotnet restore "Proxmox Desktop\ProxmoxDesktop.csproj"
dotnet build "Proxmox Desktop\ProxmoxDesktop.csproj" `
  --configuration Release `
  -p:Platform=x64
```

To publish a self-contained Windows build:

```powershell
dotnet publish "Proxmox Desktop\ProxmoxDesktop.csproj" `
  --configuration Release `
  --runtime win-x64 `
  --self-contained true `
  -p:PublishReadyToRun=true `
  -o output\publish
```

## Regression tests and Linux development

The platform-independent test suite exercises the production API transport,
response validation, cancellation, search, filters and sorting without requiring
a Proxmox server or credentials:

```sh
dotnet test tests/ProxmoxDesktop.Tests/ProxmoxDesktop.Tests.csproj --configuration Release
```

It runs independently on Linux in CI. Native XAML compilation, publication and
UI Automation smoke tests run on the Windows runner. The smoke test opens the
published executable, checks the login controls and Connect button bounds, and
switches to token mode. It does not submit credentials or test a real cluster.

## Native Windows build

The application uses Microsoft.UI.Xaml controls throughout. WPF and WPF-UI are
removed. Native SymbolIcon controls use the font resources supplied by WinUI.

Build with .NET 10 and the Windows SDK on Windows (Visual Studio 2022 with the
WinUI application development workload is recommended):

```powershell
dotnet restore "Proxmox Desktop/ProxmoxDesktop.csproj" -p:Platform=x64
dotnet build "Proxmox Desktop/ProxmoxDesktop.csproj" -c Release -p:Platform=x64
dotnet publish "Proxmox Desktop/ProxmoxDesktop.csproj" -c Release -r win-x64 --self-contained true -p:Platform=x64 -o output/ProxmoxDesktop
powershell -NoProfile -File scripts/Smoke-WinUI.ps1 -ExecutablePath output/ProxmoxDesktop/ProxmoxDesktop.exe
```

The installer includes .NET and Windows App SDK dependencies. WebView2 is still
required for embedded consoles. The Microsoft WinUI XAML compiler requires
Windows: Linux can restore packages and run the platform-independent tests,
but cannot produce or validate a native application build.

## Project structure

```text
Proxmox Desktop/
├── Api/                  HTTP client, API models and responses
├── Config/               JSON configuration and DPAPI protection
├── Converters/           WinUI value converters
├── Services/             Notifications and activity logging
├── ViewModels/           MVVM presentation logic
├── Views/                WinUI 3 windows and application screens
└── ProxmoxDesktop.csproj
```

### Main technologies

- .NET 10
- WinUI 3
- Windows App SDK 1.8 (unpackaged, self-contained)
- CommunityToolkit.Mvvm 8.4.2
- Microsoft.Web.WebView2 1.0.4258.31
- System.Text.Json
- Windows DPAPI

## CI/CD

- Every push to `master` and every pull request can run the validation build.
- Versioned tags in the form `vX.Y.Z` trigger the release workflow.
- The release workflow publishes a self-contained x64 Windows installer.
- Release notes are generated in English with installation, requirements, security and changelog sections.
- The release workflow uses .NET 10 and Node.js 24-compatible GitHub Actions.

## Roadmap

- [x] Native WinUI 3 dashboard
- [x] Password, TOTP and API token authentication
- [x] Server endpoint validation
- [x] VM and LXC overview
- [x] Search, filtering and sorting foundations
- [x] Power management actions
- [x] NoVNC, xterm.js and SPICE console support
- [x] Windows installer
- [ ] Bulk actions across multiple machines
- [ ] Historical resource charts
- [ ] Expanded storage, network and user administration

## Contributing

Bug reports, feature requests and pull requests are welcome. Please open an [issue](../../issues) before proposing a large change, then create a focused branch and submit a pull request to `master`.

Use clear English commit messages in the following style:

```text
Add native API request headers
Fix login endpoint validation
Improve release documentation
```

## License

This project is licensed under the [MIT License](LICENSE).

The bundled spice-html5 0.3.0 client retains its LGPL-3.0-or-later license and third-party notices. Source, licenses and archive provenance are included in `Proxmox Desktop/Assets/Spice` and in the installer. The embedded SPICE preview supports display, keyboard and mouse, with upstream codec limitations; USB redirection and clipboard integration are not provided.
