using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Services;
using Xunit;

namespace ProxmoxDesktop.Tests;

public class MachineQueryTests
{
    private static readonly MachineData[] Machines =
    [
        new() { Vmid = 101, Name = "Web", Type = "qemu", Status = "running", NodeName = "pve1", ServerName = "alpha", Tags = "prod; frontend", Cpu = .8, Mem = 50, MaxMem = 100, Uptime = 300 },
        new() { Vmid = 102, Name = "Database", Type = "lxc", Status = "stopped", NodeName = "pve2", ServerName = "beta", Tags = "prod; storage", Cpu = 0, Mem = 0, MaxMem = 0 },
        new() { Vmid = 103, Name = "Agent", Type = "lxc", Status = "paused", NodeName = "pve1", ServerName = "alpha", Cpu = .1, Mem = 80, MaxMem = 100, Uptime = 600 }
    ];

    [Theory]
    [InlineData(" WEB ", 101)]
    [InlineData("102", 102)]
    [InlineData("PVE2", 102)]
    [InlineData("BETA", 102)]
    [InlineData("FRONTEND", 101)]
    public void SearchMatchesNameIdNodeServerAndTags(string search, int id)
        => Assert.Equal(id, Assert.Single(MachineQuery.Apply(Machines, search, 0, 0, 0)).Vmid);

    [Fact]
    public void FiltersCombineAndPausedDoesNotCountAsStopped()
    {
        Assert.Equal(102, Assert.Single(MachineQuery.Apply(Machines, "prod", 2, 2, 0)).Vmid);
        Assert.Empty(MachineQuery.Apply(Machines, "", 1, 2, 0));
        Assert.Equal(101, Assert.Single(MachineQuery.Apply(Machines, "", 0, 1, 0)).Vmid);
    }

    [Theory]
    [InlineData(0, 103, 102, 101)]
    [InlineData(1, 101, 102, 103)]
    [InlineData(2, 101, 103, 102)]
    [InlineData(3, 103, 101, 102)]
    [InlineData(4, 103, 101, 102)]
    [InlineData(5, 103, 101, 102)]
    public void SortOrdersMatchDashboardOptions(int sort, int first, int second, int third)
        => Assert.Equal(new[] { first, second, third }, MachineQuery.Apply(Machines, "", 0, 0, sort).Select(m => m.Vmid));

    [Fact]
    public void ClearingFiltersRestoresAllMachinesWithoutMutatingInput()
    {
        Assert.Empty(MachineQuery.Apply(Machines, "no-match", 2, 1, 0));
        Assert.Equal(3, MachineQuery.Apply(Machines, "", 0, 0, 0).Count);
        Assert.Equal(101, Machines[0].Vmid);
    }
}
