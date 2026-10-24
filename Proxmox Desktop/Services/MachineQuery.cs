using ProxmoxDesktop.Api.Models;

namespace ProxmoxDesktop.Services;

/// <summary>Platform-independent filtering shared by the dashboard and regression tests.</summary>
public static class MachineQuery
{
    public static List<MachineData> Apply(IEnumerable<MachineData> source, string search,
        int typeIndex, int statusIndex, int sortIndex)
    {
        var q = search.Trim();
        if (typeIndex == 1) source = source.Where(m => !m.IsLxc);
        if (typeIndex == 2) source = source.Where(m => m.IsLxc);
        if (statusIndex == 1) source = source.Where(m => m.IsRunning);
        if (statusIndex == 2) source = source.Where(m => m.Status == "stopped");

        if (!string.IsNullOrEmpty(q))
            source = source.Where(m =>
                m.Name.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                m.Vmid.ToString().Contains(q) ||
                m.NodeName.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                m.ServerName.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                m.TagList.Any(t => t.Contains(q, StringComparison.OrdinalIgnoreCase)));

        return Sort(source, sortIndex).ToList();
    }

    private static IEnumerable<MachineData> Sort(IEnumerable<MachineData> src, int sortIndex) => sortIndex switch
    {
        1 => src.OrderBy(m => m.Vmid),
        2 => src.OrderByDescending(m => m.Cpu).ThenBy(m => m.Name),
        3 => src.OrderByDescending(m => m.MemPercent).ThenBy(m => m.Name),
        4 => src.OrderBy(m => m.Status).ThenBy(m => m.Name),
        5 => src.OrderByDescending(m => m.Uptime).ThenBy(m => m.Name),
        _ => src.OrderBy(m => m.Name, StringComparer.OrdinalIgnoreCase),
    };
}
