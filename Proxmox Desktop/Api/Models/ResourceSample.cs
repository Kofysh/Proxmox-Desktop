using System.Text.Json;

namespace ProxmoxDesktop.Api.Models;

public sealed record ResourceSample(DateTimeOffset Time, double? CpuPercent, double? MemoryPercent, double? NetworkIn, double? NetworkOut)
{
    public static IReadOnlyList<ResourceSample> Parse(IEnumerable<Dictionary<string, JsonElement>> rows)
    {
        static double? Number(Dictionary<string, JsonElement> row, string key) =>
            row.TryGetValue(key, out var value) && value.ValueKind == JsonValueKind.Number && value.TryGetDouble(out var n) && double.IsFinite(n) && n >= 0 ? n : null;
        var result = new List<ResourceSample>();
        foreach (var row in rows)
        {
            var time = Number(row, "time");
            if (time is null || time > 253402300799) continue;
            var cpu = Number(row, "cpu");
            var mem = Number(row, "mem");
            var max = Number(row, "maxmem");
            result.Add(new(DateTimeOffset.FromUnixTimeSeconds((long)time.Value),
                cpu is null ? null : Math.Clamp(cpu.Value * 100, 0, 100),
                mem is null || max is null or <= 0 ? null : Math.Clamp(mem.Value / max.Value * 100, 0, 100),
                Number(row, "netin"), Number(row, "netout")));
        }
        return result.GroupBy(p => p.Time).Select(g => g.Last()).OrderBy(p => p.Time).ToArray();
    }
}
