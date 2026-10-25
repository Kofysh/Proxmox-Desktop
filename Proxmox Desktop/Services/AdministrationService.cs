using System.Globalization;
using System.Net;
using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using ProxmoxDesktop.Api;

namespace ProxmoxDesktop.Services;

public enum AdminSection { Cluster, Pools, HighAvailability, Replication, BackupJobs, Firewall, Nodes, Storage, Network, Backups, Users, Groups, Roles, Permissions, Tasks }
public sealed record AdminField(string Key, string Label, string Value = "", bool Required = false, bool Secret = false, bool Toggle = false, IReadOnlyList<string>? Choices = null);
public sealed record ApiChange(HttpMethod Method, string Path, Dictionary<string, string> Values);
public sealed record ResourceRow(string Title, string Summary, string Details, Dictionary<string, JsonElement> Values)
{
    public string Get(string key)
    {
        var value = Text(Values, key);
        if (value.Length > 0 || key is not ("cidr" or "cidr6")) return value;
        var address = Text(Values, key == "cidr" ? "address" : "address6");
        var mask = Text(Values, key == "cidr" ? "netmask" : "netmask6");
        if (address.Length == 0) return "";
        if (address.Contains('/')) return address;
        if (key == "cidr" && mask.Contains('.') && IPAddress.TryParse(mask, out var parsed) && parsed.AddressFamily == System.Net.Sockets.AddressFamily.InterNetwork)
        {
            var bits = string.Concat(parsed.GetAddressBytes().Select(b => Convert.ToString(b, 2).PadLeft(8, '0')));
            if (bits.Contains("01")) throw new ArgumentException("The stored network mask is invalid. Edit this interface in Proxmox.");
            mask = bits.Count(c => c == '1').ToString();
        }
        return mask.Length == 0 ? "" : $"{address}/{mask}";
    }
    public static string Text(IReadOnlyDictionary<string, JsonElement> values, string key)
    {
        if (!values.TryGetValue(key, out var value) || value.ValueKind == JsonValueKind.Null) return "";
        if (value.ValueKind is JsonValueKind.True or JsonValueKind.False) return value.GetBoolean() ? "1" : "0";
        return value.ValueKind == JsonValueKind.Array ? string.Join(",", value.EnumerateArray().Select(v => v.ToString())) : value.ToString();
    }
}

