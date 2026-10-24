using System.IO;
using System.Net;
using System.Net.Security;
using System.Net.Sockets;
using System.Net.WebSockets;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Http;
using Microsoft.Extensions.Logging;
using Microsoft.Extensions.Hosting;
using ProxmoxDesktop.Api.Models;

namespace ProxmoxDesktop.Console;

/// <summary>One private loopback web client and TLS SPICE tunnel per console.</summary>
public sealed class SpiceBridge : IAsyncDisposable
{
    private readonly SpiceObject _config;
    private readonly Uri _proxy;
    private readonly string _assets;
    private readonly string _prefix = "/" + Convert.ToHexString(RandomNumberGenerator.GetBytes(32)) + "/";
    private readonly CancellationTokenSource _lifetime = new();
    private WebApplication? _app;
    private int _disposed;
    public Uri PageUri { get; private set; } = null!;
    public string? LastError { get; private set; }

    public SpiceBridge(SpiceObject config, string assets, string? proxyOverride = null)
    {
        _config = config;
        _assets = assets;
        if (string.IsNullOrWhiteSpace(config.Host) || config.Host.Any(char.IsWhiteSpace) ||
            config.TlsPort is not (> 0 and <= 65535) || string.IsNullOrWhiteSpace(config.Password) ||
            string.IsNullOrWhiteSpace(config.Ca) || string.IsNullOrWhiteSpace(config.HostSubject))
            throw new InvalidOperationException("Proxmox did not return a complete TLS SPICE configuration.");
        var address = string.IsNullOrWhiteSpace(proxyOverride) ? config.Proxy : proxyOverride.Trim();
        if (address is not null && !address.Contains("://")) address = "http://" + address;
        if (!Uri.TryCreate(address, UriKind.Absolute, out var proxy) ||
            proxy.Scheme is not ("http" or "https") || proxy.AbsolutePath != "/" ||
            proxy.UserInfo.Length != 0 || proxy.Query.Length != 0 || proxy.Fragment.Length != 0)
            throw new InvalidOperationException("Enter a SPICE proxy address such as pve.example.com:3128.");
        _proxy = proxy;
    }

    public async Task StartAsync()
    {
        var builder = WebApplication.CreateSlimBuilder(new WebApplicationOptions { Args = [] });
        builder.Configuration.Sources.Clear();
        builder.Logging.ClearProviders(); // Never log ticket-bearing CONNECT requests or local URLs.
        builder.WebHost.ConfigureKestrel(options => options.Listen(IPAddress.Loopback, 0));
        var app = builder.Build();
        _app = app;
        app.UseWebSockets();
        var files = Directory.EnumerateFiles(_assets, "*", SearchOption.AllDirectories)
            .ToDictionary(path => Path.GetRelativePath(_assets, path).Replace('\\', '/'), StringComparer.Ordinal);
        app.Run(async context =>
        {
            if (PageUri is null || context.Request.Host.Value != PageUri.Authority ||
                !context.Request.Path.Value!.StartsWith(_prefix, StringComparison.Ordinal))
            { context.Response.StatusCode = 404; return; }
            context.Response.Headers.CacheControl = "no-store";
            context.Response.Headers["Referrer-Policy"] = "no-referrer";
            context.Response.Headers["X-Content-Type-Options"] = "nosniff";
            var relative = context.Request.Path.Value[_prefix.Length..];
            if (relative == "socket")
            {
                if (!context.WebSockets.IsWebSocketRequest ||
                    context.Request.Headers.Origin != PageUri.GetLeftPart(UriPartial.Authority) ||
                    !context.WebSockets.WebSocketRequestedProtocols.Contains("binary"))
                { context.Response.StatusCode = 403; return; }
                await TunnelAsync(context);
            }
            else if (context.Request.Method != "GET") context.Response.StatusCode = 405;
            else if (relative == "session.json")
                await context.Response.WriteAsJsonAsync(new { password = _config.Password, socket = "socket" });
            else if (relative == "status.json")
                await context.Response.WriteAsJsonAsync(new { error = LastError });
            else if (files.TryGetValue(relative.Length == 0 ? "index.html" : relative, out var path))
            {
                context.Response.Headers.ContentSecurityPolicy = $"default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self' ws://{PageUri.Authority}; frame-ancestors 'none'; base-uri 'none'";
                context.Response.ContentType = Path.GetExtension(path) switch
                { ".js" => "text/javascript", ".html" => "text/html", ".css" => "text/css", _ => "text/plain" };
                await context.Response.SendFileAsync(path, context.RequestAborted);
            }
            else context.Response.StatusCode = 404;
        });
        await app.StartAsync(_lifetime.Token);
        PageUri = new Uri(app.Urls.Single().TrimEnd('/') + _prefix);
    }

