using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text.Json;
using ProxmoxDesktop.Api.Internal;
using ProxmoxDesktop.Api.Models;

namespace ProxmoxDesktop.Api;

public sealed class ApiClient : IApiClient
{
    private static readonly JsonSerializerOptions _json = new()
    {
        PropertyNameCaseInsensitive = true,
        DefaultIgnoreCondition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull
    };

    private const string Sentinel403 = "__403__";
    private const int    RetryCount  = 2;
    private const string ClientUserAgent =
        "ProxmoxDesktop/2.5.1 (Windows; WPF; .NET 10; win-x64)";

    private readonly HttpClient         _http;
    private DataTicket?         _ticket;
    private ApiTokenCredential? _apiToken;
    private bool                _disposed;

    private static HttpClientHandler CreateHandler(ServerInfo info)
    {
        var handler = new HttpClientHandler { UseCookies = false };
        if (info.SkipSslVerification)
            handler.ServerCertificateCustomValidationCallback = (_, _, _, _) => true;

        return handler;
    }

    public ApiClient(ServerInfo info) : this(info, CreateHandler(info)) { }

    // Allows transport-level regression tests without a live Proxmox server.
    internal ApiClient(ServerInfo info, HttpMessageHandler handler)
    {
        _http = new HttpClient(handler)
        {
            BaseAddress = new Uri($"https://{info.Host}:{info.Port}/api2/json/"),
            Timeout     = TimeSpan.FromSeconds(20)
        };
        _http.DefaultRequestHeaders.UserAgent.ParseAdd(ClientUserAgent);
        _http.DefaultRequestHeaders.Accept.Add(
            new MediaTypeWithQualityHeaderValue("application/json"));
        _http.DefaultRequestHeaders.AcceptLanguage.Add(
            new StringWithQualityHeaderValue("fr-FR"));
        _http.DefaultRequestHeaders.AcceptLanguage.Add(
            new StringWithQualityHeaderValue("en-US", 0.8));
        _http.DefaultRequestHeaders.CacheControl =
            new CacheControlHeaderValue { NoCache = true };

    }

    // Kept for backward compat
    public ApiClient(string server, string port, bool skipSsl)
        : this(new ServerInfo(server, int.Parse(port), skipSsl)) { }

    /// <summary>Hostname/IP this client is connected to — used as the friendly server name.</summary>
    public string Host => _http.BaseAddress!.Host;

    // ─── Auth ─────────────────────────────────────────────────────────────────────────

    public async Task<List<RealmData>> GetRealmsAsync(CancellationToken ct = default)
    {
        var body = await GetRawAsync("access/domains", ct);
        var response = JsonSerializer.Deserialize<PveListResponse<RealmData>>(body, _json);
        if (response?.Data is null)
            throw new InvalidOperationException("The server did not return a valid Proxmox API response.");
        return response.Data;
    }

    /// <summary>
    /// Verifies that the endpoint is a Proxmox VE API before asking for credentials.
    /// The version endpoint is public and does not require authentication.
    /// </summary>
    public async Task<string> VerifyProxmoxAsync(CancellationToken ct = default)
    {
        var body = await GetRawAsync("version", ct);
        var response = JsonSerializer.Deserialize<PveResponse<ProxmoxVersion>>(body, _json);
        if (string.IsNullOrWhiteSpace(response?.Data?.Version))
            throw new InvalidOperationException("The endpoint responded, but it is not a Proxmox VE API.");
        return response.Data.Version;
    }

    public async Task<LoginResult> LoginAsync(
        string username, string password, string realm,
        string? otp = null, CancellationToken ct = default)
    {
        username = username.Trim();
        var suffix = $"@{realm}";
        if (username.EndsWith(suffix, StringComparison.OrdinalIgnoreCase))
            username = username[..^suffix.Length];
        else if (username.Contains('@'))
            return LoginResult.Failure("The username realm does not match the selected authentication realm.");

        var form = new Dictionary<string, string>
        {
            ["username"] = $"{username}@{realm}",
            ["password"] = password,
            ["realm"]    = realm
        };
        if (!string.IsNullOrWhiteSpace(otp)) form["otp"] = otp;

        TicketResponse? result;
        HttpStatusCode  status;
        string?         serverHeader;
        try   { (result, status, serverHeader) = await PostTicketWithStatusAsync(form, ct); }
        catch (Exception ex) { return LoginResult.Failure($"Cannot reach server: {ex.Message}"); }

        if (result is null)
        {
            if (status == HttpStatusCode.Unauthorized &&
                string.Equals(serverHeader, "cloudflare", StringComparison.OrdinalIgnoreCase))
                return LoginResult.Failure(
                    "The Cloudflare proxy rejected the API request (HTTP 401). " +
                    "Allow /api2/json/* in Cloudflare Access/WAF or connect directly to Proxmox.");

            return LoginResult.Failure(status == HttpStatusCode.Unauthorized
                ? "Login rejected — check username, password and realm, and enter the TOTP code if 2FA is enabled."
                : $"Login rejected by the server (HTTP {(int)status}).");
        }

        if (result.Ticket?.Contains("PVE:!tfa!") == true)
            return string.IsNullOrWhiteSpace(otp)
                ? LoginResult.TotpRequired()
                : await TotpChallengeAsync(result.Ticket, result.Username ?? username, otp!, ct);

        if (result.Ticket is not null && result.CsrfPreventionToken is not null)
        {
            SetTicket(result, username);
            return LoginResult.Success();
        }
        return LoginResult.Failure("Invalid credentials.");
    }

