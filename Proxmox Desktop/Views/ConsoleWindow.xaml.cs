using System.Windows;
using ProxmoxDesktop.Api.Models;

namespace ProxmoxDesktop.Views;

public partial class ConsoleWindow : Wpf.Ui.Controls.UiWindow
{
    private readonly string _url;
    public ConsoleWindow(MachineData machine, string url)
    {
        InitializeComponent();
        _url = url;
        Title = $"Console - {machine.Name} (VMID {machine.Vmid})";
        Width = 1280;
        Height = 780;
        Loaded += async (_, _) =>
        {
            try
            {
                await ConsoleWebView.EnsureCoreWebView2Async();
                ConsoleWebView.CoreWebView2.Navigate(_url);
            }
            catch
            {
                new FluentDialog(this, "Console unavailable",
                    "The embedded console could not start. Check that Microsoft Edge WebView2 Runtime is installed, then reopen the console.").ShowDialog();
                Close();
            }
        };
    }
}