    public bool OwnsNavigation(string address) =>
        Uri.TryCreate(address, UriKind.Absolute, out var uri) && PageUri is not null &&
        uri.GetLeftPart(UriPartial.Authority) == PageUri.GetLeftPart(UriPartial.Authority) &&
        uri.AbsolutePath.StartsWith(_prefix, StringComparison.Ordinal);

    private async Task TunnelAsync(HttpContext context)
    {
        using var linked = CancellationTokenSource.CreateLinkedTokenSource(_lifetime.Token, context.RequestAborted);
        using var websocket = await context.WebSockets.AcceptWebSocketAsync("binary");
        try
        {
            using var client = new TcpClient();
            using var deadline = CancellationTokenSource.CreateLinkedTokenSource(linked.Token);
            deadline.CancelAfter(TimeSpan.FromSeconds(10));
            await client.ConnectAsync(_proxy.IdnHost, _proxy.Port, deadline.Token);
            Stream proxyStream = client.GetStream();
            if (_proxy.Scheme == "https")
            {
                var secureProxy = new SslStream(proxyStream);
                await secureProxy.AuthenticateAsClientAsync(new SslClientAuthenticationOptions { TargetHost = _proxy.IdnHost }, deadline.Token);
                proxyStream = secureProxy;
            }
            await using (proxyStream)
            {
                // Proxmox's host field is a signed proxy ticket, not a DNS name.
                var target = $"{_config.Host}:{_config.TlsPort}";
                var connect = Encoding.ASCII.GetBytes($"CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n");
                await proxyStream.WriteAsync(connect, deadline.Token);
                var response = new List<byte>();
                var octet = new byte[1];
                while (response.Count < 16384)
                {
                    if (await proxyStream.ReadAsync(octet, deadline.Token) == 0) throw new IOException("SPICE proxy closed the connection.");
                    response.Add(octet[0]);
                    if (response.Count >= 4 && response.TakeLast(4).SequenceEqual(new byte[] { 13, 10, 13, 10 })) break;
                }
                var header = Encoding.ASCII.GetString(response.ToArray());
                if (!header.StartsWith("HTTP/1.1 200 ", StringComparison.Ordinal) && !header.StartsWith("HTTP/1.0 200 ", StringComparison.Ordinal))
                    throw new IOException("SPICE proxy refused the connection. Reconnect to obtain a new ticket.");
                await using var tls = new SslStream(proxyStream, true, (_, cert, _, _) => ValidateCertificate(cert));
                await tls.AuthenticateAsClientAsync(new SslClientAuthenticationOptions { TargetHost = "pvespiceproxy" }, deadline.Token);
                var upstream = CopyToSpiceAsync(websocket, tls, linked.Token);
                var downstream = CopyToBrowserAsync(tls, websocket, linked.Token);
                try
                {
                    var completed = await Task.WhenAny(upstream, downstream);
                    await completed;
                    if (websocket.State is WebSocketState.Open or WebSocketState.CloseReceived)
                    {
                        using var closing = new CancellationTokenSource(TimeSpan.FromSeconds(2));
                        await websocket.CloseOutputAsync(WebSocketCloseStatus.NormalClosure, "SPICE disconnected", closing.Token);
                        // Give the peer time to consume queued display bytes and
                        // acknowledge the close before cancelling ReceiveAsync.
                        if (completed == downstream) await Task.WhenAny(upstream, Task.Delay(TimeSpan.FromSeconds(2), _lifetime.Token));
                    }
                }
                finally
                {
                    await linked.CancelAsync();
                    try { await Task.WhenAll(upstream, downstream); } catch (OperationCanceledException) { }
                }
            }
        }
        catch (Exception ex) when (ex is IOException or SocketException or System.Security.Authentication.AuthenticationException or OperationCanceledException or WebSocketException)
        {
            if (!_lifetime.IsCancellationRequested && !context.RequestAborted.IsCancellationRequested)
                LastError = ex is System.Security.Authentication.AuthenticationException
                    ? "The SPICE server certificate does not match the Proxmox CA and host subject."
                    : $"Cannot reach the SPICE session through {_proxy.Host}:{_proxy.Port}. Check the SPICE display, proxy port, network/VPN and reconnect.";
        }
        finally { websocket.Abort(); }
    }

