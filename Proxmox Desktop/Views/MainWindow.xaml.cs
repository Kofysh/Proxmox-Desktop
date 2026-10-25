using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Config;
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
    private HistoryView? _historyView;
    private AdministrationView? _administrationView;
    private FullAdministrationView? _fullAdministrationView;

    public MainWindow(ApiClient api)
    {
        // Initialize fields before XAML selection events can run.
        _vm = new MainViewModel(api, new ConfigurationService().Config.RefreshIntervalSeconds, new UiDispatcher(DispatcherQueue));
        InitializeComponent();
        Root.DataContext = _vm;
        WindowChrome.Apply(this, TitleBarDragRegion, 1400, 900);
        _vm.ConfirmBulkPowerAction = (machines, action) => ShowDialogAsync("Confirm group action",
            $"{action.ToUpperInvariant()} on {machines.Count} selected machine(s)?\n\n" +
            string.Join("\n", machines.Select(m => $"{m.Name} · {m.ServerName} · {m.NodeName} · {(m.IsLxc ? "LXC" : "VM")} {m.Vmid}")) +
            (action == "stop" ? "\n\nUnsaved data may be lost." : ""), true);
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
        _vm.PropertyChanged += (_, args) =>
        {
            if (args.PropertyName == nameof(MainViewModel.SelectedMachine)) UpdateMachineDetails();
        };
        Closed += (_, _) => { _closed = true; CloseConsole(); CloseHistory(); _administrationView?.Dispose(); _fullAdministrationView?.Dispose(); _vm.Dispose(); };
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

    private void Workspace_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (SearchLayout is null || MachineCounts is null) return;
        var narrow = e.NewSize.Width < 760;
        SearchLayout.ColumnDefinitions[1].Width = narrow ? new GridLength(0) : GridLength.Auto;
        SearchLayout.RowDefinitions[1].Height = narrow ? GridLength.Auto : new GridLength(0);
        Grid.SetColumn(MachineCounts, narrow ? 0 : 1);
        Grid.SetRow(MachineCounts, narrow ? 1 : 0);
    }

    private async Task<ContentDialogResult> ShowAdministrationDialogAsync(ContentDialog dialog)
    {
        await _dialogGate.WaitAsync();
        try
        {
            if (_closed || Root.XamlRoot is null) return ContentDialogResult.None;
            dialog.XamlRoot = Root.XamlRoot;
            dialog.RequestedTheme = ElementTheme.Dark;
            return await dialog.ShowAsync();
        }
        finally { _dialogGate.Release(); }
    }

    private void Navigation_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (_vm is null || SectionTitle is null || args.SelectedItem is not NavigationViewItem item) return;
        var section = item.Tag?.ToString() ?? "Overview";
        _vm.CloseMachine();
        _administrationView?.Dispose();
        _administrationView = null;
        _fullAdministrationView?.Dispose();
        _fullAdministrationView = null;
        AdministrationHost.Content = null;
        if (section == "FullAdministration")
        {
            MachineWorkspace.Visibility = Visibility.Collapsed;
            AdministrationHost.Visibility = Visibility.Visible;
            _fullAdministrationView = new FullAdministrationView();
            _fullAdministrationView.Configure(_vm.Connections);
            AdministrationHost.Content = _fullAdministrationView;
            return;
        }
        if (Enum.TryParse<AdminSection>(section, out var admin))
        {
            MachineWorkspace.Visibility = Visibility.Collapsed;
            AdministrationHost.Visibility = Visibility.Visible;
            _administrationView = new AdministrationView();
            _administrationView.Configure(_vm.Connections, admin, () => _vm.Machines.ToArray(), ShowAdministrationDialogAsync, _vm.Activity);
            AdministrationHost.Content = _administrationView;
            return;
        }
        MachineWorkspace.Visibility = Visibility.Visible;
        AdministrationHost.Visibility = Visibility.Collapsed;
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
        if (BulkMode.IsChecked == true)
        {
            if (MachineList.SelectedItems.Contains(machine)) MachineList.SelectedItems.Remove(machine);
            else MachineList.SelectedItems.Add(machine);
            return;
        }
        if (_vm.SelectedMachine is { } selected && MainViewModel.SameMachine(machine, selected) && _consoleView is not null) return;
        _vm.CloseMachine();
        MachineNavigation.SelectedItem = MachineConsoleTab;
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
        if (machine is null || _displayedMachine is null || !MainViewModel.SameMachine(machine, _displayedMachine)) CloseHistory();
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
        if (details) OpenHistory();
    }
    private async void ReconnectConsole_Click(object sender, RoutedEventArgs e) => await ReloadConsoleAsync();
    private async Task ReloadConsoleAsync()
    {
        if (_vm.SelectedMachine is not { IsRunning: true } machine) return;
        CloseConsole();
        try
        {
            await _vm.OpenXterm(machine);
        }
        catch { await ShowDialogAsync("Console unavailable", "The console request failed. Refresh the server and try again."); }
    }
    private void AddServer_Tapped(object sender, TappedRoutedEventArgs e) => App.OpenLogin(AddConnection);
    private void SignOut_Tapped(object sender, TappedRoutedEventArgs e) => SignOut();
    private void AddConnection(IApiClient api) { if (_closed) api.Dispose(); else _vm.AddConnection(api); }
    private async void SignOut()
    {
        var config = new ConfigurationService();
        config.Config.RememberMe = false;
        config.Config.ProtectedCredential = null;
        if (!config.Save())
        {
            await ShowDialogAsync("Saved credentials could not be removed", "Your session will close. Windows could not update the application settings; remove the saved credentials before using Remember me again.");
            Close();
            return;
        }
        App.OpenLogin();
        Close();
    }
}
