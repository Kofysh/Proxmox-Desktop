using System.IO;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Web.WebView2.Core;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Console;

namespace ProxmoxDesktop.Views;

public sealed partial class ConsoleView : UserControl, IDisposable
{
    private readonly ConsoleSession? _session;
    private readonly SpiceObject? _spice;
    private readonly string? _proxyOverride;
    private SpiceBridge? _bridge;
    private bool _closed;
    private bool _initializing;
    public ConsoleView(ConsoleSession session)
    {
        _session = session;
        InitializeComponent();
        Unloaded += (_, _) => Dispose();
    }

    public ConsoleView(SpiceObject spice, string? proxyOverride)
    {
        _spice = spice;
        _proxyOverride = proxyOverride;
        InitializeComponent();
        Unloaded += (_, _) => Dispose();
    }

    private async void Root_Loaded(object sender, RoutedEventArgs e)
    {
        if (_initializing || _closed) return;
        _initializing = true;
        try
        {
            var browserData = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "ProxmoxDesktop", "WebView2");
            var environment = await CoreWebView2Environment.CreateWithOptionsAsync(null, browserData, null);
            if (_closed) return;
            var options = environment.CreateCoreWebView2ControllerOptions();
            // Each console gets its own private profile, including consoles for
            // different users or ports on the same host. No ticket survives it.
            options.ProfileName = "Console-" + Guid.NewGuid().ToString("N");
            options.IsInPrivateModeEnabled = true;
            await ConsoleWebView.EnsureCoreWebView2Async(environment, options);
            if (_closed) return;
            var core = ConsoleWebView.CoreWebView2;
            if (_spice is not null)
            {
                _bridge = new SpiceBridge(_spice, Path.Combine(AppContext.BaseDirectory, "Assets", "Spice"), _proxyOverride);
                await _bridge.StartAsync();
                if (_closed) { await _bridge.DisposeAsync(); return; }
                core.NavigationStarting += (_, args) => args.Cancel = !_bridge.OwnsNavigation(args.Uri);
                core.NewWindowRequested += (_, args) => args.Handled = true;
                core.WebMessageReceived += (_, args) =>
                {
                    if (_closed || !_bridge.OwnsNavigation(args.Source)) return;
                    using var message = System.Text.Json.JsonDocument.Parse(args.WebMessageAsJson);
                    if (message.RootElement.ValueKind != System.Text.Json.JsonValueKind.Object ||
                        !message.RootElement.TryGetProperty("type", out var kind) || kind.ValueKind != System.Text.Json.JsonValueKind.String) return;
                    var type = kind.GetString();
                    if (type == "spice-ready") { LoadingRing.IsActive = false; LoadingRing.Visibility = Visibility.Collapsed; SpiceStatus.Visibility = Visibility.Visible; }
                    else if (type == "spice-error") ShowError(_bridge.LastError ?? "SPICE could not connect. Check the VM's SPICE display and proxy connection, then reconnect.");
                };
                core.Navigate(_bridge.PageUri.AbsoluteUri);
                return;
            }
            var session = _session!;
            core.ServerCertificateErrorDetected += (_, args) =>
            {
                args.Action = session.SkipSslVerification && session.IsTrustedEndpoint(args.RequestUri)
                    ? CoreWebView2ServerCertificateErrorAction.AlwaysAllow
                    : CoreWebView2ServerCertificateErrorAction.Cancel;
            };
            core.NavigationStarting += (_, args) =>
            {
                if (!session.IsTrustedEndpoint(args.Uri))
                {
                    args.Cancel = true;
                    ShowError("The console redirected to another server. Check the Proxmox address and reverse-proxy access rules.");
                }
            };
            core.NewWindowRequested += (_, args) => args.Handled = true;
            core.NavigationCompleted += (_, args) =>
            {
                if (_closed) return;
                LoadingRing.IsActive = false;
                LoadingRing.Visibility = Visibility.Collapsed;
                if (args.IsSuccess) ConsoleError.IsOpen = false;
                else
                    ShowError("The console page could not load. Check the server connection and certificate settings, then reopen the console.");
            };
            var cookie = core.CookieManager.CreateCookie("PVEAuthCookie", session.AuthCookieValue,
                session.Url.IdnHost, "/");
            cookie.IsSecure = true;
            // Proxmox's authOK() reads this cookie from JavaScript. Match its
            // browser login cookie rather than hiding it from the console UI.
            cookie.IsHttpOnly = false;
            cookie.SameSite = CoreWebView2CookieSameSiteKind.Lax;
            // No Expires: this is a session cookie inside an InPrivate profile.
            core.CookieManager.AddOrUpdateCookie(cookie);
            // Installing the cookie before navigation also authenticates the
            // page's API calls and WebSocket handshake, just like a browser login.
            core.Navigate(session.Url.AbsoluteUri);
        }
        catch
        {
            if (!_closed)
            {
                ShowError(_spice is null
                    ? "The embedded console could not start. Check that Microsoft Edge WebView2 Runtime is installed and reopen the console."
                    : "The SPICE console could not start. Check the proxy address, SPICE display configuration and WebView2 Runtime, then reconnect.");
            }
        }
        // NavigationCompleted hides the indicator when the document is ready.
    }

    private void ShowError(string message)
    {
        if (_closed) return;
        ConsoleError.Message = message;
        ConsoleError.IsOpen = true;
        SpiceStatus.Visibility = Visibility.Collapsed;
        LoadingRing.IsActive = false;
        LoadingRing.Visibility = Visibility.Collapsed;
    }

    public void Dispose()
    {
        if (_closed) return;
        _closed = true;
        ConsoleWebView.Close();
        if (_bridge is not null) _ = _bridge.DisposeAsync().AsTask();
    }
}