    internal bool ValidateCertificate(X509Certificate? certificate)
    {
        if (certificate is null) return false;
        try
        {
            using var leaf = new X509Certificate2(certificate);
            using var chain = new X509Chain();
            chain.ChainPolicy.TrustMode = X509ChainTrustMode.CustomRootTrust;
            chain.ChainPolicy.RevocationMode = X509RevocationMode.NoCheck;
            chain.ChainPolicy.DisableCertificateDownloads = true;
            var roots = new X509Certificate2Collection();
            roots.ImportFromPem(_config.Ca!.Replace("\\n", "\n"));
            try
            {
                chain.ChainPolicy.CustomTrustStore.AddRange(roots);
                chain.ChainPolicy.ApplicationPolicy.Add(new Oid("1.3.6.1.5.5.7.3.1"));
                return chain.Build(leaf) && SubjectParts(leaf.SubjectName).SequenceEqual(SubjectParts(new X500DistinguishedName(_config.HostSubject!)));
            }
            finally { foreach (var root in roots) root.Dispose(); }
        }
        catch (CryptographicException) { return false; }
    }

    private static IEnumerable<string> SubjectParts(X500DistinguishedName name) =>
        name.EnumerateRelativeDistinguishedNames().Select(part => part.GetSingleElementType().Value + "=" + part.GetSingleElementValue()).Order(StringComparer.Ordinal);

    private static async Task CopyToSpiceAsync(WebSocket websocket, Stream stream, CancellationToken ct)
    {
        var buffer = new byte[65536];
        while (!ct.IsCancellationRequested)
        {
            var message = await websocket.ReceiveAsync(buffer.AsMemory(), ct);
            if (message.MessageType == WebSocketMessageType.Close) return;
            if (message.MessageType != WebSocketMessageType.Binary) throw new IOException("SPICE requires binary frames.");
            await stream.WriteAsync(buffer.AsMemory(0, message.Count), ct);
        }
    }
    private static async Task CopyToBrowserAsync(Stream stream, WebSocket websocket, CancellationToken ct)
    {
        var buffer = new byte[65536];
        int count;
        while ((count = await stream.ReadAsync(buffer, ct)) != 0)
            await websocket.SendAsync(buffer.AsMemory(0, count), WebSocketMessageType.Binary, true, ct);
    }

    public async ValueTask DisposeAsync()
    {
        if (Interlocked.Exchange(ref _disposed, 1) != 0) return;
        await _lifetime.CancelAsync();
        if (_app is not null)
        {
            await _app.StopAsync(TimeSpan.FromSeconds(3));
            await _app.DisposeAsync();
        }
        _lifetime.Dispose();
    }
}
