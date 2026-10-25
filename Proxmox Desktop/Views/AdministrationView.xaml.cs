using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Services;
using ProxmoxDesktop.ViewModels;

namespace ProxmoxDesktop.Views;

public sealed partial class AdministrationView : UserControl, IDisposable
{
    private AdminSection _section;
    private Func<IReadOnlyList<MachineData>> _machines = () => [];
    private Func<ContentDialog, Task<ContentDialogResult>>? _dialog;
    private ActivityLogService? _activity;
    private CancellationTokenSource? _request;
    private readonly CancellationTokenSource _lifetime = new();
    private bool _clusterExists;
    private bool _ready, _changing, _busy, _disposed;
    private string? _loadedServer;
    private ApiClient? Api => (ServerPicker.SelectedItem as ServerConnection)?.Api;
    private string Node => NodePicker.SelectedItem?.ToString() ?? "";
    private string Storage => StoragePicker.SelectedItem?.ToString() ?? "";
    private ResourceRow? Selected => Resources.SelectedItem as ResourceRow;

    public AdministrationView()
    {
        InitializeComponent();
        SizeChanged += (_, e) =>
        {
            var narrow = e.NewSize.Width < 760;
            ResourceLayout.ColumnDefinitions[0].Width = new GridLength(narrow ? 1 : 3, GridUnitType.Star);
            ResourceLayout.ColumnDefinitions[1].Width = new GridLength(narrow ? 0 : 2, GridUnitType.Star);
            ResourceLayout.RowDefinitions[1].Height = narrow ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
            Grid.SetRow(DetailsPane, narrow ? 1 : 0);
            Grid.SetColumn(DetailsPane, narrow ? 0 : 1);
        };
    }
    public void Configure(IEnumerable<ServerConnection> connections, AdminSection section,
        Func<IReadOnlyList<MachineData>> machines, Func<ContentDialog, Task<ContentDialogResult>> dialog, ActivityLogService activity)
    {
        _section = section; _machines = machines; _dialog = dialog; _activity = activity;
        _changing = true;
        ServerPicker.ItemsSource = connections;
        ServerPicker.SelectedIndex = 0;
        SectionPicker.SelectedIndex = 0;
        _changing = false; _ready = true;
        UpdatePage();
        Loaded += async (_, _) => await ReloadAsync();
    }
    private void UpdatePage()
    {
        Heading.Text = _section switch { AdminSection.HighAvailability => "High availability", AdminSection.BackupJobs => "Backup schedules", _ => _section.ToString() };
        Description.Text = _section switch
        {
            AdminSection.Cluster => "Cluster membership, online nodes and quorum. Create a cluster or join an existing one from this server.",
            AdminSection.Pools => "Organize infrastructure with resource pools.",
            AdminSection.HighAvailability => "Manage HA resources and their requested state. Check Tasks for execution results.",
            AdminSection.Replication => "Manage local storage replication jobs between cluster nodes.",
            AdminSection.BackupJobs => "Manage scheduled cluster backup jobs.",
            AdminSection.Firewall => "Manage ordered datacenter firewall rules. New rules are disabled by default; review before enabling.",
            AdminSection.Nodes => "Cluster nodes, health and current resource usage.",
            AdminSection.Storage => "Storage configuration and usage on the selected node. Add directory storage or edit existing storage settings.",
            AdminSection.Network => "Manage Linux bridges. Changes are staged until you explicitly apply them. Other interface types are available for inspection.",
            AdminSection.Backups => "Browse backups and start a backup for a machine on the selected node. Follow its progress in Tasks.",
            AdminSection.Users => "Manage Proxmox users. PAM accounts must already exist on the host.",
            AdminSection.Groups => "Manage user groups and their descriptions.",
            AdminSection.Roles => "Manage custom roles and their privileges. Built-in roles are protected by Proxmox.",
            AdminSection.Permissions => "Assign and revoke user or group permissions at a Proxmox path.",
            _ => "Recent node tasks and their actual execution status. Select a task for its log."
        };
        NodePicker.Visibility = AdministrationService.NeedsNode(_section) ? Visibility.Visible : Visibility.Collapsed;
        StoragePicker.Visibility = _section == AdminSection.Backups ? Visibility.Visible : Visibility.Collapsed;
        SectionPicker.Visibility = _section is AdminSection.Users or AdminSection.Groups or AdminSection.Roles or AdminSection.Permissions ? Visibility.Visible : Visibility.Collapsed;
        var readOnly = _section is AdminSection.Nodes or AdminSection.Tasks;
        JoinButton.Visibility = _section == AdminSection.Cluster ? Visibility.Visible : Visibility.Collapsed;
        CreateButton.Visibility = DeleteButton.Visibility = readOnly ? Visibility.Collapsed : Visibility.Visible;
        CreateButton.Content = _section switch { AdminSection.Cluster => "Create cluster", AdminSection.Storage => "Add directory", AdminSection.Network => "Add bridge", AdminSection.Backups => "Back up machine", AdminSection.Permissions => "Add permission", _ => "Add" };
        if (_section == AdminSection.Cluster) DeleteButton.Visibility = Visibility.Collapsed;
        EditButton.Visibility = readOnly || _section == AdminSection.Cluster || _section is AdminSection.Backups or AdminSection.Permissions ? Visibility.Collapsed : Visibility.Visible;
        ApplyButton.Visibility = RevertButton.Visibility = _section == AdminSection.Network ? Visibility.Visible : Visibility.Collapsed;
        TasksButton.Visibility = AdministrationService.NeedsNode(_section) && _section != AdminSection.Tasks ? Visibility.Visible : Visibility.Collapsed;
        UpdateButtons();
    }
    private void UpdateButtons()
    {
        var ready = !_busy && Loading.Visibility != Visibility.Visible && Api is not null;
        CreateButton.IsEnabled = ready && (!AdministrationService.NeedsNode(_section) || Node.Length > 0) && (_section != AdminSection.Backups || Storage.Length > 0);
        if (_section == AdminSection.Cluster) CreateButton.IsEnabled &= !_clusterExists;
        JoinButton.IsEnabled = ready && !_clusterExists;
        EditButton.IsEnabled = DeleteButton.IsEnabled = ready && Selected is not null && (_section != AdminSection.Network || Selected.Get("type") == "bridge");
        ApplyButton.IsEnabled = RevertButton.IsEnabled = ready && Node.Length > 0;
        ServerPicker.IsEnabled = NodePicker.IsEnabled = StoragePicker.IsEnabled = SectionPicker.IsEnabled = !_busy;
    }
    private async void Refresh_Click(object sender, RoutedEventArgs e) { if (!_busy) await ReloadAsync(); }
    private async void Scope_SelectionChanged(object sender, SelectionChangedEventArgs e) { if (_ready && !_changing && !_busy) await ReloadAsync(); }
    private async void Section_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_ready || _changing || _busy || (SectionPicker.SelectedItem as ComboBoxItem)?.Tag is not string tag || !Enum.TryParse<AdminSection>(tag, out var section)) return;
        _section = section; UpdatePage(); await ReloadAsync();
    }
    private async Task ReloadAsync()
    {
        if (!_ready || _disposed || Api is not { } api) return;
        _request?.Cancel();
        using var request = CancellationTokenSource.CreateLinkedTokenSource(_lifetime.Token);
        _request = request;
        Loading.Visibility = Visibility.Visible; Notice.IsOpen = false;
        Resources.ItemsSource = null; Details.Text = "Select a resource to see its details."; CountLabel.Text = "Loading…"; UpdateButtons();
        var section = _section;
        try
        {
            if (AdministrationService.NeedsNode(section))
            {
                var nodes = await api.GetNodesAsync(request.Token);
                if (request.IsCancellationRequested || _disposed) return;
                var selectedNode = _loadedServer == api.Host ? Node : "";
                _changing = true;
                NodePicker.ItemsSource = nodes.Select(n => n.Node).Order().ToArray();
                NodePicker.SelectedItem = nodes.Any(n => n.Node == selectedNode) ? selectedNode : nodes.FirstOrDefault()?.Node;
                _changing = false;
                _loadedServer = api.Host;
                if (Node.Length == 0) { CountLabel.Text = "No accessible nodes."; return; }
            }
            var node = Node;
            if (section == AdminSection.Backups)
            {
                var stores = await api.GetResourceListAsync($"nodes/{ApiClient.Segment(node)}/storage?content=backup", request.Token);
                if (request.IsCancellationRequested || _disposed) return;
                var previous = Storage;
                var names = stores.Where(s => ResourceRow.Text(s, "active") != "0" && ResourceRow.Text(s, "enabled") != "0")
                    .Select(s => ResourceRow.Text(s, "storage")).Where(s => s.Length > 0).Order().ToArray();
                _changing = true; StoragePicker.ItemsSource = names; StoragePicker.SelectedItem = names.Contains(previous) ? previous : names.FirstOrDefault(); _changing = false;
                if (Storage.Length == 0) { CountLabel.Text = "No accessible backup storage on this node."; return; }
            }
            var data = await api.GetResourceListAsync(AdministrationService.Path(section, node, Storage), request.Token);
            if (section == AdminSection.Storage)
            {
                var usage = await api.GetResourceListAsync($"nodes/{ApiClient.Segment(node)}/storage", request.Token);
                foreach (var row in data)
                {
                    var match = usage.FirstOrDefault(u => ResourceRow.Text(u, "storage") == ResourceRow.Text(row, "storage"));
                    if (match is not null) foreach (var key in new[] { "used", "total", "active" }) if (match.TryGetValue(key, out var value)) row[key] = value;
                }
            }
            if (request.IsCancellationRequested || _disposed) return;
            if (section == AdminSection.Cluster) _clusterExists = data.Any(r => ResourceRow.Text(r, "type") == "cluster");
            var rows = data.Select(row => AdministrationService.Row(section, row)).ToArray();
            Resources.ItemsSource = rows;
            CountLabel.Text = rows.Length == 0 ? "No resources visible to your account." : $"{rows.Length} resource(s) · Updated {DateTime.Now:HH:mm:ss}";
        }
        catch (OperationCanceledException) { }
        catch (Exception ex) { if (!request.IsCancellationRequested && !_disposed) { Error(ex.Message); CountLabel.Text = "Unable to load resources."; } }
        finally { if (ReferenceEquals(_request, request)) { _request = null; if (!_disposed) { Loading.Visibility = Visibility.Collapsed; UpdateButtons(); } } }
    }
    private async void Resources_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (Details is null) return;
        UpdateButtons();
        Details.Text = Selected?.Details ?? "Select a resource to see its details.";
        if (_section != AdminSection.Tasks || Selected is not { } row || Api is not { } api) return;
        try
        {
            var path = $"nodes/{ApiClient.Segment(Node)}/tasks/{ApiClient.Segment(row.Get("upid"))}";
            var status = await api.GetResourceAsync(path + "/status", _lifetime.Token);
            var log = await api.GetResourceListAsync(path + "/log?limit=200", _lifetime.Token);
            if (_disposed || Selected != row) return;
            Details.Text = row.Details + $"\n\nState: {ResourceRow.Text(status, "status")}\nExit status: {ResourceRow.Text(status, "exitstatus")}\n\n" + string.Join("\n", log.Select(l => ResourceRow.Text(l, "t")));
        }
        catch (OperationCanceledException) { }
        catch (Exception ex) { if (!_disposed && Selected == row) Details.Text = row.Details + "\n\n" + ex.Message; }
    }
    private void Error(string message) { Notice.Severity = InfoBarSeverity.Error; Notice.Message = message; Notice.IsOpen = true; }
    private async void Join_Click(object sender, RoutedEventArgs e)
    {
        if (_busy || _disposed || _clusterExists || Api is not { } api || _dialog is null) return;
        _busy = true; UpdateButtons();
        try
        {
            var result = await FormAsync("Join cluster",
                [new("hostname", "Existing cluster host", Required: true), new("password", "Root password on cluster host", Required: true, Secret: true),
                 new("fingerprint", "Cluster host certificate fingerprint", Required: true), new("link0", "Local cluster network address (optional)")],
                input => {
                    foreach (var key in new[] { "hostname", "password", "fingerprint" })
                        if (string.IsNullOrWhiteSpace(input.GetValueOrDefault(key))) throw new ArgumentException($"{key} is required.");
                    return new(System.Net.Http.HttpMethod.Post, "cluster/config/join", new(input));
                });
            if (result is null || _disposed) return;
            var confirm = new ContentDialog { Title = "Join this server to the cluster?",
                Content = new TextBlock { Text = $"Server: {api.Host}\nCluster host: {result["hostname"]}\nThe local cluster configuration will be replaced. This node must not contain guests. Joining can interrupt the connection; reconnect afterward.", TextWrapping = TextWrapping.Wrap },
                PrimaryButtonText = "Join cluster", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Close };
            if (await _dialog(confirm) != ContentDialogResult.Primary || _disposed) return;
            if (string.IsNullOrWhiteSpace(result["link0"])) result.Remove("link0");
            await api.ChangeResourceAsync(System.Net.Http.HttpMethod.Post, "cluster/config/join", result, _lifetime.Token);
            result.Clear();
            await ReloadAsync();
            Notice.Severity = InfoBarSeverity.Informational; Notice.Message = "Join request accepted. Reconnect if the cluster certificate changed, then verify membership and Tasks."; Notice.IsOpen = true;
        }
        catch (OperationCanceledException) { }
        catch (Exception ex) { if (!_disposed) Error("Join result could not be confirmed. Refresh cluster membership before retrying. " + ex.Message); }
        finally { _busy = false; if (!_disposed) UpdateButtons(); }
    }

    private async void Create_Click(object sender, RoutedEventArgs e) => await ChangeAsync("create");
    private async void Edit_Click(object sender, RoutedEventArgs e) => await ChangeAsync("edit");
    private async void Delete_Click(object sender, RoutedEventArgs e) => await ChangeAsync("delete");
    private async void Apply_Click(object sender, RoutedEventArgs e) => await ChangeAsync("apply");
    private async void Revert_Click(object sender, RoutedEventArgs e) => await ChangeAsync("revert");
    private async void Tasks_Click(object sender, RoutedEventArgs e) { if (_busy) return; _section = AdminSection.Tasks; UpdatePage(); await ReloadAsync(); }

    private async Task ChangeAsync(string operation)
    {
        if (_busy || _disposed || Api is not { } api || _dialog is null) return;
        var section = _section; var row = Selected; var node = Node; var storage = Storage;
        _busy = true; UpdateButtons();
        try
        {
            var fields = new Dictionary<string, string>();
            if (operation is "create" or "edit")
            {
                var machineIds = _machines().Where(m => m.ServerName == api.Host && m.NodeName == node && !m.IsLocked).Select(m => m.Vmid.ToString()).Distinct().Order().ToArray();
                if (section == AdminSection.Backups && machineIds.Length == 0) throw new InvalidOperationException("No available machine on this node. Refresh the overview first.");
                IReadOnlyList<string>? roles = null;
                if (section == AdminSection.Permissions) roles = (await api.GetResourceListAsync("access/roles", _lifetime.Token)).Select(r => ResourceRow.Text(r, "roleid")).Order().ToArray();
                var result = await FormAsync(operation == "create" ? CreateButton.Content.ToString()! : $"Edit {row?.Title}", AdministrationService.Fields(section, operation == "edit" ? row : null, machineIds, roles),
                    input => AdministrationService.Prepare(section, operation, node, storage, row, input));
                if (result is null) return;
                fields = result;
            }
            else
            {
                var message = operation switch
                {
                    "apply" => $"Apply ALL pending network changes on {node}? This can interrupt access to the host and its guests. Ensure you have another way to reach this node.",
                    "revert" => $"Discard ALL pending network changes on {node}?",
                    _ when section == AdminSection.Storage => $"Remove storage configuration {row?.Title}? Existing disk data is retained, but guests and backup jobs using this storage can be affected.",
                    _ when section == AdminSection.Backups => $"Permanently delete backup {row?.Title}? This cannot be undone.",
                    _ when section == AdminSection.Network => $"Stage removal of bridge {row?.Title}? Guests attached to it will lose connectivity after changes are applied.",
                    _ => $"Remove {row?.Title}? Existing access may be affected."
                };
                var confirm = new ContentDialog { Title = "Confirm change", Content = new TextBlock { Text = $"Server: {api.Host}\n{message}", TextWrapping = TextWrapping.Wrap }, PrimaryButtonText = "Confirm", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Close };
                if (await _dialog(confirm) != ContentDialogResult.Primary || _disposed) return;
            }
            if (section is AdminSection.Cluster or AdminSection.Firewall or AdminSection.HighAvailability && operation is "create" or "edit")
            {
                var confirm = new ContentDialog { Title = "Confirm infrastructure change",
                    Content = new TextBlock { Text = $"Server: {api.Host}\n{section}: {operation}\n" + string.Join("\n", fields.Where(p => p.Key != "password").Select(p => $"{p.Key}: {p.Value}")),
                        TextWrapping = TextWrapping.Wrap }, PrimaryButtonText = "Confirm", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Close };
                if (await _dialog(confirm) != ContentDialogResult.Primary || _disposed) return;
            }
            var change = AdministrationService.Prepare(section, operation, node, storage, row, fields);
            var data = await api.ChangeResourceAsync(change.Method, change.Path, change.Values, _lifetime.Token);
            if (_disposed) return;
            var task = data.ValueKind == JsonValueKind.String && data.GetString()?.StartsWith("UPID:") == true ? data.GetString() : null;
            _activity?.Info($"{section}: {operation} accepted", $"{api.Host} · {row?.Title ?? node}");
            await ReloadAsync();
            if (_disposed) return;
            Notice.Severity = InfoBarSeverity.Success;
            Notice.Message = task is not null ? $"Task submitted: {task}. Open Tasks to check its execution status."
                : section == AdminSection.Network && operation == "revert" ? "Pending network changes discarded."
                : section == AdminSection.Network && operation != "apply" ? "Change staged. Review the interfaces before applying pending changes."
                : "Change saved.";
            Notice.IsOpen = true;
        }
        catch (OperationCanceledException) { }
        catch (Exception ex) { if (!_disposed) { Error(ex.Message); _activity?.Error($"{section}: change failed", api.Host); } }
        finally { _busy = false; if (!_disposed) UpdateButtons(); }
    }

    private async Task<Dictionary<string, string>?> FormAsync(string title, IReadOnlyList<AdminField> fields, Func<IReadOnlyDictionary<string, string>, ApiChange> validate)
    {
        var panel = new StackPanel { Spacing = 12, HorizontalAlignment = HorizontalAlignment.Stretch };
        var errors = new InfoBar { Severity = InfoBarSeverity.Error, IsClosable = false };
        panel.Children.Add(errors);
        var controls = new Dictionary<string, Control>();
        foreach (var field in fields)
        {
            Control control;
            if (field.Secret) control = new PasswordBox { Header = field.Label };
            else if (field.Toggle) control = new CheckBox { Content = field.Label, IsChecked = field.Value is "1" or "True" or "true" };
            else if (field.Choices is not null) control = new ComboBox { Header = field.Label, ItemsSource = field.Choices, SelectedItem = field.Choices.Contains(field.Value) ? field.Value : field.Choices.FirstOrDefault(), HorizontalAlignment = HorizontalAlignment.Stretch };
            else control = new TextBox { Header = field.Label + (field.Required ? " *" : ""), Text = field.Value };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(control, "AdminField-" + field.Key);
            controls[field.Key] = control; panel.Children.Add(control);
        }
        Dictionary<string, string> Read() => controls.ToDictionary(p => p.Key, p => p.Value switch
        {
            PasswordBox password => password.Password, TextBox text => text.Text.Trim(), CheckBox check => check.IsChecked == true ? "1" : "0", ComboBox combo => combo.SelectedItem?.ToString() ?? "", _ => ""
        });
        var dialog = new ContentDialog { Title = title, Content = new ScrollViewer { Content = panel, MaxHeight = 430, VerticalScrollBarVisibility = ScrollBarVisibility.Auto }, PrimaryButtonText = "Save", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Close };
        dialog.PrimaryButtonClick += (_, args) =>
        {
            try { validate(Read()); }
            catch (ArgumentException ex) { args.Cancel = true; errors.Message = ex.Message; errors.IsOpen = true; }
        };
        try { return await _dialog!(dialog) == ContentDialogResult.Primary && !_disposed ? Read() : null; }
        finally { foreach (var box in controls.Values.OfType<PasswordBox>()) box.Password = ""; }
    }
    public void Dispose() { if (_disposed) return; _disposed = true; _lifetime.Cancel(); _request?.Cancel(); }
}