public static class AdministrationService
{
    public static bool NeedsNode(AdminSection section) => section is AdminSection.Storage or AdminSection.Network or AdminSection.Backups or AdminSection.Tasks;
    public static string Path(AdminSection section, string node = "", string storage = "") => section switch
    {
        AdminSection.Cluster => "cluster/status",
        AdminSection.Pools => "pools",
        AdminSection.HighAvailability => "cluster/ha/resources",
        AdminSection.Replication => "cluster/replication",
        AdminSection.BackupJobs => "cluster/backup",
        AdminSection.Firewall => "cluster/firewall/rules",
        AdminSection.Nodes => "nodes",
        AdminSection.Storage => "storage",
        AdminSection.Network => $"nodes/{S(node)}/network",
        AdminSection.Backups => $"nodes/{S(node)}/storage/{S(storage)}/content?content=backup",
        AdminSection.Users => "access/users",
        AdminSection.Groups => "access/groups",
        AdminSection.Roles => "access/roles",
        AdminSection.Permissions => "access/acl",
        AdminSection.Tasks => $"nodes/{S(node)}/tasks?limit=100",
        _ => throw new ArgumentOutOfRangeException(nameof(section))
    };
    private static string S(string value) => ApiClient.Segment(value);
    public static string Key(AdminSection section) => section switch
    {
        AdminSection.Cluster => "name", AdminSection.Pools => "poolid",
        AdminSection.HighAvailability => "sid", AdminSection.Replication => "id",
        AdminSection.BackupJobs => "id", AdminSection.Firewall => "pos",
        AdminSection.Nodes => "node", AdminSection.Storage => "storage", AdminSection.Network => "iface",
        AdminSection.Backups => "volid", AdminSection.Users => "userid", AdminSection.Groups => "groupid",
        AdminSection.Roles => "roleid", AdminSection.Permissions => "path", AdminSection.Tasks => "upid", _ => ""
    };
    public static ResourceRow Row(AdminSection section, Dictionary<string, JsonElement> values)
    {
        var resource = new ResourceRow("", "", "", values);
        string V(string key) => resource.Get(key);
        string Bytes(string key) => double.TryParse(V(key), CultureInfo.InvariantCulture, out var n) ? $"{n / 1073741824:F1} GiB" : "—";
        var title = V(Key(section));
        string summary;
        string details;
        switch (section)
        {
            case AdminSection.Cluster:
                summary = V("type") == "cluster" ? $"Cluster · Quorate: {V("quorate")} · Nodes: {V("nodes")}" : $"Node · Online: {V("online")} · Votes: {V("votes")}";
                details = string.Join("\n", values.Select(p => $"{p.Key}: {p.Value}")); break;
            case AdminSection.Pools:
            case AdminSection.HighAvailability:
            case AdminSection.Replication:
            case AdminSection.BackupJobs:
            case AdminSection.Firewall:
                summary = string.Join(" · ", values.Where(p => p.Key != Key(section)).Take(5).Select(p => $"{p.Key}: {p.Value}"));
                details = string.Join("\n", values.Select(p => $"{p.Key}: {p.Value}")); break;
            case AdminSection.Nodes:
                summary = $"{V("status")} · CPU {Percent(V("cpu"))} · {Bytes("mem")} / {Bytes("maxmem")} RAM";
                details = $"Node: {title}\nStatus: {V("status")}\nCPU: {Percent(V("cpu"))}\nMemory: {Bytes("mem")} / {Bytes("maxmem")}\nUptime: {V("uptime")} seconds"; break;
            case AdminSection.Storage:
                summary = $"{V("type")} · {V("content")} · {(V("disable") == "1" ? "Disabled" : "Enabled")}";
                details = $"Storage: {title}\nType: {V("type")}\nContent: {V("content")}\nNodes: {V("nodes")}\nPath: {V("path")}\nUsed: {Bytes("used")} / {Bytes("total")}\nActive on selected node: {V("active")}"; break;
            case AdminSection.Network:
                summary = $"{V("type")} · {V("cidr")} · {(V("active") == "1" ? "Active" : "Inactive")}";
                details = $"Interface: {title}\nType: {V("type")}\nIPv4: {V("cidr")}\nGateway: {V("gateway")}\nIPv6: {V("cidr6")}\nIPv6 gateway: {V("gateway6")}\nBridge ports: {V("bridge_ports")}\nAutostart: {V("autostart")}\nMTU: {V("mtu")}"; break;
            case AdminSection.Backups:
                summary = $"VMID {V("vmid")} · {Bytes("size")} · {V("format")}";
                details = $"Volume: {title}\nVMID: {V("vmid")}\nSize: {Bytes("size")}\nFormat: {V("format")}\nNotes: {V("notes")}\nProtected: {V("protected")}"; break;
            case AdminSection.Users:
                summary = $"{V("firstname")} {V("lastname")} · {(V("enable") == "0" ? "Disabled" : "Enabled")} · {V("email")}";
                details = $"User: {title}\nEnabled: {V("enable")}\nGroups: {V("groups")}\nEmail: {V("email")}\nComment: {V("comment")}"; break;
            case AdminSection.Groups:
                summary = V("comment"); details = $"Group: {title}\nMembers: {V("users")}\nComment: {V("comment")}"; break;
            case AdminSection.Roles:
                summary = V("privs"); details = $"Role: {title}\nPrivileges: {V("privs")}"; break;
            case AdminSection.Permissions:
                title = $"{V("ugid")} · {V("roleid")}";
                summary = $"{V("path")} · {V("type")} · Propagate: {V("propagate")}";
                details = $"Principal: {V("ugid")}\nType: {V("type")}\nRole: {V("roleid")}\nPath: {V("path")}\nPropagate: {V("propagate")}"; break;
            default:
                title = $"{V("type")} · {V("id")}";
                summary = $"{V("user")} · {V("status")} · {V("upid")}";
                details = $"Task: {V("upid")}\nUser: {V("user")}\nStatus: {V("status")}"; break;
        }
        return new(title, summary, details, values);
    }
    private static string Percent(string value) => double.TryParse(value, CultureInfo.InvariantCulture, out var n) ? $"{n * 100:F1}%" : "—";

