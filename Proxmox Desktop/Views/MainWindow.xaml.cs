using System.Windows;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Config;
using ProxmoxDesktop.Console;
using ProxmoxDesktop.ViewModels;
using Wpf.Ui.Controls;

namespace ProxmoxDesktop.Views;

public partial class MainWindow : UiWindow
{
    private readonly MainViewModel _vm;
    private readonly ConfigurationService _config = new();
    public MainWindow(ApiClient api)
    {
        InitializeComponent();
        _vm = new MainViewModel(api, _config.Config.RefreshIntervalSeconds, Dispatcher);
        DataContext = _vm;
        _vm.ConfirmPowerAction = (machine, action) => new FluentDialog(this, "Confirm power action",
            $"{action.ToUpperInvariant()} {machine.Name} (VMID {machine.Vmid}) on {machine.ServerName}?" +
            (action is "stop" or "reset" ? "\nThis may cause unsaved data to be lost." : ""),
            confirm: true, destructive: action is "stop" or "reset").ShowDialog() == true;
        _vm.OnLogout += Logout;
        _vm.OnOpenConsole += (machine, url) => new ConsoleWindow(machine, url).Show();
        _vm.OnOpenSpice += cfg => _ = SpiceLauncher.LaunchAsync(cfg);
        _vm.OnNotify += message => new FluentDialog(this, "Proxmox Desktop", message).ShowDialog();
        _vm.OnRequestAddServer += () => new LoginWindow(_vm.AddConnection).Show();
        Closed += (_, _) => _vm.Dispose();
        Loaded += async (_, _) => await _vm.RefreshAsync();
    }
    private void Logout() { _vm.Dispose(); new LoginWindow().Show(); Close(); }
    private void Section_Click(object sender, RoutedEventArgs e)
    {
        var section = (sender as Wpf.Ui.Controls.Button)?.Tag?.ToString() ?? "Overview";
        foreach (var button in new[] { NavOverview, NavVm, NavContainers, NavActivity })
            button.Appearance = Equals(button, sender) ? Wpf.Ui.Common.ControlAppearance.Primary : Wpf.Ui.Common.ControlAppearance.Transparent;
        SectionTitle.Text = section;
        _vm.TypeFilterIndex = section == "Virtual machines" ? 1 : section == "Containers" ? 2 : 0;
        _vm.IsActivityPanelOpen = section == "Activity log";
    }
    private void AddServer_Click(object sender, RoutedEventArgs e) => new LoginWindow(_vm.AddConnection).Show();
    private void Logout_Click(object sender, RoutedEventArgs e) => Logout();
}
