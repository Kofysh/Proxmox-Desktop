# Remember me and datacenter administration

Remember me is optional and off by default. After a successful connection, the password or API token is encrypted with Windows DPAPI for the current Windows user. The encrypted payload also contains its server, port, TLS-validation setting, authentication mode, account and realm. Changed connection identities cannot restore that secret. No two-factor code or authentication ticket is saved.

Unchecking Remember me immediately removes the saved ciphertext. Sign out also removes it. A saved password still requires a fresh login and any server-required two-factor authentication; it does not extend a Proxmox session.

## Available datacenter views

- Cluster: membership and quorum; create a cluster or join an existing one with a certificate fingerprint and explicit confirmation.
- Pools: create, inspect, update comments and remove pool definitions.
- High availability: register resources and change their requested state.
- Replication: create local replication jobs and edit schedules or disable them.
- Backup schedules: create and edit scheduled jobs.
- Firewall: inspect, add, edit and remove datacenter rules. New rules are disabled initially.

Existing node, storage, network, backup, user, group, role, permission, task and guest console views remain available. The authenticated account's Proxmox permissions apply to every action.

Full administration embeds the official interface served by the selected Proxmox server, so guest creation/configuration, migration, snapshots, restore, Ceph, SDN, certificates, updates and other server-supported features are accessible inside the application. These features use the official interface rather than custom native forms. Available functions depend on the server version and account permissions.

Password sessions reuse the existing Proxmox browser ticket without putting credentials in URLs. API token connections show the official login page and require a separate password login. The browser uses an isolated InPrivate profile, disables password autosave, and closes when you change server, navigate to a different application section, or sign out. Navigation and certificate exceptions are restricted to the selected server origin. Same-server popup requests open in the existing view; Back and Home return to administration.

Native management is incremental; the full interface supplies the remaining Proxmox functionality, including cluster node removal.

## Validation

Run `dotnet test tests/ProxmoxDesktop.Tests/ProxmoxDesktop.Tests.csproj --configuration Release`. Windows additionally exercises the actual DPAPI round trip. The build workflow compiles native WinUI XAML and runs the existing application smoke tests.

Before release, manually verify the narrow and wide administration layouts on Windows, password and token restoration after restart, two-factor login, explicit sign-out, and the new operations against a disposable Proxmox cluster. The automated Windows fixture also checks every new datacenter view and the authenticated first request of the embedded full administration interface. No real Proxmox cluster was available during preparation.