    public static IReadOnlyList<AdminField> Fields(AdminSection section, ResourceRow? row = null,
        IReadOnlyList<string>? backupMachines = null, IReadOnlyList<string>? roles = null)
    {
        string V(string key, string fallback = "") => row is null ? fallback : row.Get(key);
        return section switch
        {
            AdminSection.Cluster => [new("clustername", "Cluster name", Required: true), new("link0", "Cluster network address (optional)")],
            AdminSection.Pools => row is null ? [new("poolid", "Pool ID", Required: true), new("comment", "Comment")] : [new("comment", "Comment", V("comment"))],
            AdminSection.HighAvailability => row is null
                ? [new("sid", "Resource (vm:100 or ct:100)", Required: true), new("state", "Requested state", "started", Choices: ["started", "stopped", "enabled", "disabled", "ignored"])]
                : [new("state", "Requested state", V("state"), Choices: ["started", "stopped", "enabled", "disabled", "ignored"]), new("comment", "Comment", V("comment"))],
            AdminSection.Replication => row is null
                ? [new("id", "Job ID (VMID-job, for example 100-0)", Required: true), new("target", "Target node", Required: true), new("schedule", "Schedule", "*/15", true)]
                : [new("schedule", "Schedule", V("schedule"), true), new("disable", "Disabled", V("disable", "0"), Toggle: true)],
            AdminSection.BackupJobs => [new("storage", "Backup storage ID", V("storage"), true), new("schedule", "Schedule", V("schedule", "daily"), true), new("vmid", "VMIDs (comma separated; blank = all)", V("vmid")), new("enabled", "Enabled", V("enabled", "1"), Toggle: true), new("mode", "Mode", V("mode", "snapshot"), Choices: ["snapshot", "suspend", "stop"]), new("compress", "Compression", V("compress", "zstd"), Choices: ["zstd", "lzo", "gzip", "0"])],
            AdminSection.Firewall => [new("type", "Direction", V("type", "in"), Choices: ["in", "out", "forward"]), new("action", "Action", V("action", "ACCEPT"), Choices: ["ACCEPT", "DROP", "REJECT"]), new("source", "Source (optional)", V("source")), new("dest", "Destination (optional)", V("dest")), new("proto", "Protocol (optional)", V("proto")), new("dport", "Destination ports (optional)", V("dport")), new("comment", "Comment", V("comment")), new("enable", "Enabled", V("enable", "0"), Toggle: true)],
            AdminSection.Storage => row is null
                ? [new("storage", "Storage ID", Required: true), new("path", "Directory path on the server", Required: true), new("content", "Content types (comma separated)", "images,rootdir,iso,backup", true), new("nodes", "Restrict to nodes (comma separated, blank = all)"), new("shared", "Shared storage", "0", Toggle: true)]
                : [new("content", "Content types (comma separated)", V("content"), true), new("nodes", "Restrict to nodes (comma separated, blank = all)", V("nodes")), new("disable", "Disable storage", V("disable", "0"), Toggle: true)],
            AdminSection.Network => NetworkFields(row),
            AdminSection.Backups => [new("vmid", "Machine on this node", Choices: backupMachines, Required: true), new("mode", "Backup mode", "snapshot", Choices: ["snapshot", "suspend", "stop"]), new("compress", "Compression", "zstd", Choices: ["zstd", "lzo", "gzip", "0"])],
            AdminSection.Users => row is null
                ? [new("userid", "User ID (user@realm)", Required: true), new("password", "Initial password (PVE realm)", Secret: true), new("firstname", "First name"), new("lastname", "Last name"), new("email", "Email"), new("groups", "Groups (comma separated)"), new("comment", "Comment"), new("enable", "Enabled", "1", Toggle: true)]
                : [new("firstname", "First name", V("firstname")), new("lastname", "Last name", V("lastname")), new("email", "Email", V("email")), new("groups", "Groups (comma separated)", V("groups")), new("comment", "Comment", V("comment")), new("enable", "Enabled", V("enable", "1"), Toggle: true)],
            AdminSection.Groups => row is null ? [new("groupid", "Group ID", Required: true), new("comment", "Comment")] : [new("comment", "Comment", V("comment"))],
            AdminSection.Roles => row is null ? [new("roleid", "Role ID", Required: true), new("privs", "Privileges (comma separated)", Required: true)] : [new("privs", "Privileges (comma separated)", V("privs"), true)],
            AdminSection.Permissions => [new("type", "Principal type", "user", Choices: ["user", "group"]), new("principal", "User ID or group ID", Required: true), new("roles", "Role", Required: true, Choices: roles), new("path", "Permission path", "/", true), new("propagate", "Propagate to children", "1", Toggle: true)],
            _ => []
        };
    }
    private static IReadOnlyList<AdminField> NetworkFields(ResourceRow? row)
    {
        var result = new List<AdminField>();
        string V(string key, string fallback = "") => row is null ? fallback : row.Get(key);
        if (row is null) result.Add(new("iface", "Bridge name (vmbr0, vmbr1…)", Required: true));
        result.AddRange([new("bridge_ports", "Bridge ports (space separated, blank = none)", V("bridge_ports")),
            new("cidr", "IPv4 address / prefix (optional)", V("cidr")), new("gateway", "IPv4 gateway (optional)", V("gateway")),
            new("cidr6", "IPv6 address / prefix (optional)", V("cidr6")), new("gateway6", "IPv6 gateway (optional)", V("gateway6")),
            new("autostart", "Autostart", V("autostart", "1"), Toggle: true), new("bridge_vlan_aware", "VLAN aware", V("bridge_vlan_aware", "0"), Toggle: true)]);
        return result;
    }

