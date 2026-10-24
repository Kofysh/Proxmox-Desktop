using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace ProxmoxDesktop.Views;

public sealed partial class MainWindow
{
    private void CloseHistory()
    {
        _historyView?.Dispose();
        _historyView = null;
        HistoryHost.Content = null;
    }
    private void OpenHistory()
    {
        if (_historyView is not null || _vm.SelectedMachine is not { } machine) return;
        var connection = _vm.Connections.FirstOrDefault(c => c.Name == machine.ServerName);
        if (connection is null) return;
        _historyView = new HistoryView(connection.Api, machine);
        HistoryHost.Content = _historyView;
    }
    private void BulkMode_Click(object sender, RoutedEventArgs e)
    {
        var enabled = BulkMode.IsChecked == true;
        MachineList.SelectedItems.Clear();
        MachineList.SelectionMode = enabled ? ListViewSelectionMode.Multiple : ListViewSelectionMode.None;
        MachineList.IsItemClickEnabled = !enabled;
        BulkToolbar.Visibility = enabled ? Visibility.Visible : Visibility.Collapsed;
    }
    private void MachineList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    { if (BulkCount is not null) BulkCount.Text = $"{MachineList.SelectedItems.Count} selected"; }
    private void BulkCancel_Click(object sender, RoutedEventArgs e) => _vm.CancelBulk();
    private async void BulkSubmit_Click(object sender, RoutedEventArgs e)
    {
        var machines = MachineList.SelectedItems.OfType<Api.Models.MachineData>().ToArray();
        var action = (BulkAction.SelectedItem as ComboBoxItem)?.Tag?.ToString() ?? "start";
        if (machines.Length == 0) { await ShowDialogAsync("Select machines", "Select at least one machine first."); return; }
        BulkSubmit.IsEnabled = BulkMode.IsEnabled = BulkAction.IsEnabled = false;
        try
        {
            var results = await _vm.BulkActionAsync(machines, action);
            if (results.Count > 0) await ShowDialogAsync("Group action results", string.Join("\n", results.Select(r =>
                $"{r.Machine.Name} · {r.Machine.IdentityText}: {r.Outcome}")));
        }
        catch (Exception) { await ShowDialogAsync("Group action interrupted", "Refresh the inventory to check the state before retrying."); }
        finally { if (!_closed) BulkSubmit.IsEnabled = BulkMode.IsEnabled = BulkAction.IsEnabled = true; }
    }
}
