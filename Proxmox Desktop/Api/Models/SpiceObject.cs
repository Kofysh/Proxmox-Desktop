using System.Text.Json.Serialization;

namespace ProxmoxDesktop.Api.Models;

public sealed class SpiceObject
{
    [JsonPropertyName("host")]     public string? Host     { get; init; }
    [JsonPropertyName("port"), JsonNumberHandling(JsonNumberHandling.AllowReadingFromString)] public int? Port { get; init; }
    [JsonPropertyName("password")] public string? Password { get; init; }
    [JsonPropertyName("tls-port"), JsonNumberHandling(JsonNumberHandling.AllowReadingFromString)] public int? TlsPort { get; init; }
    [JsonPropertyName("host-subject")] public string? HostSubject { get; init; }
    [JsonPropertyName("ca")]       public string? Ca       { get; init; }
    [JsonPropertyName("proxy")]    public string? Proxy    { get; init; }
}