    public async Task<LoginResult> LoginWithTokenAsync(
        string tokenId, string secret, CancellationToken ct = default)
    {
        tokenId = tokenId.Trim();
        secret  = secret.Trim();

        if (tokenId.StartsWith("PVEAPIToken=", StringComparison.OrdinalIgnoreCase))
        {
            var rest = tokenId["PVEAPIToken=".Length..];
            var eq   = rest.IndexOf('=');
            if (eq >= 0) { tokenId = rest[..eq]; secret = rest[(eq + 1)..]; }
        }

        if (!tokenId.Contains('@') || !tokenId.Contains('!'))
            return LoginResult.Failure("Invalid token ID format. Expected: user@realm!tokenid");
        if (string.IsNullOrWhiteSpace(secret))
            return LoginResult.Failure("Token secret cannot be empty.");

        _apiToken = new ApiTokenCredential(tokenId, secret);
        _ticket   = null;

        try
        {
            var raw = await GetAsync("nodes", ct);
            if (raw == Sentinel403) { _apiToken = null; return LoginResult.Failure("Token rejected (403 Forbidden)."); }
            return LoginResult.Success();
        }
        catch (Exception ex)
        {
            _apiToken = null;
            return LoginResult.Failure($"Cannot reach server: {ex.Message}");
        }
    }

    public async Task RenewTicketAsync(CancellationToken ct = default)
    {
        if (_apiToken is not null || _ticket is null) return;
        var form = new Dictionary<string, string>
        {
            ["username"] = _ticket.Username,
            ["password"] = _ticket.Ticket
        };
        try
        {
            var result = await PostTicketAsync(form, ct);
            if (result?.Ticket is not null && result.CsrfPreventionToken is not null)
                SetTicket(result, _ticket.Username);
        }
        catch { /* best-effort renewal — will fail on next API call and surface there */ }
    }

    // ─── Data ──────────────────────────────────────────────────────────────────────────

    public async Task<List<NodeData>> GetNodesAsync(CancellationToken ct = default)
    {
        var json = await GetAsync("nodes", ct);
        if (json == Sentinel403) throw new UnauthorizedAccessException("Permission denied while listing nodes.");
        return JsonSerializer.Deserialize<PveListResponse<NodeData>>(json, _json)?.Data
            ?? throw new InvalidOperationException("The server returned an invalid node list.");
    }

    public async Task<List<Dictionary<string, JsonElement>>> GetResourceListAsync(
        string path, CancellationToken ct = default)
    {
        var json = await GetAsync(path, ct);
        if (json == Sentinel403) return [];
        return JsonSerializer.Deserialize<PveListResponse<Dictionary<string, JsonElement>>>(json, _json)?.Data ?? [];
    }

    public async Task<List<MachineData>> GetAllMachinesAsync(CancellationToken ct = default)
    {
        var nodes = await GetNodesAsync(ct);
        var tasks = nodes.SelectMany(n => new[]
        {
            FetchMachinesAsync(n.Node, "qemu", ct),
            FetchMachinesAsync(n.Node, "lxc",  ct)
        });
        var results = await Task.WhenAll(tasks);
        return results.SelectMany(r => r)
                      .OrderBy(m => m.NodeName)
                      .ThenBy(m => m.Vmid)
                      .ToList();
    }

