using System.Net;
using System.Net.Http;
using System.Text.Json;
using ProxmoxDesktop.Api.Models;

namespace ProxmoxDesktop.Api;

public sealed partial class ApiClient
{
    public ConsoleSession CreateAdministrationSession()
    {
        EnsureAuthenticated();
        // API tokens cannot become a browser ticket. In that case the official
        // interface displays its normal login form in an isolated private profile.
        return new ConsoleSession(new Uri(_http.BaseAddress!, "/"), _ticket?.Ticket ?? "", _skipSslVerification);
    }

    public static string Segment(string value) => Uri.EscapeDataString(value);

    public async Task<Dictionary<string, JsonElement>> GetResourceAsync(string path, CancellationToken ct = default)
    {
        var body = await GetAsync(path, ct);
        if (body == Sentinel403) throw new UnauthorizedAccessException("Permission denied. Your account cannot read this resource.");
        using var document = JsonDocument.Parse(body);
        if (!document.RootElement.TryGetProperty("data", out var data) || data.ValueKind != JsonValueKind.Object)
            throw new InvalidOperationException("The server returned an invalid resource.");
        return data.EnumerateObject().ToDictionary(p => p.Name, p => p.Value.Clone());
    }

    // Mutations are deliberately sent once. Retrying a timed-out POST can duplicate a job.
    public async Task<JsonElement> ChangeResourceAsync(HttpMethod method, string path,
        IReadOnlyDictionary<string, string>? values = null, CancellationToken ct = default)
    {
        EnsureAuthenticated();
        if (method != HttpMethod.Post && method != HttpMethod.Put && method != HttpMethod.Delete)
            throw new ArgumentException("Unsupported change method.", nameof(method));
        if (Uri.TryCreate(path, UriKind.Absolute, out _) || path.StartsWith('/') || path.Contains(".."))
            throw new ArgumentException("An API-relative path is required.", nameof(path));
        using var request = new HttpRequestMessage(method, path);
        AddAuthHeaders(request, includeCsrf: true);
        if (values is { Count: > 0 }) request.Content = new FormUrlEncodedContent(values);
        using var response = await _http.SendAsync(request, ct);
        if (response.StatusCode == HttpStatusCode.Forbidden)
            throw new UnauthorizedAccessException("Permission denied. No change was accepted.");
        if (!response.IsSuccessStatusCode)
            throw new HttpRequestException($"Proxmox rejected the change (HTTP {(int)response.StatusCode}). Check the values and your permissions.", null, response.StatusCode);
        using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
        if (!document.RootElement.TryGetProperty("data", out var data))
            throw new InvalidOperationException("The server did not acknowledge the change. Refresh before retrying.");
        return data.Clone();
    }

    public async Task<IReadOnlyList<ResourceSample>> GetHistoryAsync(MachineData machine, string timeframe, CancellationToken ct = default)
    {
        if (timeframe is not ("hour" or "day" or "week" or "month" or "year"))
            throw new ArgumentException("Invalid history period.", nameof(timeframe));
        var path = $"nodes/{Segment(machine.NodeName)}/{(machine.IsLxc ? "lxc" : "qemu")}/{machine.Vmid}/rrddata?timeframe={timeframe}&cf=AVERAGE";
        return ResourceSample.Parse(await GetResourceListAsync(path, ct));
    }
}
