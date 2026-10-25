using System.Text.Json;

namespace ProxmoxDesktop.Config;

/// <summary>A secret and the exact connection identity it belongs to, encrypted together.</summary>
public sealed record RememberedCredential(string Server, string Port, bool SkipSsl,
    bool UseApiToken, string Principal, string Realm, string Secret)
{
    public override string ToString() => $"Saved connection to {Server}:{Port}";

    public bool Matches(AppConfig config) =>
        Server == config.Server && Port == config.Port && SkipSsl == config.SkipSsl
        && UseApiToken == config.UseApiToken
        && Principal == (config.UseApiToken ? config.TokenId : config.Username)
        && Realm == config.Realm;

    public static RememberedCredential? Restore(AppConfig config)
    {
        if (!config.RememberMe || !OperatingSystem.IsWindows()) return null;
        try
        {
            var json = ConfigurationService.UnprotectSecret(config.ProtectedCredential);
            var saved = json is null ? null : JsonSerializer.Deserialize<RememberedCredential>(json);
            return saved is not null && saved.Matches(config) ? saved : null;
        }
        catch { return null; }
    }

    public string Protect()
    {
        if (!OperatingSystem.IsWindows())
            throw new PlatformNotSupportedException("Remember me requires Windows credential protection.");
        return ConfigurationService.ProtectSecret(JsonSerializer.Serialize(this))!;
    }
}
