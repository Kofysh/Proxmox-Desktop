using System.Net;
using System.Net.Http;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Config;
using ProxmoxDesktop.ViewModels;
using Xunit;

namespace ProxmoxDesktop.Tests;

public class LoginViewModelTests
{
    [Fact]
    public async Task UnavailableSavedRealmWithoutARestoredSecretFallsBackToAvailableRealm()
    {
        var config = new ConfigurationService(Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString(), "config.json"));
        config.Config.Server = "example.invalid";
        config.Config.Realm = "removed-realm";
        var vm = new LoginViewModel(config, info => new ApiClient(info, new Transport(req => Task.FromResult(Endpoint(req)))));
        await vm.LoadRealmsAsync();
        Assert.Null(vm.ErrorMessage);
        Assert.Equal("pam", vm.SelectedRealm?.Realm);
        vm.ApiClient?.Dispose();
    }

    [Fact]
    public void UncheckingRememberMeRemovesSavedCredentialsImmediately()
    {
        var path = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString(), "config.json");
        try
        {
            var config = new ConfigurationService(path);
            config.Config.RememberMe = true;
            config.Config.ProtectedCredential = "old-ciphertext";
            var vm = new LoginViewModel(config);
            vm.RememberMe = false;
            var persisted = new ConfigurationService(path).Config;
            Assert.False(persisted.RememberMe);
            Assert.Null(persisted.ProtectedCredential);
        }
        finally { if (Directory.Exists(Path.GetDirectoryName(path))) Directory.Delete(Path.GetDirectoryName(path)!, true); }
    }

    [Fact]
    public async Task RestoredPasswordCannotFollowAChangedRealm()
    {
        if (!OperatingSystem.IsWindows()) return;
        var path = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString(), "config.json");
        var config = new ConfigurationService(path);
        config.Config.Server = "example.invalid";
        config.Config.Username = "test";
        config.Config.Realm = "pve";
        config.Config.RememberMe = true;
        config.Config.ProtectedCredential = new RememberedCredential("example.invalid", "8006", false, false, "test", "pve", "private-test").Protect();
        var vm = new LoginViewModel(config, info => new ApiClient(info, new Transport(req => Task.FromResult(Endpoint(req)))));
        Assert.Equal("private-test", vm.Password);
        await vm.LoadRealmsAsync();
        Assert.Equal("pve", vm.SelectedRealm?.Realm);
        Assert.Equal("private-test", vm.Password);
        vm.SelectedRealm = vm.Realms.Single(r => r.Realm == "pam");
        Assert.Empty(vm.Password);
        Assert.False(vm.LoginCommand.CanExecute(null));
        vm.ApiClient?.Dispose();
    }

    private sealed class Transport(Func<HttpRequestMessage, Task<HttpResponseMessage>> respond) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
            => respond(request);
    }

    private static HttpResponseMessage Json(string body, HttpStatusCode status = HttpStatusCode.OK)
        => new(status) { Content = new StringContent(body) };

    private static HttpResponseMessage Endpoint(HttpRequestMessage request)
        => Json(request.RequestUri!.AbsolutePath.EndsWith("version")
            ? "{\"data\":{\"version\":\"9.0\"}}"
            : "{\"data\":[{\"realm\":\"pam\"},{\"realm\":\"pve\"}]}");

    private static LoginViewModel Model(Func<HttpRequestMessage, Task<HttpResponseMessage>>? respond = null)
    {
        var config = new ConfigurationService();
        config.Config.Server = "example.invalid";
        config.Config.Port = "8006";
        config.Config.UseApiToken = false;
        var vm = new LoginViewModel(config, info => new ApiClient(info, new Transport(
            respond ?? (req => Task.FromResult(Endpoint(req))))));
        vm.Username = "test";
        vm.Password = "test-only";
        return vm;
    }

    [Fact]
    public async Task LoadingRealmsReenablesLoginAndNotifiesTheButton()
    {
        var release = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var vm = Model(async req => { await release.Task; return Endpoint(req); });
        var notifications = 0;
        vm.LoginCommand.CanExecuteChanged += (_, _) => notifications++;
        var loading = vm.LoadRealmsAsync();
        Assert.True(vm.IsBusy);
        Assert.False(vm.LoginCommand.CanExecute(null));
        Assert.False(vm.LoadRealmsCommand.CanExecute(null));
        release.SetResult();
        await loading;
        Assert.False(vm.IsBusy);
        Assert.True(vm.LoginCommand.CanExecute(null));
        Assert.True(notifications >= 2);
        Assert.Equal("pam", vm.SelectedRealm?.Realm);
        vm.ApiClient?.Dispose();
    }

    [Fact]
    public async Task SelectedRealmIsPreservedDuringLoginAndBusyNeverDropsMidRequest()
    {
        string? submitted = null;
        var vm = Model(async req =>
        {
            if (req.Method != HttpMethod.Post) return Endpoint(req);
            submitted = await req.Content!.ReadAsStringAsync();
            return Json("{}", HttpStatusCode.Unauthorized);
        });
        await vm.LoadRealmsAsync();
        vm.SelectedRealm = vm.Realms.Single(r => r.Realm == "pve");
        var busy = new List<bool>();
        vm.PropertyChanged += (_, e) => { if (e.PropertyName == nameof(vm.IsBusy)) busy.Add(vm.IsBusy); };
        await vm.LoginAsync();
        Assert.Contains("username=test%40pve", submitted);
        Assert.DoesNotContain("realm=", submitted);
        Assert.Equal(new[] { true, false }, busy);
        Assert.Equal("pve", vm.SelectedRealm?.Realm);
        vm.ApiClient?.Dispose();
    }

    [Theory]
    [InlineData("server")]
    [InlineData("port")]
    [InlineData("ssl")]
    public async Task ChangingEndpointInvalidatesOldRealms(string field)
    {
        var vm = Model();
        await vm.LoadRealmsAsync();
        Assert.True(vm.LoginCommand.CanExecute(null));
        if (field == "server") vm.Server = "other.invalid";
        if (field == "port") vm.Port = "443";
        if (field == "ssl") vm.SkipSsl = true;
        Assert.Empty(vm.Realms);
        Assert.Null(vm.SelectedRealm);
        Assert.Null(vm.ApiClient);
        Assert.False(vm.LoginCommand.CanExecute(null));
    }

    [Fact]
    public void TokenModeRequiresTokenFieldsInsteadOfPasswordAndRealm()
    {
        var vm = Model();
        vm.UseApiToken = true;
        Assert.False(vm.LoginCommand.CanExecute(null));
        vm.TokenId = "test@pve!test";
        vm.TokenSecret = "test-only";
        vm.Username = "";
        vm.Password = "";
        Assert.True(vm.LoginCommand.CanExecute(null));
        vm.UseApiToken = false;
        Assert.False(vm.LoginCommand.CanExecute(null));
    }

    [Fact]
    public async Task FailedDiscoveryLeavesAnErrorInsteadOfAnEnabledEmptyRealmMenu()
    {
        var vm = Model(req => Task.FromResult(Json("{}", HttpStatusCode.Forbidden)));
        await vm.LoadRealmsAsync();
        Assert.False(vm.IsBusy);
        Assert.NotEmpty(vm.ErrorMessage!);
        Assert.Null(vm.ApiClient);
        Assert.Empty(vm.Realms);
        Assert.False(vm.LoginCommand.CanExecute(null));
        Assert.True(vm.LoadRealmsCommand.CanExecute(null));
    }

    [Fact]
    public async Task DisappearingRealmPreventsCredentialSubmission()
    {
        var omitPve = false;
        var posts = 0;
        var vm = Model(req =>
        {
            if (req.Method == HttpMethod.Post) posts++;
            if (omitPve && req.RequestUri!.AbsolutePath.EndsWith("domains"))
                return Task.FromResult(Json("{\"data\":[{\"realm\":\"pam\"}]}"));
            return Task.FromResult(Endpoint(req));
        });
        await vm.LoadRealmsAsync();
        vm.SelectedRealm = vm.Realms.Single(r => r.Realm == "pve");
        omitPve = true;
        await vm.LoginAsync();
        Assert.Equal(0, posts);
        Assert.Contains("no longer available", vm.ErrorMessage);
        Assert.Null(vm.SelectedRealm);
    }

    [Fact]
    public async Task RevalidationPreservesPendingTwoFactorCode()
    {
        string? submitted = null;
        var vm = Model(async req =>
        {
            if (req.Method != HttpMethod.Post) return Endpoint(req);
            submitted = await req.Content!.ReadAsStringAsync();
            return Json("{}", HttpStatusCode.Unauthorized);
        });
        await vm.LoadRealmsAsync();
        vm.TotpVisible = true;
        vm.Otp = "123456";
        await vm.LoginAsync();
        Assert.Contains("otp=123456", submitted);
        vm.ApiClient?.Dispose();
    }

    [Theory]
    [InlineData("username")]
    [InlineData("password")]
    [InlineData("realm")]
    public async Task CredentialChangesClearPendingTwoFactorCode(string field)
    {
        var vm = Model();
        await vm.LoadRealmsAsync();
        vm.TotpVisible = true;
        vm.Otp = "123456";
        if (field == "username") vm.Username = "other";
        if (field == "password") vm.Password = "other";
        if (field == "realm") vm.SelectedRealm = vm.Realms.Single(r => r.Realm == "pve");
        Assert.False(vm.TotpVisible);
        Assert.Empty(vm.Otp);
        vm.ApiClient?.Dispose();
    }
}