    public static ApiChange Prepare(AdminSection section, string operation, string node, string storage, ResourceRow? row, IReadOnlyDictionary<string, string> input)
    {
        if (operation is not ("create" or "edit" or "delete" or "apply" or "revert")) throw new ArgumentException("Invalid operation.");
        if (NeedsNode(section) && string.IsNullOrWhiteSpace(node)) throw new ArgumentException("Select a node first.");
        if (section == AdminSection.Backups && string.IsNullOrWhiteSpace(storage)) throw new ArgumentException("Select backup storage first.");
        if (operation is "edit" or "delete" && row is null) throw new ArgumentException("Select a resource first.");
        var values = input.ToDictionary(p => p.Key, p => p.Value);
        if (operation is "create" or "edit")
        {
            foreach (var field in Fields(section, operation == "edit" ? row : null))
                if (field.Required && (!values.TryGetValue(field.Key, out var v) || string.IsNullOrWhiteSpace(v)))
                    throw new ArgumentException($"{field.Label} is required.");
        }
        var path = Path(section, node, storage).Split('?')[0];
        var method = operation switch { "create" => HttpMethod.Post, "edit" or "apply" => HttpMethod.Put, _ => HttpMethod.Delete };
        if (operation is "apply" or "revert")
        {
            if (section != AdminSection.Network) throw new ArgumentException("Only network changes can be applied or reverted.");
            return new(method, path, []);
        }
        if (section == AdminSection.Cluster)
        {
            if (operation != "create") throw new ArgumentException("Cluster membership cannot be edited or removed here.");
            Identifier(values["clustername"], "Cluster name");
            if (string.IsNullOrWhiteSpace(values.GetValueOrDefault("link0"))) values.Remove("link0");
            return new(HttpMethod.Post, "cluster/config", values);
        }
        if (section is AdminSection.Nodes or AdminSection.Tasks) throw new ArgumentException("This view is read only.");
        if (section is AdminSection.Backups or AdminSection.Permissions && operation == "edit") throw new ArgumentException("This resource cannot be edited here.");
        if (section == AdminSection.Permissions)
        {
            method = HttpMethod.Put;
            if (operation == "delete")
            {
                if (row!.Get("type") is not ("user" or "group")) throw new ArgumentException("Only user and group permissions can be revoked here.");
                values = new() { ["path"] = row.Get("path"), ["roles"] = row.Get("roleid"), [row.Get("type") == "group" ? "groups" : "users"] = row.Get("ugid"), ["delete"] = "1" };
            }
            else
            {
                if (!values["path"].StartsWith('/') || values["path"].Contains("..")) throw new ArgumentException("Enter a valid permission path starting with /.");
                if (values["type"] is not ("user" or "group")) throw new ArgumentException("Invalid principal type.");
                values[values["type"] == "group" ? "groups" : "users"] = values["principal"].Trim();
                values.Remove("type"); values.Remove("principal");
            }
            return new(method, path, values);
        }
        if (operation != "create") path += "/" + S(row!.Get(Key(section)));
        if (section == AdminSection.Firewall && operation != "create")
        {
            if (string.IsNullOrEmpty(row!.Get("digest")))
                throw new ArgumentException("Refresh the firewall rules before changing them; the configuration digest is missing.");
            values["digest"] = row.Get("digest");
        }
        if (operation == "delete")
        {
            if (section == AdminSection.Network && row!.Get("type") != "bridge") throw new ArgumentException("Only Linux bridges can be removed here.");
            return new(method, path, section == AdminSection.Firewall ? values : []);
        }
        switch (section)
        {
            case AdminSection.Pools:
                if (operation == "create") Identifier(values["poolid"], "Pool ID");
                break;
            case AdminSection.HighAvailability:
                if (operation == "create" && !Regex.IsMatch(values["sid"], "^(vm|ct):[1-9][0-9]+$")) throw new ArgumentException("Use a resource ID such as vm:100 or ct:100.");
                break;
            case AdminSection.Replication:
                if (operation == "create")
                {
                    if (!Regex.IsMatch(values["id"], "^[1-9][0-9]+-[0-9]+$")) throw new ArgumentException("Use a job ID such as 100-0.");
                    values["type"] = "local";
                }
                break;
            case AdminSection.BackupJobs:
                if (string.IsNullOrWhiteSpace(values.GetValueOrDefault("vmid"))) { values.Remove("vmid"); values["all"] = "1"; }
                else values["all"] = "0";
                break;
            case AdminSection.Storage:
                if (operation == "create")
                {
                    Identifier(values["storage"], "Storage ID");
                    if (!values["path"].StartsWith('/')) throw new ArgumentException("The directory must be an absolute server path.");
                    values["type"] = "dir";
                }
                var allowed = new[] { "images", "rootdir", "iso", "vztmpl", "backup", "snippets", "import" };
                if (values["content"].Split(',').Any(c => !allowed.Contains(c.Trim()))) throw new ArgumentException("Unsupported content type.");
                values["content"] = string.Join(',', values["content"].Split(',').Select(c => c.Trim()));
                if (operation == "edit" && !string.IsNullOrEmpty(row!.Get("digest"))) values["digest"] = row.Get("digest");
                if (string.IsNullOrWhiteSpace(values.GetValueOrDefault("nodes")))
                { values.Remove("nodes"); if (operation == "edit") values["delete"] = "nodes"; }
                break;
            case AdminSection.Network:
                if (operation == "create" && !Regex.IsMatch(values["iface"], "^vmbr[0-9]+$")) throw new ArgumentException("Use a Linux bridge name such as vmbr1.");
                if (operation == "edit" && row!.Get("type") != "bridge") throw new ArgumentException("Only Linux bridges can be edited here.");
                if (operation == "edit" && (row!.Get("method") is "dhcp" or "auto" || row.Get("method6") is "dhcp" or "auto")) throw new ArgumentException("Edit dynamically addressed bridges in Proxmox to preserve their addressing mode.");
                values["type"] = "bridge";
                foreach (var key in new[] { "cidr", "cidr6" })
                    if (!string.IsNullOrWhiteSpace(values.GetValueOrDefault(key))) ValidateCidr(values[key], key == "cidr6");
                foreach (var key in new[] { "gateway", "gateway6" })
                    if (!string.IsNullOrWhiteSpace(values.GetValueOrDefault(key)) && (!IPAddress.TryParse(values[key], out var address) || address.AddressFamily != (key == "gateway6" ? System.Net.Sockets.AddressFamily.InterNetworkV6 : System.Net.Sockets.AddressFamily.InterNetwork))) throw new ArgumentException($"Invalid {key} address.");
                var empty = new List<string>();
                foreach (var key in new[] { "cidr", "cidr6", "gateway", "gateway6", "bridge_ports" })
                    if (string.IsNullOrWhiteSpace(values.GetValueOrDefault(key))) { values.Remove(key); if (operation == "edit") empty.Add(key); }
                if (empty.Count > 0) values["delete"] = string.Join(',', empty);
                break;
            case AdminSection.Users:
                if (operation == "create")
                {
                    var id = values["userid"].Trim();
                    if (!Regex.IsMatch(id, "^[^@/\\s]+@[^@/\\s]+$")) throw new ArgumentException("Enter a user ID in the form user@realm.");
                    values["userid"] = id;
                    if (!string.IsNullOrEmpty(values.GetValueOrDefault("password")) && !id.EndsWith("@pve", StringComparison.Ordinal)) throw new ArgumentException("Initial passwords can only be set for PVE realm users here. PAM users must already exist on the host.");
                    if (id.EndsWith("@pve", StringComparison.Ordinal) && (values.GetValueOrDefault("password")?.Length ?? 0) < 8) throw new ArgumentException("PVE users need an initial password of at least 8 characters.");
                }
                if (string.IsNullOrEmpty(values.GetValueOrDefault("password"))) values.Remove("password");
                break;
            case AdminSection.Groups:
                if (operation == "create") Identifier(values["groupid"], "Group ID"); break;
            case AdminSection.Roles:
                if (operation == "create") Identifier(values["roleid"], "Role ID"); break;
            case AdminSection.Backups:
                if (!int.TryParse(values["vmid"], out var vmid) || vmid < 100) throw new ArgumentException("Select a valid machine ID.");
                if (values["mode"] is not ("snapshot" or "suspend" or "stop")) throw new ArgumentException("Invalid backup mode.");
                if (values["compress"] is not ("zstd" or "lzo" or "gzip" or "0")) throw new ArgumentException("Invalid compression.");
                values["storage"] = storage;
                path = $"nodes/{S(node)}/vzdump";
                break;
        }
        return new(method, path, values);
    }
    private static void Identifier(string value, string label)
    { if (!Regex.IsMatch(value, "^[A-Za-z][A-Za-z0-9_-]*$")) throw new ArgumentException($"{label} must start with a letter and contain only letters, digits, _ or -."); }
    private static void ValidateCidr(string value, bool ipv6)
    {
        var parts = value.Split('/');
        if (parts.Length != 2 || !IPAddress.TryParse(parts[0], out var address) || address.AddressFamily != (ipv6 ? System.Net.Sockets.AddressFamily.InterNetworkV6 : System.Net.Sockets.AddressFamily.InterNetwork) || !int.TryParse(parts[1], out var bits) || bits < 0 || bits > (ipv6 ? 128 : 32)) throw new ArgumentException("Enter an address with a valid prefix, for example 192.168.1.10/24.");
    }
}
