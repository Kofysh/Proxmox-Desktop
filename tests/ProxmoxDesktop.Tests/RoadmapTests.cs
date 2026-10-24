using System.Net;
using System.Net.Http;
using System.Text.Json;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Services;
using ProxmoxDesktop.ViewModels;
using Xunit;

namespace ProxmoxDesktop.Tests;

public class RoadmapTests
{
    private sealed class Transport(Func<HttpRequestMessage, HttpResponseMessage> reply) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage r, CancellationToken ct) => Task.FromResult(reply(r));
    }
    private static HttpResponseMessage Json(string body = "{\"data\":[]}", HttpStatusCode status = HttpStatusCode.OK) => new(status) { Content = new StringContent(body) };
    private static MachineData Machine(int id, string server = "example.invalid") => new() { Vmid = id, Name = "test", ServerName = server, NodeName = "pve", Type = "qemu", Status = "running" };

    [Fact]
    public async Task BulkConfirmationWaitsAndCancelSendsNothing()
    {
        var posts = 0;
        var api = new ApiClient(new ServerInfo("example.invalid"), new Transport(r => { if (r.Method == HttpMethod.Post) posts++; return Json(); }));
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        using var vm = new MainViewModel(api);
        vm.Machines.Add(Machine(100));
        var confirm = new TaskCompletionSource<bool>();
        vm.ConfirmBulkPowerAction = (machines, _) => { Assert.Single(machines); return confirm.Task; };
        var pending = vm.BulkActionAsync([Machine(100), Machine(100)], "stop");
        Assert.False(pending.IsCompleted);
        Assert.Equal(0, posts);
        Assert.Empty(await vm.BulkActionAsync([Machine(100)], "stop"));
        confirm.SetResult(false);
        Assert.Empty(await pending);
        Assert.Equal(0, posts);
        Assert.False(vm.IsBulkRunning);
    }

    [Fact]
    public async Task BulkRechecksLocksAfterConfirmationAndSubmitsEligibleMachineOnlyOnce()
    {
        var posts = new List<string>();
        var api = new ApiClient(new ServerInfo("example.invalid"), new Transport(r =>
        { if (r.Method == HttpMethod.Post) posts.Add(r.RequestUri!.AbsolutePath); return Json(); }));
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        using var vm = new MainViewModel(api);
        vm.Machines.Add(Machine(100)); vm.Machines.Add(Machine(101));
        vm.ConfirmBulkPowerAction = (_, _) =>
        {
            vm.Machines[1] = Machine(101) with { Lock = "backup" };
            return Task.FromResult(true);
        };
        var results = await vm.BulkActionAsync([Machine(100), Machine(100), Machine(101), Machine(102)], "shutdown");
        Assert.Equal("/api2/json/nodes/pve/qemu/100/status/shutdown", Assert.Single(posts));
        Assert.Equal(3, results.Count);
        Assert.Equal(2, results.Count(r => r.Outcome.Contains("locked")));
        Assert.False(vm.IsBulkRunning);
    }

    [Fact]
    public async Task PowerSubmissionDoesNotRetryTransportFailure()
    {
        var posts = 0;
        using var api = new ApiClient(new ServerInfo("example.invalid"), new Transport(r =>
        {
            if (r.Method == HttpMethod.Get) return Json();
            posts++; throw new HttpRequestException("Connection lost after sending request");
        }));
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        Assert.Equal(PowerResult.Error, await api.PowerActionAsync(Machine(100), "shutdown"));
        Assert.Equal(1, posts);
    }

    [Fact]
    public async Task BulkDeduplicatesFullIdentityAndReportsPartialResults()
    {
        var requests = new List<MachineData>();
        var result = await BulkPowerService.ExecuteAsync([
            Machine(100), Machine(100), Machine(100, "other.invalid"), Machine(102) with { Lock = "backup" },
            Machine(103) with { Status = "stopped" }, Machine(104)], "shutdown", (m, _, _) =>
        { requests.Add(m); return Task.FromResult(m.Vmid == 104 ? PowerResult.Forbidden : PowerResult.Ok); });
        Assert.Equal(3, requests.Count);
        Assert.Equal(5, result.Count);
        Assert.Equal(2, result.Count(r => r.Outcome == "Submitted"));
        Assert.Contains(result, r => r.Machine.Vmid == 102 && r.Outcome.Contains("locked"));
        Assert.Contains(result, r => r.Machine.Vmid == 104 && r.Outcome == "Permission denied");
    }

    [Fact]
    public async Task CancellationDoesNotSubmitRemainingBulkRequests()
    {
        using var cancellation = new CancellationTokenSource();
        var requests = 0;
        var result = await BulkPowerService.ExecuteAsync([Machine(100), Machine(101)], "stop", (_, _, _) =>
        { requests++; cancellation.Cancel(); return Task.FromResult(PowerResult.Ok); }, cancellation.Token);
        Assert.Equal(1, requests);
        Assert.Equal("Submitted", result[0].Outcome);
        Assert.Equal("Cancelled before submission", result[1].Outcome);
    }

    [Fact]
    public void HistoryPreservesGapsAndUsesActualCapacityAndTimes()
    {
        var rows = JsonSerializer.Deserialize<List<Dictionary<string, JsonElement>>>("""
            [{"time":200,"cpu":null,"mem":null},{"time":100,"cpu":0.25,"mem":512,"maxmem":1024},
             {"time":300,"cpu":0,"mem":0,"maxmem":0},{"time":null,"cpu":0.3}]
            """)!;
        var samples = ResourceSample.Parse(rows);
        Assert.Equal(3, samples.Count);
        Assert.Equal(100, samples[0].Time.ToUnixTimeSeconds());
        Assert.Equal(25, samples[0].CpuPercent);
        Assert.Equal(50, samples[0].MemoryPercent);
        Assert.Null(samples[1].CpuPercent);
        Assert.Null(samples[1].MemoryPercent);
        Assert.Equal(0, samples[2].CpuPercent);
        Assert.Null(samples[2].MemoryPercent);
    }

    [Theory]
    [InlineData(HttpStatusCode.Forbidden)]
    [InlineData(HttpStatusCode.InternalServerError)]
    public async Task ResourcePermissionsCannotMasqueradeAsEmptyData(HttpStatusCode status)
    {
        using var api = new ApiClient(new ServerInfo("example.invalid"), new Transport(r => Json(status: r.RequestUri!.AbsolutePath.EndsWith("nodes") ? HttpStatusCode.OK : status)));
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        await Assert.ThrowsAnyAsync<Exception>(() => api.GetResourceListAsync("storage"));
    }

    [Fact]
    public async Task MutationsAreNotRetriedAndDoNotExposeSubmittedSecrets()
    {
        var count = 0;
        using var api = new ApiClient(new ServerInfo("example.invalid"), new Transport(r =>
        { if (r.Method == HttpMethod.Get) return Json(); count++; return Json("{\"errors\":{\"password\":\"test-secret\"}}", HttpStatusCode.InternalServerError); }));
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        var error = await Assert.ThrowsAsync<HttpRequestException>(() => api.ChangeResourceAsync(HttpMethod.Post, "access/users", new Dictionary<string,string> { ["password"] = "test-secret" }));
        Assert.Equal(1, count);
        Assert.DoesNotContain("test-secret", error.Message);
    }

    [Fact]
    public async Task ChangesUseCsrfAndEncodedFormAndAcceptNullData()
    {
        string? form = null;
        using var api = new ApiClient(new ServerInfo("example.invalid"), new Transport(r =>
        {
            if (r.RequestUri!.AbsolutePath.EndsWith("ticket")) return Json("{\"data\":{\"ticket\":\"fake-ticket\",\"CSRFPreventionToken\":\"fake-csrf\",\"username\":\"test@pve\"}}");
            Assert.Equal("fake-csrf", r.Headers.GetValues("CSRFPreventionToken").Single());
            Assert.Equal(HttpMethod.Put, r.Method);
            form = r.Content!.ReadAsStringAsync().GetAwaiter().GetResult();
            return Json("{\"data\":null}");
        }));
        await api.LoginAsync("test", "fake-only", "pve");
        var result = await api.ChangeResourceAsync(HttpMethod.Put, "access/users/test%40pve", new Dictionary<string,string> { ["comment"] = "a & b" });
        Assert.Equal("comment=a+%26+b", form);
        Assert.Equal(JsonValueKind.Null, result.ValueKind);
    }
}
