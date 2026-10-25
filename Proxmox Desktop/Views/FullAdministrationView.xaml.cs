using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using ProxmoxDesktop.ViewModels;

namespace ProxmoxDesktop.Views;

public sealed partial class FullAdministrationView : UserControl, IDisposable
{
    private ConsoleView? _browser;
    private bool _disposed;

    public FullAdministrationView()
    {
        InitializeComponent();
    }

    public void Configure(IEnumerable<ServerConnection> connections)
    {
        ServerPicker.ItemsSource = connections;
        ServerPicker.SelectedIndex = 0;
    }

    private void Server_SelectionChanged(object sender, SelectionChangedEventArgs e) => OpenServer();
    private void Home_Click(object sender, RoutedEventArgs e) => OpenServer();
    private void Back_Click(object sender, RoutedEventArgs e) => _browser?.GoBack();
    private void Reload_Click(object sender, RoutedEventArgs e) => _browser?.Reload();

    private void OpenServer()
    {
        if (_disposed || BrowserHost is null || ServerPicker.SelectedItem is not ServerConnection connection) return;
        _browser?.Dispose();
        BrowserHost.Content = null;
        _browser = null;
        try
        {
            var session = connection.Api.CreateAdministrationSession();
            Notice.IsOpen = string.IsNullOrEmpty(session.AuthCookieValue);
            Notice.Severity = InfoBarSeverity.Informational;
            Notice.Message = "API token connections require a separate sign-in in the full Proxmox interface. This private browser session is cleared when you leave this view.";
            _browser = new ConsoleView(session, administration: true);
            BrowserHost.Content = _browser;
        }
        catch
        {
            Notice.IsOpen = true;
            Notice.Severity = InfoBarSeverity.Error;
            Notice.Message = "The administration session could not open. Reconnect to this server and try again.";
        }
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _browser?.Dispose();
        _browser = null;
        BrowserHost.Content = null;
    }
}
