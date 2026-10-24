using Microsoft.UI.Xaml;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Services;

namespace ProxmoxDesktop.Views;

public sealed partial class ConsoleWindow : Window
{
    private readonly Uri _uri;
    private bool _closed;
    public ConsoleWindow(MachineData machine, string url)
    {
        _uri = new Uri(url);
        InitializeComponent();
        Title = $"Console · {machine.Name} · VMID {machine.Vmid}";
        ConsoleTitle.Text = Title;
        WindowChrome.Apply(this, TitleBarDragRegion, 1280, 800);
        Closed += (_, _) => { _closed = true; ConsoleWebView.Close(); };
    }

    private async void Root_Loaded(object sender, RoutedEventArgs e)
    {
        try
        {
            await ConsoleWebView.EnsureCoreWebView2Async();
            if (!_closed) ConsoleWebView.Source = _uri;
        }
        catch
        {
            if (!_closed)
            {
                ConsoleError.Message = "The embedded console could not start. Install Microsoft Edge WebView2 Runtime and reopen the console.";
                ConsoleError.IsOpen = true;
            }
        }
        finally { if (!_closed) { LoadingRing.IsActive = false; LoadingRing.Visibility = Visibility.Collapsed; } }
    }
}
