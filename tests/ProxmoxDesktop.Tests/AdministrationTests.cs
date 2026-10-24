using System.Net.Http;
using System.Text.Json;
using ProxmoxDesktop.Services;
using Xunit;

namespace ProxmoxDesktop.Tests;

public class AdministrationTests
{
    private static ResourceRow Row(AdminSection section, string json) => AdministrationService.Row(section, JsonSerializer.Deserialize<Dictionary<string, JsonElement>>(json)!);
    private static Dictionary<string, string> Defaults(AdminSection section, ResourceRow? row = null) => AdministrationService.Fields(section, row).ToDictionary(f => f.Key, f => f.Value);

    [Fact]
    public void EditingBridgePreservesAddressNetmaskAndGatewayFromProxmoxResponse()
    {
        var row = Row(AdminSection.Network, """{"iface":"vmbr0","type":"bridge","address":"192.168.10.2","netmask":"255.255.255.0","gateway":"192.168.10.1","address6":"2001:db8::2","netmask6":64,"bridge_ports":"eno1","active":true,"autostart":true} """);
        var change = AdministrationService.Prepare(AdminSection.Network, "edit", "pve", "", row, Defaults(AdminSection.Network, row));
        Assert.Equal("nodes/pve/network/vmbr0", change.Path);
        Assert.Equal(HttpMethod.Put, change.Method);
        Assert.Equal("192.168.10.2/24", change.Values["cidr"]);
        Assert.Equal("2001:db8::2/64", change.Values["cidr6"]);
        Assert.Equal("192.168.10.1", change.Values["gateway"]);
        Assert.Equal("eno1", change.Values["bridge_ports"]);
        Assert.Equal("1", change.Values["autostart"]);
        Assert.DoesNotContain("cidr", change.Values["delete"].Split(','));
        Assert.Contains("Active", row.Summary);
    }

    [Fact]
    public void ClearingBridgeAddressUsesProxmoxDeleteParameterAndDoesNotApplyChanges()
    {
        var row = Row(AdminSection.Network, """{"iface":"vmbr0","type":"bridge","cidr":"10.0.0.1/24","gateway":"10.0.0.254"}""");
        var fields = Defaults(AdminSection.Network, row);
        fields["cidr"] = fields["gateway"] = "";
        var change = AdministrationService.Prepare(AdminSection.Network, "edit", "pve", "", row, fields);
        Assert.Contains("cidr", change.Values["delete"].Split(','));
        Assert.Contains("gateway", change.Values["delete"].Split(','));
        Assert.DoesNotContain("cidr", change.Values.Keys);
        Assert.Equal("nodes/pve/network/vmbr0", change.Path);
        var apply = AdministrationService.Prepare(AdminSection.Network, "apply", "pve", "", null, new Dictionary<string,string>());
        Assert.Equal("nodes/pve/network", apply.Path);
        Assert.Equal(HttpMethod.Put, apply.Method);
        Assert.Empty(apply.Values);
    }

    [Theory]
    [InlineData("256.1.2.3/24")]
    [InlineData("10.0.0.1/33")]
    [InlineData("2001:db8::1/64")]
    public void InvalidIPv4CannotBeSubmitted(string cidr)
    {
        var fields = Defaults(AdminSection.Network); fields["iface"] = "vmbr1"; fields["cidr"] = cidr;
        Assert.Throws<ArgumentException>(() => AdministrationService.Prepare(AdminSection.Network, "create", "pve", "", null, fields));
    }

    [Fact]
    public void RemovingPhysicalInterfaceIsRejected()
    {
        var row = Row(AdminSection.Network, """{"iface":"eno1","type":"eth"}""");
        Assert.Throws<ArgumentException>(() => AdministrationService.Prepare(AdminSection.Network, "delete", "pve", "", row, new Dictionary<string,string>()));
    }

