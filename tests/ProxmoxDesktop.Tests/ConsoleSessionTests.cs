using System.Net;
using System.Net.Http;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Api.Models;
using Xunit;

namespace ProxmoxDesktop.Tests;

public class ConsoleSessionTests
{
    [Fact]
    public async Task FullAdministrationUsesExistingTicketAtTheExactServerOrigin()
    {
        using var api = new ApiClient(new ServerInfo("example.invalid", 8443, true), new Transport());
        await api.LoginAsync("root", "test-only", "pam");
        var session = api.CreateAdministrationSession();
        Assert.Equal("https://example.invalid:8443/", session.Url.AbsoluteUri);
        Assert.Equal(Ticket, Uri.UnescapeDataString(session.AuthCookieValue));
        Assert.True(session.SkipSslVerification);
        Assert.False(session.IsTrustedEndpoint("https://other.invalid:8443/"));
        Assert.DoesNotContain(Ticket, session.ToString());
    }

    [Fact]
    public async Task TokenAdministrationNeverExposesTokenToTheBrowser()
    {
        using var api = new ApiClient(new ServerInfo("example.invalid"), new Transport());
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        var session = api.CreateAdministrationSession();
        Assert.Empty(session.AuthCookieValue);
        Assert.Equal("https://example.invalid:8006/", session.ToString());
    }

    private const string Ticket = "PVE:root@pam:123::test+/=";
    private sealed class Transport : HttpMessageHandler
    {
        public int Requests;
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
        {
            Requests++;
            return Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK)
            {
                Content = new StringContent(request.RequestUri!.AbsolutePath.EndsWith("/ticket")
                    ? "{\"data\":{\"ticket\":\"" + Ticket + "\",\"CSRFPreventionToken\":\"test-csrf\",\"username\":\"root@pam\"}}"
                    : "{\"data\":[]}")
            });
        }
    }

    [Theory]
    [InlineData("qemu", "novnc", "kvm")]
    [InlineData("lxc", "novnc", "lxc")]
    [InlineData("qemu", "xtermjs", "kvm")]
    [InlineData("lxc", "xtermjs", "lxc")]
    public async Task ConsolePageReceivesBrowserSessionWithoutCredentialsInUrl(string type, string viewer, string expected)
    {
        var transport = new Transport();
        using var api = new ApiClient(new ServerInfo("example.invalid", 8443), transport);
        Assert.True((await api.LoginAsync("root", "test-only", "pam")).IsSuccess);
        var session = await api.CreateConsoleSessionAsync(new MachineData
        {
            Vmid = 101, Name = "VM & name #1", NodeName = "node-1", Type = type
        }, viewer);

        Assert.Equal("https://example.invalid:8443", session.Url.GetLeftPart(UriPartial.Authority));
        Assert.Equal("/", session.Url.AbsolutePath);
        var query = session.Url.Query.TrimStart('?').Split('&').Select(p => p.Split('=', 2))
            .ToDictionary(p => Uri.UnescapeDataString(p[0]), p => Uri.UnescapeDataString(p[1]));
        Assert.Equal(expected, query["console"]);
        Assert.Equal("1", query[viewer]);
        Assert.Equal("VM & name #1", query["vmname"]);
        Assert.Equal("101", query["vmid"]);
        Assert.Equal("node-1", query["node"]);
        Assert.Empty(session.Url.Fragment);
        Assert.DoesNotContain("ticket", session.Url.AbsoluteUri, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("PVEAuthCookie", session.Url.AbsoluteUri);
        Assert.Equal(Ticket, Uri.UnescapeDataString(session.AuthCookieValue));
        Assert.DoesNotContain(Ticket, session.ToString());
        // The browser creates its own proxy; pre-creating one consumes a second
        // ticket/port and does not authenticate the browser's first request.
        Assert.Equal(1, transport.Requests);
    }

    [Fact]
    public async Task ApiTokenDoesNotLaunchAnUnauthenticatedBrowserConsole()
    {
        var transport = new Transport();
        using var api = new ApiClient(new ServerInfo("example.invalid"), transport);
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        var error = await Assert.ThrowsAsync<InvalidOperationException>(() =>
            api.CreateConsoleSessionAsync(new MachineData(), "novnc"));
        Assert.Contains("password session", error.Message);
        Assert.Equal(1, transport.Requests);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task CertificateChoiceIsPreservedAndLimitedToTheConfiguredTlsEndpoint(bool skipSsl)
    {
        using var api = new ApiClient(new ServerInfo("example.invalid", 8443, skipSsl), new Transport());
        await api.LoginAsync("root", "test-only", "pam");
        var session = await api.CreateConsoleSessionAsync(new MachineData(), "novnc");
        Assert.Equal(skipSsl, session.SkipSslVerification);
        Assert.True(session.IsTrustedEndpoint("https://example.invalid:8443/api2/json/"));
        Assert.True(session.IsTrustedEndpoint("wss://example.invalid:8443/api2/json/"));
        Assert.False(session.IsTrustedEndpoint("http://example.invalid:8443/"));
        Assert.False(session.IsTrustedEndpoint("https://example.invalid/"));
        Assert.False(session.IsTrustedEndpoint("https://other.invalid:8443/"));
        Assert.False(session.IsTrustedEndpoint("https://example.invalid.attacker.invalid:8443/"));
    }
}
