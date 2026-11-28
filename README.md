# Proxmox Desktop

<div align="center">

**A desktop client for Proxmox VE**

[![Build](https://github.com/Kofysh/Proxmox-Desktop/actions/workflows/build.yml/badge.svg)](https://github.com/Kofysh/Proxmox-Desktop/actions/workflows/build.yml)
[![Release](https://github.com/Kofysh/Proxmox-Desktop/actions/workflows/release.yml/badge.svg)](https://github.com/Kofysh/Proxmox-Desktop/actions/workflows/release.yml)
[![.NET](https://img.shields.io/badge/.NET-10-512BD4?style=flat-square&logo=dotnet)](https://dotnet.microsoft.com/download/dotnet/10.0)
[![Windows](https://img.shields.io/badge/Windows-10%2B-0078D4?style=flat-square&logo=windows)](https://www.microsoft.com/windows)
[![License](https://img.shields.io/badge/License-MIT-green?style=flat-square)](LICENSE)

</div>

## Windows and Linux preview

Proxmox Desktop 0.3.0 includes a redesigned workspace for Windows and Linux x86-64. Select a VM or LXC container to open its console or power controls. Use the host list to see where guests run, or the cluster topology to check membership and quorum. The Cluster view appears when Proxmox confirms cluster membership, including for a single-node cluster. You can explore both layouts from the login screen using demo data.

**[Download the Windows and Linux preview](https://github.com/Kofysh/Proxmox-Desktop/releases/tag/desktop-0.3.0)** · [Installation guide](rust-desktop/README.md)

| Platform | Package |
| --- | --- |
| Windows | Portable ZIP |
| Linux with Flatpak | Flatpak bundle |
| Debian / Ubuntu | DEB |
| Fedora / openSUSE | RPM |
| Arch Linux | Native Arch package |
| Linux portable | tar.gz |

### Inventory

![Proxmox Desktop inventory with VM and LXC filters, node counts and controls for the selected VM](Screenshots/desktop-0.3.0/inventory.png)

| Sign in | Cluster topology | Standalone host |
| --- | --- | --- |
| [![Sign in with a password or an API token](Screenshots/desktop-0.3.0/connexion.png)](Screenshots/desktop-0.3.0/connexion.png) | [![Cluster membership and quorum](Screenshots/desktop-0.3.0/cluster.png)](Screenshots/desktop-0.3.0/cluster.png) | [![Standalone host with its guest list](Screenshots/desktop-0.3.0/standalone.png)](Screenshots/desktop-0.3.0/standalone.png) |

## Windows WinUI edition

**Proxmox Desktop** is a native WinUI 3 application for managing Proxmox VE infrastructure from a clean, focused Windows interface. It brings the most common administration tasks together in one dashboard for virtual machines, LXC containers, nodes, storage, tasks and consoles.

The project is built with **.NET 10**, **WinUI 3**, **Windows App SDK**, **MVVM**, **WebView2** and the Proxmox VE REST API. The interface is designed for fast daily administration while keeping authentication and local secret storage aligned with Windows capabilities.

## Highlights

- Modern dark Windows interface inspired by professional desktop utilities.
- Native Proxmox VE authentication with password, TOTP and API tokens.
- Server endpoint validation before credentials are submitted.
- VM and LXC overview with status, node, VMID and resource information.
- Power actions for individual machines or a multiple selection.
- Live consoles integrated directly into the machine view.
- Embedded web consoles use a password-authenticated Proxmox session. API-token connections support API operations but must reconnect with a username, password and realm to use these consoles.
- Click a VM or LXC to open its details and live console inside the main window.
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
outdated-data warning. The activity log is local to the current session.

Select machines to start, shut down, restart or force stop several guests.
A single confirmation lists all targets. The result for each machine distinguishes
submitted requests, skipped machines, permission failures and cancelled requests.
Locked guests and incompatible power states are skipped. Cancel remaining stops
further submissions; already submitted tasks continue on Proxmox.

The Details tab shows CPU and memory history recorded by Proxmox, with periods
from one hour to one year. Missing samples remain gaps. Availability depends on
recorded data and the account's permissions.

The administration pages include:

| Page | Available operations |
| --- | --- |
| Nodes | Node health, CPU, memory and uptime |
| Storage | Node usage, add directory storage, edit content/node restrictions, enable/disable and remove storage configuration |
| Network | Inspect interfaces; create, edit and remove Linux bridges; apply or revert pending changes |
| Backups | Browse backup volumes, start a backup with mode/compression options, delete a backup |
| Users and permissions | Create, edit and remove users, groups and custom roles; assign and revoke user/group ACL entries |
| Tasks | Recent node tasks, execution status, exit status and log |

Network changes are staged. Applying or reverting changes is a separate,
confirmed operation covering all pending changes on that node. Dynamically
addressed bridges and other interface types remain available for inspection;
use Proxmox for their configuration. Storage creation supports directory storage;
existing storage types expose common content and node settings. Removing a
storage configuration does not delete its disk data. Backup restoration and
advanced storage plugins are outside this completed roadmap's administration scope.

Long-running operations are shown as submitted, and their completion can be
checked in Tasks. Destructive actions require confirmation. Proxmox enforces the
connected account's permissions; rejected requests appear as errors.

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
- A serial port (for example `serial0: socket`) and guest serial-terminal configuration for VM terminals. LXC terminals do not require a VM serial device.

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
- [x] Live consoles integrated into machine details
- [x] Windows installer
- [x] Bulk actions across multiple machines
- [x] Historical resource charts
- [x] Expanded storage, network and user administration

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
