using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Services;


namespace ProxmoxDesktop.ViewModels;

public partial class MainViewModel : ObservableObject, IDisposable
{
    private readonly PeriodicTimer  _refreshTimer;
    private readonly PeriodicTimer  _ticketTimer;
    private readonly CancellationTokenSource _cts = new();
    private readonly SemaphoreSlim _refreshGate = new(1, 1);
    private bool _disposed;
    private Dictionary<string, string> _previousStatuses = [];

    /// <summary>One entry per connected Proxmox cluster.</summary>
    public ObservableCollection<ServerConnection> Connections { get; } = [];
    public ActivityLogService Activity { get; }
    [ObservableProperty] private bool isBulkRunning;
    private CancellationTokenSource? _bulkCancellation;
    private readonly IUiDispatcher? _dispatcher;

    [ObservableProperty] private ObservableCollection<MachineData> machines         = [];
    [ObservableProperty] private ObservableCollection<NodeGroup>   groupedMachines  = [];
    [ObservableProperty] private ObservableCollection<MachineData> filteredMachines = [];
    [ObservableProperty] private ObservableCollection<string>      nodeList         = [];
    [ObservableProperty] private int typeFilterIndex;
    [ObservableProperty] private int statusFilterIndex;
    [ObservableProperty] private string refreshSummary = "Not refreshed yet";
    [ObservableProperty] private bool    isLoading;
    [ObservableProperty] private bool    isEmpty;
    [ObservableProperty] private string  searchQuery      = string.Empty;
    [ObservableProperty] private string? statusMessage;
    [ObservableProperty] private bool    isGroupedByNode;
    [ObservableProperty] private bool    isListView;
    [ObservableProperty] private bool    isActivityPanelOpen;
    [ObservableProperty] private int     sortIndex;        // 0=Name 1=VMID 2=CPU 3=RAM 4=Status 5=Uptime
    [ObservableProperty] private string? selectedNode;
    [ObservableProperty] private string? selectedTag;
    [ObservableProperty] private ServerConnection? selectedConnection;
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsMachineOpen))]
    private MachineData? selectedMachine;
    public bool IsMachineOpen => SelectedMachine is not null;

    // Dashboard stats (cluster-wide, not affected by filters)
    [ObservableProperty] private int totalCount;
    [ObservableProperty] private int runningCount;
    [ObservableProperty] private int stoppedCount;
    [ObservableProperty] private int vmCount;
    [ObservableProperty] private int lxcCount;

    partial void OnTypeFilterIndexChanged(int value) => ApplyFilter();
    partial void OnStatusFilterIndexChanged(int value) => ApplyFilter();
    partial void OnSearchQueryChanged(string value)   => ApplyFilter();
    partial void OnIsGroupedByNodeChanged(bool value) => ApplyFilter();
    partial void OnIsListViewChanged(bool value)      => ApplyFilter();
    partial void OnSortIndexChanged(int value)        => ApplyFilter();
    partial void OnSelectedNodeChanged(string? value) => ApplyFilter();
    partial void OnSelectedTagChanged(string? value)  => ApplyFilter();
    partial void OnSelectedConnectionChanged(ServerConnection? value) { SelectedNode = null; ApplyFilter(); }

    public MainViewModel(ApiClient api, int refreshSeconds = 60, IUiDispatcher? dispatcher = null)
    {
        _dispatcher = dispatcher;
        Activity = new ActivityLogService(dispatcher);
        Connections.Add(new ServerConnection(api.Host, api));
        var seconds = refreshSeconds < 10 ? 10 : refreshSeconds;
        _refreshTimer = new PeriodicTimer(TimeSpan.FromSeconds(seconds));
        _ticketTimer  = new PeriodicTimer(TimeSpan.FromMinutes(90));
        _ = RunTimerAsync(_refreshTimer, RefreshAsync);
        _ = RunTimerAsync(_ticketTimer, RenewAllTicketsAsync);
    }

    private async Task RunTimerAsync(PeriodicTimer timer, Func<CancellationToken, Task> tick)
    {
        try
        {
            while (await timer.WaitForNextTickAsync(_cts.Token)) await tick(_cts.Token);
        }
        catch (OperationCanceledException) when (_cts.IsCancellationRequested) { }
    }

    private async Task RenewAllTicketsAsync(CancellationToken ct)
    {
        foreach (var c in await OnUiAsync(() => Connections.ToList()))
            try { await c.Api.RenewTicketAsync(ct); } catch { /* surfaced on next call */ }
    }

    [RelayCommand]
    public async Task RefreshAsync(CancellationToken ct = default)
    {
        if (_disposed || !await _refreshGate.WaitAsync(0, ct)) return;
        using var linked = CancellationTokenSource.CreateLinkedTokenSource(ct, _cts.Token);
        ct = linked.Token;
        RunOnUi(() => { IsLoading = true; StatusMessage = null; });
        try
        {
            var conns = await OnUiAsync(() => Connections.ToList());
            var previous = await OnUiAsync(() => Machines.ToList());
            var results = await Task.WhenAll(conns.Select(async c =>
            {
                try
                {
                    var ms = await c.Api.GetAllMachinesAsync(ct);
                    return (Connection: c, Machines: ms.Select(m => m with { ServerName = c.Name }).ToList(), Failed: false);
                }
                catch (OperationCanceledException) { throw; }
                catch (Exception ex)
                {
                    Activity.Error($"{c.Name}: refresh failed", ex.Message);
                    return (Connection: c, Machines: previous.Where(m => m.ServerName == c.Name).ToList(), Failed: true);
                }
            }));
            ct.ThrowIfCancellationRequested();
            RunOnUi(() =>
            {
                if (_disposed) return;
                // Ignore results from connections removed while requests were in flight.
                var active = results.Where(r => Connections.Contains(r.Connection)).ToList();
                var all = active.SelectMany(r => r.Machines).ToList();
                foreach (var m in active.Where(r => !r.Failed).SelectMany(r => r.Machines))
                {
                    var key = $"{m.ServerName}:{m.Type}:{m.Vmid}";
                    if (_previousStatuses.TryGetValue(key, out var prev) && prev != m.Status)
                    {
                        NotificationService.NotifyStateChange(m.Name, m.Vmid, prev, m.Status);
                        Activity.Info($"{m.Name}: {prev} → {m.Status}", $"{m.ServerName} · {m.NodeName} · VMID {m.Vmid}");
                    }
                }
                _previousStatuses = all.GroupBy(m => $"{m.ServerName}:{m.Type}:{m.Vmid}")
                    .ToDictionary(g => g.Key, g => g.First().Status);
                Machines = new ObservableCollection<MachineData>(all);
                if (SelectedMachine is { } selected)
                    SelectedMachine = all.FirstOrDefault(m => SameMachine(m, selected));
                foreach (var c in Connections) c.MachineCount = all.Count(m => m.ServerName == c.Name);
                TotalCount = all.Count;
                RunningCount = all.Count(m => m.IsRunning);
                StoppedCount = all.Count(m => m.Status == "stopped");
                VmCount = all.Count(m => !m.IsLxc);
                LxcCount = all.Count(m => m.IsLxc);
                var failed = active.Where(r => r.Failed).Select(r => r.Connection.Name).ToList();
                StatusMessage = failed.Count == 0 ? null : $"Refresh failed: {string.Join(", ", failed)}. Displayed data may be outdated.";
                RefreshSummary = failed.Count == 0 ? $"Updated {DateTime.Now:HH:mm:ss}" : "Refresh incomplete · some data may be outdated";
                ApplyFilter();
            });
        }
        catch (OperationCanceledException) { }
        catch (Exception ex) { RunOnUi(() => StatusMessage = $"Load error: {ex.Message}"); }
        finally
        {
            RunOnUi(() => IsLoading = false);
            _refreshGate.Release();
        }
    }

    [RelayCommand]
    public async Task PowerActionAsync(PowerActionArgs args)
    {
        if (_disposed || IsBulkRunning || args.Machine.IsLocked) return;
        if (args.Action is "stop" or "reset" or "shutdown" or "reboot"
            && (ConfirmPowerAction is null || !await ConfirmPowerAction(args.Machine, args.Action))) return;
        var api = ApiFor(args.Machine);
        if (api is null) return;

        try
        {
            var r = await api.PowerActionAsync(args.Machine, args.Action, args.Action == "suspend" && args.Extra, _cts.Token);
            switch (r)
            {
                case PowerResult.Forbidden:
                    StatusMessage = "Permission denied."; OnNotify?.Invoke(StatusMessage);
                    Activity.Warning($"{args.Action}: {args.Machine.Name} — permission denied"); break;
                case PowerResult.Error:
                    StatusMessage = "Power action failed."; OnNotify?.Invoke(StatusMessage);
                    Activity.Error($"{args.Action}: {args.Machine.Name} — failed"); break;
                default:
                    Activity.Success($"{args.Action} → {args.Machine.Name}", $"{args.Machine.ServerName} · {args.Machine.NodeName}"); break;
            }
            await Task.Delay(1500, _cts.Token);
            await RefreshAsync(_cts.Token);
        }
        catch (OperationCanceledException) when (_cts.IsCancellationRequested) { }
        catch (Exception ex)
        {
            StatusMessage = $"Power action failed: {ex.Message}";
            Activity.Error($"{args.Action}: {args.Machine.Name}", ex.Message);
            OnNotify?.Invoke(StatusMessage);
        }
    }

    public Func<IReadOnlyList<MachineData>, string, Task<bool>>? ConfirmBulkPowerAction { get; set; }

    public async Task<IReadOnlyList<BulkPowerResult>> BulkActionAsync(IEnumerable<MachineData> selected, string action)
    {
        if (_disposed || IsBulkRunning) return [];
        var machines = selected.DistinctBy(m => (m.ServerName, m.NodeName, m.Type, m.Vmid)).ToArray();
        if (machines.Length == 0) return [];
        IsBulkRunning = true;
        using var cancellation = CancellationTokenSource.CreateLinkedTokenSource(_cts.Token);
        _bulkCancellation = cancellation;
        try
        {
            if (ConfirmBulkPowerAction is null || !await ConfirmBulkPowerAction(machines, action)) return [];
            // Resolve the latest inventory after confirmation; removed machines must never receive a request.
            var current = machines.Select(m => Machines.FirstOrDefault(n => SameMachine(n, m)) ?? m with { Lock = "unavailable" }).ToArray();
            var results = await BulkPowerService.ExecuteAsync(current, action, async (machine, command, ct) =>
            {
                var api = ApiFor(machine);
                return api is null ? PowerResult.Error : await api.PowerActionAsync(machine, command, ct: ct);
            }, cancellation.Token);
            foreach (var result in results)
                Activity.Info($"{action}: {result.Machine.Name} — {result.Outcome}", result.Machine.IdentityText);
            await RefreshAsync();
            return results;
        }
        finally { _bulkCancellation = null; IsBulkRunning = false; }
    }

    public void CancelBulk() => _bulkCancellation?.Cancel();

    // Convenience per-machine commands (used by the list/DataGrid view)
    [RelayCommand] public Task Start(MachineData m)     => PowerActionAsync(new PowerActionArgs(m, "start"));
    [RelayCommand] public Task Shutdown(MachineData m)  => PowerActionAsync(new PowerActionArgs(m, "shutdown"));
    [RelayCommand] public Task Reboot(MachineData m)    => PowerActionAsync(new PowerActionArgs(m, "reboot"));
    [RelayCommand] public Task ForceStop(MachineData m) => PowerActionAsync(new PowerActionArgs(m, "stop"));
    [RelayCommand] public Task OpenNoVnc(MachineData m) => OpenConsoleAsync(new ConsoleArgs(m, "novnc"));
    [RelayCommand] public Task OpenXterm(MachineData m) => OpenConsoleAsync(new ConsoleArgs(m, "xtermjs"));

    [RelayCommand]
    public async Task OpenMachineAsync(MachineData machine)
    {
        if (_disposed) return;
        SelectedMachine = machine;
        if (machine.IsRunning) await OpenXterm(machine);
    }

    [RelayCommand] public void CloseMachine() => SelectedMachine = null;

    public static bool SameMachine(MachineData left, MachineData right) =>
        left.ServerName == right.ServerName && left.NodeName == right.NodeName &&
        left.Type == right.Type && left.Vmid == right.Vmid;

    [RelayCommand]
    public async Task OpenConsoleAsync(ConsoleArgs args)
    {
        var api = ApiFor(args.Machine);
        if (api is null) return;
        try
        {
            var session = await api.CreateConsoleSessionAsync(args.Machine, args.ConsoleType);
            if (!_disposed) OnOpenConsole?.Invoke(args.Machine, session);
        }
        catch (InvalidOperationException ex)
        {
            OnNotify?.Invoke(ex.Message);
            Activity.Warning($"Console failed: {args.Machine.Name}");
        }
    }

    [RelayCommand]
    public async Task OpenSpiceAsync(MachineData machine)
    {
        var api = ApiFor(machine);
        if (api is null) return;
        var cfg = await api.GetSpiceConfigAsync(machine, ct: _cts.Token);
        if (cfg is not null) OnOpenSpice?.Invoke(cfg);
        else OnNotify?.Invoke("SPICE is not available for this machine.");
    }

    [RelayCommand] public void Logout()            => OnLogout?.Invoke();
    [RelayCommand] public void ClearNodeFilter()   => SelectedNode       = null;
    [RelayCommand] public void ClearServerFilter() => SelectedConnection = null;
    [RelayCommand] public void ClearTagFilter()    => SelectedTag        = null;
    [RelayCommand] public void ClearSearch()       => SearchQuery        = string.Empty;
    [RelayCommand] public void FilterByTag(string tag)   => SelectedTag = tag;
    [RelayCommand] public void ToggleView()              => IsListView   = !IsListView;
    [RelayCommand] public void ToggleActivityPanel()     => IsActivityPanelOpen = !IsActivityPanelOpen;
    [RelayCommand] public void ClearActivity()           => Activity.Clear();
    [RelayCommand] public void AddServer()               => OnRequestAddServer?.Invoke();

    [RelayCommand]
    public async Task RemoveServer(ServerConnection? conn)
    {
        if (conn is null) return;
        if (Connections.Count <= 1) { OnNotify?.Invoke("At least one connection is required."); return; }
        Connections.Remove(conn);
        if (SelectedConnection == conn) SelectedConnection = null;
        Activity.Info($"Disconnected from {conn.Name}");
        try { conn.Api.Dispose(); } catch { }
        await RefreshAsync();
    }

    /// <summary>Adds an already-authenticated client as an additional cluster.</summary>
    public void AddConnection(IApiClient api)
    {
        var client = (ApiClient)api;
        if (Connections.Any(c => c.Name.Equals(client.Host, StringComparison.OrdinalIgnoreCase)))
        {
            OnNotify?.Invoke($"Already connected to {client.Host}.");
            try { client.Dispose(); } catch { }
            return;
        }
        Connections.Add(new ServerConnection(client.Host, client));
        Activity.Success($"Connected to {client.Host}");
        _ = RefreshAsync();
    }

    private ApiClient? ApiFor(MachineData m)
        => Connections.FirstOrDefault(c => c.Name == m.ServerName)?.Api;

    [RelayCommand]
    public void ResetFilters()
    {
        SearchQuery = string.Empty;
        SelectedConnection = null;
        SelectedNode = null;
        SelectedTag = null;
        TypeFilterIndex = 0;
        StatusFilterIndex = 0;
        SortIndex = 0;
    }

    private void ApplyFilter()
    {
        var source = Machines.AsEnumerable();

        if (SelectedConnection is not null)
            source = source.Where(m => m.ServerName == SelectedConnection.Name);

        // Node list reflects the currently selected server (or all servers).
        var nodes = source.Select(m => m.NodeName).Distinct().OrderBy(n => n).ToList();

        if (!string.IsNullOrEmpty(SelectedNode))
            source = source.Where(m => m.NodeName == SelectedNode);

        if (!string.IsNullOrEmpty(SelectedTag))
            source = source.Where(m => m.TagList.Contains(SelectedTag));

        var filtered = MachineQuery.Apply(source, SearchQuery, TypeFilterIndex, StatusFilterIndex, SortIndex);

        RunOnUi(() =>
        {
            FilteredMachines = new ObservableCollection<MachineData>(filtered);
            GroupedMachines  = new ObservableCollection<NodeGroup>(
                filtered.GroupBy(m => m.NodeName)
                        .OrderBy(g => g.Key)
                        .Select(g => new NodeGroup(g.Key, new ObservableCollection<MachineData>(g))));

            if (!nodes.SequenceEqual(NodeList))
            {
                NodeList.Clear();
                foreach (var n in nodes) NodeList.Add(n);
            }
            IsEmpty = filtered.Count == 0;
        });
    }

    private void RunOnUi(Action action)
    {
        if (_dispatcher is null || _dispatcher.HasThreadAccess) action();
        else _dispatcher.Enqueue(action);
    }

    private Task<T> OnUiAsync<T>(Func<T> action)
        => _dispatcher is null || _dispatcher.HasThreadAccess
            ? Task.FromResult(action()) : _dispatcher.InvokeAsync(action);

    public Func<MachineData, string, Task<bool>>? ConfirmPowerAction { get; set; }
    public event Action<MachineData, ConsoleSession>? OnOpenConsole;
    public event Action<SpiceObject>? OnOpenSpice;
    public event Action?                      OnLogout;
    public event Action?                      OnRequestAddServer;
    public event Action<string>?              OnNotify;

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _cts.Cancel();
        _refreshTimer.Dispose();
        _ticketTimer.Dispose();
        foreach (var c in Connections) { try { c.Api.Dispose(); } catch { } }
    }
}

public record PowerActionArgs(MachineData Machine, string Action, bool Extra = false);
public record ConsoleArgs(MachineData Machine, string ConsoleType);

/// <summary>An authenticated connection to a single Proxmox cluster.</summary>
public sealed partial class ServerConnection : ObservableObject
{
    public string    Name { get; }
    public ApiClient Api  { get; }
    [ObservableProperty] private int machineCount;

    public ServerConnection(string name, ApiClient api) { Name = name; Api = api; }
}

public sealed class NodeGroup(string nodeName, ObservableCollection<MachineData> machines)
{
    public string NodeName   { get; } = nodeName;
    public ObservableCollection<MachineData> Machines { get; } = machines;
    public int    Count        => Machines.Count;
    public int    RunningCount => Machines.Count(m => m.IsRunning);
    public string Summary      => $"{RunningCount}/{Count} running";
}