    [Fact]
    public void StorageUpdateRetainsDigestAndClearsNodeRestrictionExplicitly()
    {
        var row = Row(AdminSection.Storage, """{"storage":"local","type":"dir","content":"backup,iso","nodes":"pve","digest":"snapshot"}""");
        var fields = Defaults(AdminSection.Storage, row); fields["nodes"] = "";
        var change = AdministrationService.Prepare(AdminSection.Storage, "edit", "pve", "", row, fields);
        Assert.Equal("storage/local", change.Path);
        Assert.Equal("snapshot", change.Values["digest"]);
        Assert.Equal("nodes", change.Values["delete"]);
        Assert.DoesNotContain("nodes", change.Values.Keys);
    }

    [Fact]
    public void BackupSubmissionUsesSelectedNodeAndStorage()
    {
        var fields = Defaults(AdminSection.Backups); fields["vmid"] = "102";
        var change = AdministrationService.Prepare(AdminSection.Backups, "create", "pve-2", "backups", null, fields);
        Assert.Equal("nodes/pve-2/vzdump", change.Path);
        Assert.Equal("102", change.Values["vmid"]);
        Assert.Equal("backups", change.Values["storage"]);
        Assert.Equal("snapshot", change.Values["mode"]);
    }

    [Fact]
    public void BackupDeletionEscapesVolumeIdAsOnePathSegment()
    {
        var row = Row(AdminSection.Backups, """{"volid":"local:backup/vzdump-lxc-102.tar.zst"}""");
        var change = AdministrationService.Prepare(AdminSection.Backups, "delete", "pve", "local", row, new Dictionary<string,string>());
        Assert.Equal("nodes/pve/storage/local/content/local%3Abackup%2Fvzdump-lxc-102.tar.zst", change.Path);
        Assert.Equal(HttpMethod.Delete, change.Method);
    }

    [Theory]
    [InlineData("user", "users", "test@pve")]
    [InlineData("group", "groups", "operators")]
    public void PermissionCreationAndRevocationTargetExactPrincipalAndRole(string type, string parameter, string principal)
    {
        var fields = Defaults(AdminSection.Permissions); fields["type"] = type; fields["principal"] = principal; fields["roles"] = "PVEAuditor"; fields["path"] = "/vms/102";
        var create = AdministrationService.Prepare(AdminSection.Permissions, "create", "", "", null, fields);
        Assert.Equal(HttpMethod.Put, create.Method);
        Assert.Equal(principal, create.Values[parameter]);
        Assert.Equal("access/acl", create.Path);
        var row = Row(AdminSection.Permissions, JsonSerializer.Serialize(new { type, ugid = principal, path = "/vms/102", roleid = "PVEAuditor" }));
        var remove = AdministrationService.Prepare(AdminSection.Permissions, "delete", "", "", row, new Dictionary<string,string>());
        Assert.Equal(principal, remove.Values[parameter]);
        Assert.Equal("/vms/102", remove.Values["path"]);
        Assert.Equal("PVEAuditor", remove.Values["roles"]);
        Assert.Equal("1", remove.Values["delete"]);
    }

    [Fact]
    public void UserEditDoesNotIncludePasswordAndPveCreateNeedsInitialPassword()
    {
        var fields = Defaults(AdminSection.Users); fields["userid"] = "new@pve";
        Assert.Throws<ArgumentException>(() => AdministrationService.Prepare(AdminSection.Users, "create", "", "", null, fields));
        fields["password"] = "test-only-password";
        Assert.Equal("test-only-password", AdministrationService.Prepare(AdminSection.Users, "create", "", "", null, fields).Values["password"]);
        var row = Row(AdminSection.Users, """{"userid":"test@pve","enable":1,"firstname":"Test"}""");
        var update = AdministrationService.Prepare(AdminSection.Users, "edit", "", "", row, Defaults(AdminSection.Users, row));
        Assert.Equal("access/users/test%40pve", update.Path);
        Assert.DoesNotContain("password", update.Values.Keys);
    }
}
