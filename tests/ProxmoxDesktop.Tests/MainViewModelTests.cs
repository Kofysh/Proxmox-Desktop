using System.Net;
using System.Net.Http;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.ViewModels;
using Xunit;

namespace ProxmoxDesktop.Tests;

public class MainViewModelTests
{
    private sealed class Transport : HttpMessageHandler
    {
        public int PowerRequests;
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
        {
            if (request.Method == HttpMethod.Post) PowerRequests++;
            return Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK) { Content = new StringContent("{\"data\":[]}") });
        }
    }

    private static readonly MachineData Machine = new() { ServerName = "example.invalid", NodeName = "pve1", Type = "qemu", Vmid = 101, Name = "test", Status = "running" };

    [Fact]
    public async Task PowerRequestWaitsForTheNativeAsyncConfirmation()
    {
        var transport = new Transport();
        var api = new ApiClient(new ServerInfo("example.invalid"), transport);
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        using var vm = new MainViewModel(api);
        var confirmation = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        vm.ConfirmPowerAction = (_, _) => confirmation.Task;
        var action = vm.PowerActionAsync(new PowerActionArgs(Machine, "shutdown"));
        Assert.False(action.IsCompleted);
        Assert.Equal(0, transport.PowerRequests);
        confirmation.SetResult(true);
        await action;
        Assert.Equal(1, transport.PowerRequests);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task CancelledOrAbsentDialogNeverSendsAPowerRequest(bool provideDialog)
    {
        var transport = new Transport();
        var api = new ApiClient(new ServerInfo("example.invalid"), transport);
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        using var vm = new MainViewModel(api);
        if (provideDialog) vm.ConfirmPowerAction = (_, _) => Task.FromResult(false);
        await vm.PowerActionAsync(new PowerActionArgs(Machine, "stop"));
        Assert.Equal(0, transport.PowerRequests);
    }

    [Fact]
    public async Task StoppedMachineOpensDetailsWithoutStartingAConsoleAndKeepsFilters()
    {
        var api = new ApiClient(new ServerInfo("example.invalid"), new Transport());
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        using var vm = new MainViewModel(api) { SearchQuery = "retained-filter" };
        var opened = false;
        vm.OnOpenConsole += (_, _) => opened = true;
        await vm.OpenMachineAsync(Machine with { Status = "stopped" });
        Assert.True(vm.IsMachineOpen);
        Assert.False(opened);
        vm.CloseMachine();
        Assert.False(vm.IsMachineOpen);
        Assert.Equal("retained-filter", vm.SearchQuery);
    }

    private sealed class PasswordTransport : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct) =>
            Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK)
            { Content = new StringContent("{\"data\":{\"ticket\":\"test-ticket\",\"CSRFPreventionToken\":\"test-csrf\",\"username\":\"root@pam\"}}") });
    }

    [Theory]
    [InlineData("qemu", "kvm")]
    [InlineData("lxc", "lxc")]
    public async Task ClickingARunningMachineAlwaysOpensXterm(string type, string console)
    {
        var api = new ApiClient(new ServerInfo("example.invalid"), new PasswordTransport());
        await api.LoginAsync("root", "test-only", "pam");
        using var vm = new MainViewModel(api);
        ConsoleSession? session = null;
        vm.OnOpenConsole += (_, value) => session = value;
        await vm.OpenMachineAsync(Machine with { Type = type });
        Assert.NotNull(session);
        Assert.Contains("xtermjs=1", session.Url.Query);
        Assert.Contains("console=" + console, session.Url.Query);
        Assert.DoesNotContain("novnc", session.Url.Query);
        Assert.True(vm.IsMachineOpen);
    }
}
