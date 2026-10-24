using System.IO;
using Microsoft.UI.Xaml;
using Microsoft.Web.WebView2.Core;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Services;

namespace ProxmoxDesktop.Views;

public sealed partial class ConsoleWindow : Window
{
    private readonly ConsoleSession _session;
    private bool _closed;
    private bool _initializing;
    public ConsoleWindow(MachineData machine, ConsoleSession session)
    {
        _session = session;
        InitializeComponent();
        Title = $"Console · {machine.Name} · VMID {machine.Vmid}";
        ConsoleTitle.Text = Title;
        WindowChrome.Apply(this, TitleBarDragRegion, 1280, 800);
        Closed += (_, _) => { _closed = true; ConsoleWebView.Close(); };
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
            core.ServerCertificateErrorDetected += (_, args) =>
            {
                args.Action = _session.SkipSslVerification && _session.IsTrustedEndpoint(args.RequestUri)
                    ? CoreWebView2ServerCertificateErrorAction.AlwaysAllow
                    : CoreWebView2ServerCertificateErrorAction.Cancel;
            };
            core.NavigationStarting += (_, args) =>
            {
                if (!_session.IsTrustedEndpoint(args.Uri))
                {
                    args.Cancel = true;
                    ShowError("The console redirected to another server. Check the Proxmox address and reverse-proxy access rules.");
                }
            };
            core.NewWindowRequested += (_, args) => args.Handled = true;
            core.NavigationCompleted += (_, args) =>
            {
                if (_closed) return;
                if (args.IsSuccess) ConsoleError.IsOpen = false;
                else
                    ShowError("The console page could not load. Check the server connection and certificate settings, then reopen the console.");
            };
            var cookie = core.CookieManager.CreateCookie("PVEAuthCookie", _session.AuthCookieValue,
                _session.Url.IdnHost, "/");
            cookie.IsSecure = true;
            // Proxmox's authOK() reads this cookie from JavaScript. Match its
            // browser login cookie rather than hiding it from the console UI.
            cookie.IsHttpOnly = false;
            cookie.SameSite = CoreWebView2CookieSameSiteKind.Lax;
            // No Expires: this is a session cookie inside an InPrivate profile.
            core.CookieManager.AddOrUpdateCookie(cookie);
            // Installing the cookie before navigation also authenticates the
            // page's API calls and WebSocket handshake, just like a browser login.
            core.Navigate(_session.Url.AbsoluteUri);
        }
        catch
        {
            if (!_closed)
            {
                ShowError("The embedded console could not start. Check that Microsoft Edge WebView2 Runtime is installed and reopen the console.");
            }
        }
        finally { if (!_closed) { LoadingRing.IsActive = false; LoadingRing.Visibility = Visibility.Collapsed; } }
    }

    private void ShowError(string message)
    {
        if (_closed) return;
        ConsoleError.Message = message;
        ConsoleError.IsOpen = true;
    }
}
