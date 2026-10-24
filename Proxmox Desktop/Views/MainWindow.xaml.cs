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
    private ConsoleView? _consoleView;
    private MachineData? _displayedMachine;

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
            if (_closed || _vm.SelectedMachine is not { IsRunning: true } selected || !MainViewModel.SameMachine(machine, selected)) return;
            CloseConsole();
            MachineConsoleNotice.IsOpen = false;
            _consoleView = new ConsoleView(session);
            ConsoleHost.Content = _consoleView;
        };
        _vm.OnOpenSpice += (machine, cfg) =>
        {
            if (_closed || _vm.SelectedMachine is not { IsRunning: true } selected || !MainViewModel.SameMachine(machine, selected)) return;
            CloseConsole();
            MachineConsoleNotice.IsOpen = false;
            _consoleView = new ConsoleView(cfg, SpiceProxyAddress.Text);
            ConsoleHost.Content = _consoleView;
        };
        _vm.PropertyChanged += (_, args) =>
        {
            if (args.PropertyName == nameof(MainViewModel.SelectedMachine)) UpdateMachineDetails();
        };
        Closed += (_, _) => { _closed = true; CloseConsole(); _vm.Dispose(); };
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
        _vm.CloseMachine();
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
        await OpenMachineAsync(m);
    }

    private async Task OpenMachineAsync(MachineData machine)
    {
        if (_vm.SelectedMachine is { } selected && MainViewModel.SameMachine(machine, selected) && _consoleView is not null) return;
        _vm.CloseMachine();
        MachineNavigation.SelectedItem = MachineConsoleTab;
        ConsoleViewer.SelectedIndex = 0;
        try { await _vm.OpenMachineAsync(machine); }
        catch { await ShowDialogAsync("Console unavailable", "The console request failed. Refresh the server and try again."); }
    }

    private async void MachineList_ItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is MachineData machine) await OpenMachineAsync(machine);
    }
    private async void MachineName_Click(object sender, RoutedEventArgs e)
    {
        if (Machine(sender) is { } machine) await OpenMachineAsync(machine);
    }
    private void BackToMachines_Click(object sender, RoutedEventArgs e) => _vm.CloseMachine();
    private void CloseConsole()
    {
        _consoleView?.Dispose();
        _consoleView = null;
        ConsoleHost.Content = null;
    }
    private void UpdateMachineDetails()
    {
        var machine = _vm.SelectedMachine;
        if (machine is null || _displayedMachine is null || !MainViewModel.SameMachine(machine, _displayedMachine) || !machine.IsRunning)
            CloseConsole();
        var started = machine is { IsRunning: true } && _displayedMachine is { IsRunning: false };
        _displayedMachine = machine;
        MachineConsoleNotice.IsOpen = machine is { IsRunning: false };
        MachineConsoleNotice.Message = "This machine is stopped. Start it to connect to its console.";
        if (started) _ = ReloadConsoleAsync();
    }
    private void MachineNavigation_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (ConsolePanel is null || SummaryPanel is null) return;
        var details = (args.SelectedItem as NavigationViewItem)?.Tag?.ToString() == "Details";
        ConsolePanel.Visibility = details ? Visibility.Collapsed : Visibility.Visible;
        SummaryPanel.Visibility = details ? Visibility.Visible : Visibility.Collapsed;
    }
    private async void ConsoleViewer_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (SpiceOptions is not null) SpiceOptions.Visibility = ConsoleViewer.SelectedIndex == 2 ? Visibility.Visible : Visibility.Collapsed;
        if (ConsoleHost is not null && _vm?.SelectedMachine is not null) await ReloadConsoleAsync();
    }
    private async void ReconnectConsole_Click(object sender, RoutedEventArgs e) => await ReloadConsoleAsync();
    private async Task ReloadConsoleAsync()
    {
        if (_vm.SelectedMachine is not { IsRunning: true } machine) return;
        CloseConsole();
        try
        {
            if (ConsoleViewer.SelectedIndex == 2) await _vm.OpenSpiceAsync(machine);
            else if (ConsoleViewer.SelectedIndex == 1) await _vm.OpenXterm(machine);
            else await _vm.OpenNoVnc(machine);
        }
        catch { await ShowDialogAsync("Console unavailable", "The console request failed. Refresh the server and try again."); }
    }
    private async void Spice_Click(object sender, RoutedEventArgs e)
    {
        if (_vm.SelectedMachine is not { IsRunning: true, IsLxc: false } machine) return;
        if (ConsoleViewer.SelectedIndex == 2) await ReloadConsoleAsync();
        else ConsoleViewer.SelectedIndex = 2;
    }
    private void AddServer_Tapped(object sender, TappedRoutedEventArgs e) => App.OpenLogin(AddConnection);
    private void SignOut_Tapped(object sender, TappedRoutedEventArgs e) => SignOut();
    private void AddConnection(IApiClient api) { if (_closed) api.Dispose(); else _vm.AddConnection(api); }
    private void SignOut() { App.OpenLogin(); Close(); }
}
