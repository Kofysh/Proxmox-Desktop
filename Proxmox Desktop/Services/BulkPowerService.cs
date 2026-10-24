using ProxmoxDesktop.Api.Models;

namespace ProxmoxDesktop.Services;

public sealed record BulkPowerResult(MachineData Machine, string Outcome);

public static class BulkPowerService
{
    public static async Task<IReadOnlyList<BulkPowerResult>> ExecuteAsync(IEnumerable<MachineData> selected,
        string action, Func<MachineData, string, CancellationToken, Task<PowerResult>> submit,
        CancellationToken ct = default)
    {
        if (action is not ("start" or "shutdown" or "reboot" or "stop"))
            throw new ArgumentException("Unsupported power action.", nameof(action));
        var results = new List<BulkPowerResult>();
        foreach (var machine in selected.DistinctBy(m => (m.ServerName, m.NodeName, m.Type, m.Vmid)))
        {
            string outcome;
            if (ct.IsCancellationRequested) outcome = "Cancelled before submission";
            else if (machine.IsLocked) outcome = "Skipped: machine is locked";
            else if (action == "start" && machine.IsRunning || action != "start" && !machine.IsRunning)
                outcome = "Skipped: incompatible power state";
            else
            {
                try
                {
                    outcome = await submit(machine, action, ct) switch
                    {
                        PowerResult.Ok => "Submitted",
                        PowerResult.Forbidden => "Permission denied",
                        _ => "Request failed"
                    };
                }
                catch (OperationCanceledException) { outcome = "Interrupted: refresh to check state before retrying"; }
                catch { outcome = "Request failed: refresh to check state before retrying"; }
            }
            results.Add(new(machine, outcome));
        }
        return results;
    }
}