    public async Task<PowerResult> PowerActionAsync(
        MachineData machine, string action, bool hibernate = false,
        CancellationToken ct = default)
    {
        var type = machine.IsLxc ? "lxc" : "qemu";
        var data = new Dictionary<string, string>();
        if (hibernate && action == "suspend") data["todisk"] = "1";

        var raw = await PostAsync(
            $"nodes/{machine.NodeName}/{type}/{machine.Vmid}/status/{action}", data, ct);

        return raw switch
        {
            null          => PowerResult.Error,
            Sentinel403   => PowerResult.Forbidden,
            _             => PowerResult.Ok
        };
    }

    public async Task<string?> GetConsoleUrlAsync(
        MachineData machine, string consoleType, CancellationToken ct = default)
    {
        EnsureAuthenticated();
        var type   = machine.IsLxc ? "lxc" : "qemu";
        var server = _http.BaseAddress!.Host;
        var port   = _http.BaseAddress.Port;

        var raw = await PostAsync(
            $"nodes/{machine.NodeName}/{type}/{machine.Vmid}/vncproxy",
            new Dictionary<string, string> { ["websocket"] = "1" }, ct);

        if (raw is null or Sentinel403) return null;

        var resp = JsonSerializer.Deserialize<PveResponse<VncTicketData>>(raw, _json);
        if (resp?.Data is null) return null;

        var vncTicket = Uri.EscapeDataString(resp.Data.Ticket ?? string.Empty);
        var vmName    = Uri.EscapeDataString(machine.Name);
        var vmType    = machine.IsLxc ? "lxc" : "kvm";

        if (_apiToken is not null)
            return consoleType == "xtermjs"
                ? $"https://{server}:{port}/?console=xtermjs&vmid={machine.Vmid}&vmname={vmName}&node={machine.NodeName}&resize=1&cmd="
                : $"https://{server}:{port}/?console={vmType}&novnc=1&vmid={machine.Vmid}&vmname={vmName}&node={machine.NodeName}&resize=scale&autoconnect=1&path=api2/json/nodes/{machine.NodeName}/{type}/{machine.Vmid}/vncwebsocket&vncticket={vncTicket}";

        var authTicket = Uri.EscapeDataString(_ticket!.Ticket);
        return consoleType == "xtermjs"
            ? $"https://{server}:{port}/?console=xtermjs&vmid={machine.Vmid}&vmname={vmName}&node={machine.NodeName}&resize=1&cmd=#pve_data=token_ticket={vncTicket}"
            : $"https://{server}:{port}/?console={vmType}&novnc=1&vmid={machine.Vmid}&vmname={vmName}&node={machine.NodeName}&resize=scale&autoconnect=1&path=api2/json/nodes/{machine.NodeName}/{type}/{machine.Vmid}/vncwebsocket&vncticket={vncTicket}&PVEAuthCookie={authTicket}";
    }

    public async Task<SpiceObject?> GetSpiceConfigAsync(
        MachineData machine, string? proxy = null, CancellationToken ct = default)
    {
        if (machine.IsLxc) return null;
        var data = new Dictionary<string, string>();
        if (!string.IsNullOrEmpty(proxy)) data["proxy"] = proxy!;
        var raw = await PostAsync(
            $"nodes/{machine.NodeName}/qemu/{machine.Vmid}/spiceproxy", data, ct);
        if (raw is null or Sentinel403) return null;
        return JsonSerializer.Deserialize<PveResponse<SpiceObject>>(raw, _json)?.Data;
    }

    // ─── HTTP helpers ────────────────────────────────────────────────────────────────────

    private async Task<string> GetAsync(string path, CancellationToken ct = default)
    {
        EnsureAuthenticated();
        return await ExecuteWithRetryAsync(async () =>
        {
            using var req = new HttpRequestMessage(HttpMethod.Get, path);
            AddAuthHeaders(req);
            using var resp = await _http.SendAsync(req, ct);
            if (resp.StatusCode == HttpStatusCode.Forbidden) return Sentinel403;
            resp.EnsureSuccessStatusCode();
            return await resp.Content.ReadAsStringAsync(ct);
        }, ct);
    }

    private async Task<string?> PostAsync(
        string path, Dictionary<string, string>? data, CancellationToken ct = default)
    {
        EnsureAuthenticated();
        return await ExecuteWithRetryAsync<string?>(async () =>
        {
            using var req = new HttpRequestMessage(HttpMethod.Post, path);
            AddAuthHeaders(req, includeCsrf: true);
            if (data is { Count: > 0 }) req.Content = new FormUrlEncodedContent(data);
            using var resp = await _http.SendAsync(req, ct);
            if (resp.StatusCode == HttpStatusCode.Forbidden) return Sentinel403;
            if (!resp.IsSuccessStatusCode) return null;
            return await resp.Content.ReadAsStringAsync(ct);
        }, ct);
    }

