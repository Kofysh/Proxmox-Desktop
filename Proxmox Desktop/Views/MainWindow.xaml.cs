using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Config;
using ProxmoxDesktop.Console;
using ProxmoxDesktop.Services;
using ProxmoxDesktop.ViewModels;

namespace ProxmoxDesktop.Views;

public sealed partial class MainWindow : Window
{
    private readonly MainViewModel _vm;
    private readonly SemaphoreSlim _dialogGate = new(1, 1);
    private bool _closed;

    public MainWindow(ApiClient api)
    {
        // Initialize fields before XAML selection events can run.
        _vm = new MainViewModel(api, new ConfigurationService().Config.RefreshIntervalSeconds, new UiDispatcher(DispatcherQueue));
        InitializeComponent();
        Root.DataContext = _vm;
        WindowChrome.Apply(this, TitleBarDragRegion, 1400, 900);
        _vm.ConfirmPowerAction = async (machine, action) => await ShowDialogAsync(
            "Confirm power action",
            $"{action.ToUpperInvariant()} {machine.Name} (VMID {machine.Vmid}) on {machine.ServerName}?" +
            (action is "stop" or "reset" ? "\nUnsaved data may be lost." : ""), true);
        _vm.OnLogout += SignOut;
        _vm.OnNotify += async message => await ShowDialogAsync("Proxmox Desktop", message);
        _vm.OnRequestAddServer += () => App.OpenLogin(AddConnection);
        _vm.OnOpenConsole += (machine, session) =>
        {
            var window = new ConsoleWindow(machine, session);
            App.Track(window);
            window.Activate();
        };
        _vm.OnOpenSpice += async cfg =>
        {
            try { await SpiceLauncher.LaunchAsync(cfg); }
            catch { await ShowDialogAsync("SPICE unavailable", "Check that Virt-Viewer is installed and try again."); }
        };
        Closed += (_, _) => { _closed = true; _vm.Dispose(); };
    }

    private async Task<bool> ShowDialogAsync(string title, string message, bool confirm = false)
    {
        await _dialogGate.WaitAsync();
        try
        {
            if (_closed || Root.XamlRoot is null) return false;
            var dialog = new ContentDialog
            {
                XamlRoot = Root.XamlRoot,
                RequestedTheme = ElementTheme.Dark,
                Title = title,
                Content = new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap },
                CloseButtonText = confirm ? "Cancel" : "OK",
                PrimaryButtonText = confirm ? "Confirm" : string.Empty,
                DefaultButton = ContentDialogButton.Close
            };
            return await dialog.ShowAsync() == ContentDialogResult.Primary;
        }
        finally { _dialogGate.Release(); }
    }

    private async void Root_Loaded(object sender, RoutedEventArgs e) => await _vm.RefreshAsync();

    private void Navigation_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (_vm is null || SectionTitle is null || args.SelectedItem is not NavigationViewItem item) return;
        var section = item.Tag?.ToString() ?? "Overview";
        SectionTitle.Text = section;
        _vm.TypeFilterIndex = section == "Virtual machines" ? 1 : section == "Containers" ? 2 : 0;
        _vm.IsActivityPanelOpen = section == "Activity";
    }

    private static MachineData? Machine(object sender) => (sender as FrameworkElement)?.Tag as MachineData;
    private async void Start_Click(object sender, RoutedEventArgs e) { if (Machine(sender) is { } m) await _vm.Start(m); }
    private async void Shutdown_Click(object sender, RoutedEventArgs e) { if (Machine(sender) is { } m) await _vm.Shutdown(m); }
    private async void Restart_Click(object sender, RoutedEventArgs e) { if (Machine(sender) is { } m) await _vm.Reboot(m); }
    private async void ForceStop_Click(object sender, RoutedEventArgs e) { if (Machine(sender) is { } m) await _vm.ForceStop(m); }
    private async void Console_Click(object sender, RoutedEventArgs e)
    {
        if (Machine(sender) is not { } m) return;
        try { await _vm.OpenNoVnc(m); }
        catch { await ShowDialogAsync("Console unavailable", "The console request failed. Refresh the server and try again."); }
    }
    private void AddServer_Tapped(object sender, TappedRoutedEventArgs e) => App.OpenLogin(AddConnection);
    private void SignOut_Tapped(object sender, TappedRoutedEventArgs e) => SignOut();
    private void AddConnection(IApiClient api) { if (_closed) api.Dispose(); else _vm.AddConnection(api); }
    private void SignOut() { App.OpenLogin(); Close(); }
}
