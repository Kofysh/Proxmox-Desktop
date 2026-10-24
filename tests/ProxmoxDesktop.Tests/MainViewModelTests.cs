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

    private sealed class DelayedSpiceTransport : HttpMessageHandler
    {
        public TaskCompletionSource<HttpResponseMessage> Spice { get; } = new(TaskCreationOptions.RunContinuationsAsynchronously);
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct) =>
            request.RequestUri!.AbsolutePath.EndsWith("spiceproxy") ? Spice.Task : Task.FromResult(
                new HttpResponseMessage(HttpStatusCode.OK) { Content = new StringContent("{\"data\":[]}") });
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task LateSpiceResponseCannotReopenAClosedOrStoppedMachine(bool stopped)
    {
        var transport = new DelayedSpiceTransport();
        var api = new ApiClient(new ServerInfo("example.invalid"), transport);
        await api.LoginWithTokenAsync("test@pve!test", "test-only");
        using var vm = new MainViewModel(api) { SelectedMachine = Machine, SearchQuery = "retained-filter" };
        var opened = false;
        vm.OnOpenSpice += (_, _) => opened = true;
        var opening = vm.OpenSpiceAsync(Machine);
        if (stopped) vm.SelectedMachine = Machine with { Status = "stopped" };
        else vm.CloseMachine();
        transport.Spice.SetResult(new HttpResponseMessage(HttpStatusCode.OK)
        { Content = new StringContent("{\"data\":{\"host\":\"test\",\"tls-port\":61000}}") });
        await opening;
        Assert.False(opened);
        Assert.Equal("retained-filter", vm.SearchQuery);
        Assert.Equal(stopped, vm.IsMachineOpen);
    }
}
