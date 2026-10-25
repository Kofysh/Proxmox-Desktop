using System.IO;
using System.Text.Json;

namespace ProxmoxDesktop.Config;

/// <summary>
/// Persists <see cref="AppConfig"/> to %AppData%/ProxmoxDesktop/config.json.
/// Sensitive values (token secret) are stored via Windows DPAPI.
/// </summary>
public sealed class ConfigurationService
{
    private readonly string _configPath;

    private static readonly JsonSerializerOptions _opts = new() { WriteIndented = true };

    public AppConfig Config { get; private set; } = new();

    public ConfigurationService(string? configPath = null)
    {
        _configPath = configPath ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "ProxmoxDesktop", "config.json");
        Load();
    }

    public void Load()
    {
        try
        {
            if (File.Exists(_configPath))
                Config = JsonSerializer.Deserialize<AppConfig>(File.ReadAllText(_configPath)) ?? new();
        }
        catch { Config = new(); }
    }

    public bool Save()
    {
        var temporary = _configPath + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(_configPath))!);
            File.WriteAllText(temporary, JsonSerializer.Serialize(Config, _opts));
            File.Move(temporary, _configPath, overwrite: true);
            return true;
        }
        catch { return false; }
        finally { try { if (File.Exists(temporary)) File.Delete(temporary); } catch { } }
    }

    /// <summary>Protects <paramref name="plaintext"/> using Windows DPAPI (current user scope).</summary>
    [System.Runtime.Versioning.SupportedOSPlatform("windows")]
    public static string? ProtectSecret(string? plaintext)
    {
        if (string.IsNullOrEmpty(plaintext)) return null;
        var bytes     = System.Text.Encoding.UTF8.GetBytes(plaintext);
        var encrypted = System.Security.Cryptography.ProtectedData.Protect(
            bytes, null, System.Security.Cryptography.DataProtectionScope.CurrentUser);
        return Convert.ToBase64String(encrypted);
    }

    /// <summary>Decrypts a DPAPI-protected value.</summary>
    [System.Runtime.Versioning.SupportedOSPlatform("windows")]
    public static string? UnprotectSecret(string? ciphertext)
    {
        if (string.IsNullOrEmpty(ciphertext)) return null;
        try
        {
            var bytes     = Convert.FromBase64String(ciphertext);
            var decrypted = System.Security.Cryptography.ProtectedData.Unprotect(
                bytes, null, System.Security.Cryptography.DataProtectionScope.CurrentUser);
            return System.Text.Encoding.UTF8.GetString(decrypted);
        }
        catch { return null; }
    }
}