    private async Task<string> GetRawAsync(string path, CancellationToken ct)
    {
        using var resp = await _http.GetAsync(path, ct);
        resp.EnsureSuccessStatusCode();
        return await resp.Content.ReadAsStringAsync(ct);
    }

    private async Task<TicketResponse?> PostTicketAsync(
        Dictionary<string, string> form, CancellationToken ct)
        => (await PostTicketWithStatusAsync(form, ct)).Data;

    private async Task<(TicketResponse? Data, HttpStatusCode Status, string? Server)> PostTicketWithStatusAsync(
        Dictionary<string, string> form, CancellationToken ct)
    {
        using var content = new FormUrlEncodedContent(form);
        using var resp = await _http.PostAsync("access/ticket", content, ct);
        var body = await resp.Content.ReadAsStringAsync(ct);
        var server = resp.Headers.Server.FirstOrDefault()?.Product?.Name;
        if (!resp.IsSuccessStatusCode) return (null, resp.StatusCode, server);
        return (JsonSerializer.Deserialize<PveResponse<TicketResponse>>(body, _json)?.Data, resp.StatusCode, server);
    }

    private async Task<List<MachineData>> FetchMachinesAsync(
        string node, string type, CancellationToken ct)
    {
        var json = await GetAsync($"nodes/{node}/{type}", ct);
        if (json == Sentinel403)
            throw new UnauthorizedAccessException($"Permission denied while listing {type} on {node}.");
        var data = JsonSerializer.Deserialize<PveListResponse<MachineData>>(json, _json)?.Data
            ?? throw new InvalidOperationException($"The server returned an invalid {type} list for {node}.");
        return data.Select(m => m with { NodeName = node, Type = type }).ToList();
    }

    private static async Task<T> ExecuteWithRetryAsync<T>(
        Func<Task<T>> action, CancellationToken ct)
    {
        var attempt = 0;
        while (true)
        {
            ct.ThrowIfCancellationRequested();
            try   { return await action(); }
            catch (HttpRequestException) when (++attempt < RetryCount)
            {
                await Task.Delay(TimeSpan.FromSeconds(attempt * 2), ct);
            }
        }
    }

    private void AddAuthHeaders(HttpRequestMessage req, bool includeCsrf = false)
    {
        if (_apiToken is not null)
            req.Headers.TryAddWithoutValidation(
                "Authorization", $"PVEAPIToken={_apiToken.TokenId}={_apiToken.Secret}");
        else
        {
            req.Headers.TryAddWithoutValidation("Cookie", $"PVEAuthCookie={_ticket!.Ticket}");
            if (includeCsrf)
                req.Headers.TryAddWithoutValidation(
                    "CSRFPreventionToken", _ticket.CsrfPreventionToken);
        }
    }

    private void SetTicket(TicketResponse result, string fallbackUsername)
    {
        _ticket = new DataTicket
        {
            Ticket              = result.Ticket!,
            CsrfPreventionToken = result.CsrfPreventionToken!,
            Username            = result.Username ?? fallbackUsername
        };
        _apiToken = null;
    }

    private void EnsureAuthenticated()
    {
        if (_ticket is null && _apiToken is null)
            throw new InvalidOperationException("Not authenticated. Call LoginAsync first.");
    }

    private async Task<LoginResult> TotpChallengeAsync(
        string tfaTicket, string username, string otp, CancellationToken ct)
    {
        var form = new Dictionary<string, string>
        {
            ["username"]      = username,
            ["password"]      = $"totp:{otp}",
            ["tfa-challenge"] = tfaTicket
        };
        TicketResponse? result;
        try   { result = await PostTicketAsync(form, ct); }
        catch (Exception ex) { return LoginResult.Failure($"TOTP error: {ex.Message}"); }
        if (result?.Ticket is null || result.CsrfPreventionToken is null)
            return LoginResult.Failure("Invalid TOTP code.");
        SetTicket(result, username);
        return LoginResult.Success();
    }

    public void Dispose()
    {
        if (_disposed) return;
        _http.Dispose();
        _disposed = true;
    }

    private sealed class VncTicketData
    {
        [System.Text.Json.Serialization.JsonPropertyName("ticket")]
        public string? Ticket { get; init; }
    }

    private sealed class ProxmoxVersion
    {
        [System.Text.Json.Serialization.JsonPropertyName("version")]
        public string? Version { get; init; }
    }
}
