using System.Net;
using System.Net.Security;
using System.Net.Sockets;
using System.Net.WebSockets;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using System.Text.Json;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Console;
using Xunit;

namespace ProxmoxDesktop.Tests;

public class SpiceBridgeTests
{
    private static string Assets => Path.Combine(AppContext.BaseDirectory, "Assets", "Spice");
    private static X509Certificate2 Certificate(string subject)
    {
        using var key = RSA.Create(2048);
        var request = new CertificateRequest(subject, key, HashAlgorithmName.SHA256, RSASignaturePadding.Pkcs1);
        request.CertificateExtensions.Add(new X509BasicConstraintsExtension(true, false, 0, true));
        return request.CreateSelfSigned(DateTimeOffset.UtcNow.AddMinutes(-1), DateTimeOffset.UtcNow.AddHours(1));
    }
    private static SpiceObject Config(X509Certificate2 certificate, int proxyPort = 3128, string? subject = null) => new()
    {
        Host = "signed-proxy-ticket", TlsPort = 61000, Password = "test-spice-ticket",
        Ca = certificate.ExportCertificatePem().Replace("\n", "\\n"),
        HostSubject = subject ?? certificate.Subject, Proxy = $"http://127.0.0.1:{proxyPort}"
    };

    [Fact]
    public async Task CertificateMustMatchBothProxmoxCaAndHostSubject()
    {
        using var expected = Certificate("CN=pve1, O=Proxmox Virtual Environment, OU=PVE Cluster Node");
        using var foreign = Certificate("CN=pve1, O=Proxmox Virtual Environment, OU=PVE Cluster Node");
        await using var bridge = new SpiceBridge(Config(expected, subject: "OU=PVE Cluster Node,O=Proxmox Virtual Environment,CN=pve1"), Assets);
        Assert.True(bridge.ValidateCertificate(expected));
        Assert.False(bridge.ValidateCertificate(foreign));
        await using var wrongSubject = new SpiceBridge(Config(expected, subject: "CN=another-node"), Assets);
        Assert.False(wrongSubject.ValidateCertificate(expected));
    }

    [Theory]
    [InlineData("61000")]
    [InlineData("\"61000\"")]
    public void ProxmoxPortAcceptsNumericAndStringRepresentations(string port)
    {
        var config = JsonSerializer.Deserialize<SpiceObject>("{\"tls-port\":" + port + "}");
        Assert.Equal(61000, config!.TlsPort);
    }

    [Fact]
    public async Task LocalPageRequiresPrivatePathAndExpectedHostAndWebsocketOrigin()
    {
        using var cert = Certificate("CN=pve1");
        await using var bridge = new SpiceBridge(Config(cert), Assets);
        await bridge.StartAsync();
        using var http = new HttpClient();
        Assert.Equal("127.0.0.1", bridge.PageUri.Host);
        Assert.DoesNotContain("ticket", bridge.PageUri.AbsoluteUri);
        Assert.Contains("Integrated SPICE console", await http.GetStringAsync(bridge.PageUri));
        Assert.Equal(HttpStatusCode.NotFound, (await http.GetAsync(new Uri(bridge.PageUri, "/"))).StatusCode);
        using var wrongHost = new HttpRequestMessage(HttpMethod.Get, bridge.PageUri);
        wrongHost.Headers.Host = "foreign.invalid";
        Assert.Equal(HttpStatusCode.NotFound, (await http.SendAsync(wrongHost)).StatusCode);
        using var ws = new ClientWebSocket();
        ws.Options.AddSubProtocol("binary");
        ws.Options.SetRequestHeader("Origin", "https://foreign.invalid");
        var socket = new UriBuilder(new Uri(bridge.PageUri, "socket")) { Scheme = "ws" }.Uri;
        await Assert.ThrowsAsync<WebSocketException>(() => ws.ConnectAsync(socket, CancellationToken.None));
        Assert.False(bridge.OwnsNavigation("https://foreign.invalid/"));
        Assert.False(bridge.OwnsNavigation(new Uri(bridge.PageUri, "/other/").AbsoluteUri));
    }

    [Fact]
    public async Task BinaryFramesPassThroughConnectProxyAndCertificateVerifiedTls()
    {
        using var cert = Certificate("CN=pve1");
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(15));
        var payload = RandomNumberGenerator.GetBytes(48000);
        var server = Task.Run(async () =>
        {
            using var tcp = await listener.AcceptTcpClientAsync(deadline.Token);
            await using var stream = tcp.GetStream();
            var header = new StringBuilder();
            var octet = new byte[1];
            while (!header.ToString().EndsWith("\r\n\r\n", StringComparison.Ordinal))
            { await stream.ReadExactlyAsync(octet, deadline.Token); header.Append((char)octet[0]); }
            Assert.StartsWith("CONNECT signed-proxy-ticket:61000 HTTP/1.1\r\n", header.ToString());
            await stream.WriteAsync(Encoding.ASCII.GetBytes("HTTP/1.1 200 Connection established\r\n\r\n"), deadline.Token);
            await using var tls = new SslStream(stream, true);
            await tls.AuthenticateAsServerAsync(new SslServerAuthenticationOptions { ServerCertificate = cert }, deadline.Token);
            var incoming = new byte[payload.Length];
            await tls.ReadExactlyAsync(incoming, deadline.Token);
            Assert.Equal(payload, incoming);
            await tls.WriteAsync(incoming, deadline.Token);
        }, deadline.Token);
        await using var bridge = new SpiceBridge(Config(cert, ((IPEndPoint)listener.LocalEndpoint).Port), Assets);
        await bridge.StartAsync();
        using var ws = new ClientWebSocket();
        ws.Options.AddSubProtocol("binary");
        ws.Options.SetRequestHeader("Origin", bridge.PageUri.GetLeftPart(UriPartial.Authority));
        var socket = new UriBuilder(new Uri(bridge.PageUri, "socket")) { Scheme = "ws" }.Uri;
        await ws.ConnectAsync(socket, deadline.Token);
        await ws.SendAsync(payload.AsMemory(0, 20000), WebSocketMessageType.Binary, false, deadline.Token);
        await ws.SendAsync(payload.AsMemory(20000), WebSocketMessageType.Binary, true, deadline.Token);
        var echoed = new byte[payload.Length];
        var offset = 0;
        while (offset < echoed.Length)
        {
            ValueWebSocketReceiveResult read;
            try { read = await ws.ReceiveAsync(echoed.AsMemory(offset), deadline.Token); }
            catch { await server; Assert.Null(bridge.LastError); throw; }
            Assert.Equal(WebSocketMessageType.Binary, read.MessageType);
            offset += read.Count;
        }
        Assert.Equal(payload, echoed);
        await server;
        Assert.Null(bridge.LastError);
    }
}
