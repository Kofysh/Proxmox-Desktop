using System.Net.Http;
using System.Text.Json;
using ProxmoxDesktop.Config;
using ProxmoxDesktop.Services;
using Xunit;

namespace ProxmoxDesktop.Tests;

public class DatacenterTests
{
    [Theory]
    [InlineData(AdminSection.Cluster, "cluster/status")]
    [InlineData(AdminSection.Pools, "pools")]
    [InlineData(AdminSection.HighAvailability, "cluster/ha/resources")]
    [InlineData(AdminSection.Replication, "cluster/replication")]
    [InlineData(AdminSection.BackupJobs, "cluster/backup")]
    [InlineData(AdminSection.Firewall, "cluster/firewall/rules")]
    public void DatacenterViewsUseClusterScopedEndpoints(AdminSection section, string path)
    {
        Assert.Equal(path, AdministrationService.Path(section));
        Assert.False(AdministrationService.NeedsNode(section));
    }

    [Fact]
    public void ClusterCreationNeverPostsToStatusEndpoint()
    {
        var change = AdministrationService.Prepare(AdminSection.Cluster, "create", "", "", null,
            new Dictionary<string, string> { ["clustername"] = "lab", ["link0"] = "" });
        Assert.Equal(HttpMethod.Post, change.Method);
        Assert.Equal("cluster/config", change.Path);
        Assert.False(change.Values.ContainsKey("link0"));
        Assert.Throws<ArgumentException>(() => AdministrationService.Prepare(AdminSection.Cluster, "delete", "", "",
            AdministrationService.Row(AdminSection.Cluster, new()), new Dictionary<string, string>()));
    }

    [Fact]
    public void ReplicationCreatesLocalJobAndValidatesItsIdentity()
    {
        var fields = new Dictionary<string, string> { ["id"] = "100-0", ["target"] = "pve2", ["schedule"] = "*/15" };
        var change = AdministrationService.Prepare(AdminSection.Replication, "create", "", "", null, fields);
        Assert.Equal("local", change.Values["type"]);
        fields["id"] = "../100";
        Assert.Throws<ArgumentException>(() => AdministrationService.Prepare(AdminSection.Replication, "create", "", "", null, fields));
    }

    [Fact]
    public void RememberedSecretIsBoundToEndpointTlsModeAccountAndRealm()
    {
        var config = new AppConfig { Server = "pve", Port = "8006", Username = "root", Realm = "pam" };
        var saved = new RememberedCredential("pve", "8006", false, false, "root", "pam", "secret");
        Assert.DoesNotContain("secret", saved.ToString());
        Assert.True(saved.Matches(config));
        config.Server = "other"; Assert.False(saved.Matches(config)); config.Server = "pve";
        config.Port = "443"; Assert.False(saved.Matches(config)); config.Port = "8006";
        config.SkipSsl = true; Assert.False(saved.Matches(config)); config.SkipSsl = false;
        config.Username = "other"; Assert.False(saved.Matches(config)); config.Username = "root";
        config.Realm = "pve"; Assert.False(saved.Matches(config)); config.Realm = "pam";
        config.UseApiToken = true; Assert.False(saved.Matches(config));
    }

    [Fact]
    public void RememberMeIsOptInAndMalformedSecretsFailClosed()
    {
        var config = new AppConfig { ProtectedCredential = "corrupted" };
        Assert.False(config.RememberMe);
        Assert.Null(RememberedCredential.Restore(config));
        config.RememberMe = true;
        Assert.Null(RememberedCredential.Restore(config));
    }

    [Fact]
    public void WindowsProtectionRoundTripsWithoutSerializingPlaintext()
    {
        if (!OperatingSystem.IsWindows()) return;
        var config = new AppConfig { RememberMe = true, Server = "pve", Port = "8006", Username = "root", Realm = "pam" };
        config.ProtectedCredential = new RememberedCredential("pve", "8006", false, false, "root", "pam", "test-private-secret").Protect();
        Assert.DoesNotContain("test-private-secret", JsonSerializer.Serialize(config));
        Assert.Equal("test-private-secret", RememberedCredential.Restore(config)?.Secret);
        config.Server = "other";
        Assert.Null(RememberedCredential.Restore(config));
        config.Server = "pve"; config.RememberMe = false;
        Assert.Null(RememberedCredential.Restore(config));
    }

    [Fact]
    public void FirewallChangesCarryTheConfigurationDigest()
    {
        var values = JsonSerializer.Deserialize<Dictionary<string, JsonElement>>("{\"pos\":2,\"digest\":\"current-rules\"}")!;
        var row = AdministrationService.Row(AdminSection.Firewall, values);
        var change = AdministrationService.Prepare(AdminSection.Firewall, "delete", "", "", row, new Dictionary<string, string>());
        Assert.Equal("cluster/firewall/rules/2", change.Path);
        Assert.Equal("current-rules", change.Values["digest"]);
        values.Remove("digest");
        Assert.Throws<ArgumentException>(() => AdministrationService.Prepare(AdminSection.Firewall, "delete", "", "", row, new Dictionary<string, string>()));
    }
}
