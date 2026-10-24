using System.Net;
using System.Net.Http;
using ProxmoxDesktop.Api;
using Xunit;

namespace ProxmoxDesktop.Tests;

public class ApiClientTests
{
    private sealed class Transport(Func<HttpRequestMessage, CancellationToken, HttpResponseMessage> respond) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
            => Task.FromResult(respond(request, ct));
    }

    private static HttpResponseMessage Json(string body, HttpStatusCode status = HttpStatusCode.OK)
        => new(status) { Content = new StringContent(body) };

    private static ApiClient Client(Func<HttpRequestMessage, CancellationToken, HttpResponseMessage> respond)
        => new(new ServerInfo("example.invalid"), new Transport(respond));

    private static bool IsNodes(HttpRequestMessage request) => request.RequestUri!.AbsolutePath.EndsWith("/nodes");

    [Fact]
    public async Task UserAgentIsValidAndPresentOnRequests()
    {
        string? userAgent = null;
        using var api = Client((req, _) =>
        {
            userAgent = req.Headers.UserAgent.ToString();
            return Json("{\"data\":[]}");
        });
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        Assert.Equal("ProxmoxDesktop/3.2.0 (Windows; WinUI 3; .NET 10; win-x64)", userAgent);
    }

    [Fact]
    public async Task InventoryIncludesNodeAndTypeForBothMachineKinds()
    {
        using var api = Client((req, _) => Json(IsNodes(req)
            ? "{\"data\":[{\"node\":\"pve1\"}]}" : "{\"data\":[{\"vmid\":101,\"name\":\"test\",\"status\":\"running\"}]}"));
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        var machines = await api.GetAllMachinesAsync();
        Assert.Equal(2, machines.Count);
        Assert.All(machines, m => Assert.Equal("pve1", m.NodeName));
        Assert.Contains(machines, m => m.Type == "qemu");
        Assert.Contains(machines, m => m.Type == "lxc");
    }

    [Theory]
    [InlineData(HttpStatusCode.InternalServerError)]
    [InlineData(HttpStatusCode.Forbidden)]
    public async Task FailedNodeRequestCannotMasqueradeAsAnEmptyInventory(HttpStatusCode failure)
    {
        using var api = Client((req, _) => IsNodes(req) ? Json("{\"data\":[{\"node\":\"pve1\"}]}") : Json("{}", failure));
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        await Assert.ThrowsAnyAsync<Exception>(() => api.GetAllMachinesAsync());
    }

    [Fact]
    public async Task CancelledInventoryRequestPropagatesCancellation()
    {
        using var cts = new CancellationTokenSource();
        using var api = Client((req, ct) =>
        {
            if (IsNodes(req)) return Json("{\"data\":[{\"node\":\"pve1\"}]}");
            cts.Cancel();
            ct.ThrowIfCancellationRequested();
            return Json("{\"data\":[]}");
        });
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => api.GetAllMachinesAsync(cts.Token));
    }

    [Theory]
    [InlineData("{\"data\":null}")]
    [InlineData("{}")]
    [InlineData("not-json")]
    public async Task InvalidMachineResponseIsReported(string body)
    {
        using var api = Client((req, _) => Json(IsNodes(req) ? "{\"data\":[{\"node\":\"pve1\"}]}" : body));
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        await Assert.ThrowsAnyAsync<Exception>(() => api.GetAllMachinesAsync());
    }

    [Fact]
    public async Task ValidEmptyInventoryStillSucceeds()
    {
        using var api = Client((_, _) => Json("{\"data\":[]}"));
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        Assert.Empty(await api.GetAllMachinesAsync());
    }

    [Theory]
    [InlineData("root", "pam", "root%40pam")]
    [InlineData("root@pam", "pam", "root%40pam")]
    [InlineData("alice@pve", "pve", "alice%40pve")]
    public async Task QualifiedUsernameDoesNotDuplicateRealm(string username, string realm, string expected)
    {
        string? submitted = null;
        using var api = Client((req, _) =>
        {
            submitted = req.Content!.ReadAsStringAsync().GetAwaiter().GetResult();
            return Json("{}", HttpStatusCode.Unauthorized);
        });
        await api.LoginAsync(username, "test-only", realm);
        Assert.Contains($"username={expected}&", submitted);
        Assert.DoesNotContain("realm=", submitted);
    }

    [Fact]
    public async Task MismatchedUsernameRealmDoesNotSendCredentials()
    {
        var requests = 0;
        using var api = Client((_, _) => { requests++; return Json("{}"); });
        var result = await api.LoginAsync("root@pam", "test-only", "pve");
        Assert.False(result.IsSuccess);
        Assert.Equal(0, requests);
    }

    [Fact]
    public async Task CloudflareHeaderDoesNotMisattributeAnAuthenticationFailure()
    {
        using var api = Client((_, _) =>
        {
            var response = Json("{\"data\":null}", HttpStatusCode.Unauthorized);
            response.Headers.Server.ParseAdd("cloudflare");
            return response;
        });
        var result = await api.LoginAsync("root", "test-only", "pam");
        Assert.False(result.IsSuccess);
        Assert.Contains("HTTP 401", result.Message);
        Assert.Contains("username, password and realm", result.Message);
        Assert.DoesNotContain("Cloudflare proxy rejected", result.Message);
    }

    [Theory]
    [InlineData("root", "pam")]
    [InlineData("root@pam", "pam")]
    [InlineData("alice", "pve")]
    public async Task LoginMatchesProxmoxRealmConcatenationContract(string username, string realm)
    {
        using var api = Client((req, _) =>
        {
            var body = req.Content!.ReadAsStringAsync().GetAwaiter().GetResult();
            var form = body.Split('&').Select(p => p.Split('=', 2)).ToDictionary(
                p => WebUtility.UrlDecode(p[0]), p => WebUtility.UrlDecode(p[1]));
            var effectiveUsername = form["username"];
            if (form.TryGetValue("realm", out var extraRealm)) effectiveUsername += "@" + extraRealm;
            var expected = username.Contains('@') ? username : $"{username}@{realm}";
            return effectiveUsername == expected
                ? Json("{\"data\":{\"ticket\":\"test-ticket\",\"CSRFPreventionToken\":\"test-csrf\",\"username\":\"" + expected + "\"}}")
                : Json("{\"data\":null}", HttpStatusCode.Unauthorized);
        });
        var result = await api.LoginAsync(username, "test-only", realm);
        Assert.True(result.IsSuccess, result.Message);
    }
}
