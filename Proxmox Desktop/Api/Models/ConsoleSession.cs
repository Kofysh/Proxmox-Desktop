namespace ProxmoxDesktop.Api.Models;

/// <summary>A browser console destination with credentials kept out of its URL.</summary>
public sealed class ConsoleSession
{
    internal ConsoleSession(Uri url, string ticket, bool skipSslVerification)
    {
        Url = url;
        // Match the URI encoding used by Proxmox's browser cookie helpers.
        AuthCookieValue = Uri.EscapeDataString(ticket);
        SkipSslVerification = skipSslVerification;
    }

    public Uri Url { get; }
    internal string AuthCookieValue { get; }
    public bool SkipSslVerification { get; }

    public bool IsTrustedEndpoint(string address) =>
        Uri.TryCreate(address, UriKind.Absolute, out var uri) &&
        uri.Scheme is "https" or "wss" &&
        uri.IdnHost.Equals(Url.IdnHost, StringComparison.OrdinalIgnoreCase) &&
        uri.Port == Url.Port;

    // Do not use a record: its generated ToString would expose the ticket.
    public override string ToString() => Url.AbsoluteUri;
}
