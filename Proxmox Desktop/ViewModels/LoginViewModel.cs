using System.Collections.ObjectModel;
using System.Net.Http;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Api.Models;
using ProxmoxDesktop.Config;

namespace ProxmoxDesktop.ViewModels;

public partial class LoginViewModel : ObservableObject
{
    // ─── Server ──────────────────────────────────────────────────────────────────────────
    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(LoginCommand), nameof(LoadRealmsCommand))]
    private string server = string.Empty;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(LoginCommand), nameof(LoadRealmsCommand))]
    private string port = "8006";
    [ObservableProperty] private bool skipSsl;

    partial void OnServerChanged(string value) => InvalidateEndpoint();
    partial void OnPortChanged(string value) => InvalidateEndpoint();
    partial void OnSkipSslChanged(bool value) => InvalidateEndpoint();

    private void InvalidateEndpoint()
    {
        Password = string.Empty;
        TokenSecret = string.Empty;
        _savedRealm = null;
        _api?.Dispose();
        _api = null;
        Realms.Clear();
        SelectedRealm = null;
        TotpVisible = false;
        Otp = string.Empty;
        ErrorMessage = null;
    }

    // ─── Credentials ────────────────────────────────────────────────────────────────────
    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(LoginCommand))]
    private string username = string.Empty;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(LoginCommand))]
    private string password = string.Empty;

    partial void OnUsernameChanged(string value) { Password = string.Empty; ResetTotp(); }
    partial void OnPasswordChanged(string value) => ResetTotp();
    partial void OnSelectedRealmChanged(RealmData? value)
    {
        ResetTotp();
        if (!_loadingEndpoint) ValidateRestoredRealm();
    }

    private bool _loadingEndpoint;
    private string? _restoredRealm;

    private void ValidateRestoredRealm()
    {
        if (_restoredRealm is null || SelectedRealm?.Realm == _restoredRealm) return;
        Password = string.Empty;
        _restoredRealm = null;
    }

    private void ResetTotp()
    {
        TotpVisible = false;
        Otp = string.Empty;
    }

    [ObservableProperty] private string  otp         = string.Empty;
    [ObservableProperty] private bool    totpVisible;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(LoginCommand))]
    private RealmData? selectedRealm;

    public ObservableCollection<RealmData> Realms { get; } = [];

    // ─── API Token ─────────────────────────────────────────────────────────────────────
    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(LoginCommand))]
    private bool useApiToken;

    partial void OnUseApiTokenChanged(bool value)
    {
        Password = string.Empty;
        TokenSecret = string.Empty;
        ErrorMessage = null;
        TotpVisible = false;
        Otp = string.Empty;
    }

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(LoginCommand))]
    private string tokenId = string.Empty;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(LoginCommand))]
    private string tokenSecret = string.Empty;

    partial void OnTokenIdChanged(string value) => TokenSecret = string.Empty;

    [ObservableProperty] private bool rememberMe;
    [ObservableProperty] private string? persistenceMessage;
    private string? _savedRealm;

    partial void OnRememberMeChanged(bool value)
    {
        if (value) return;
        _config.Config.RememberMe = false;
        _config.Config.ProtectedCredential = null;
        if (!_config.Save())
            ErrorMessage = "The saved credentials could not be removed. Check access to the application settings and try again.";
    }

    // ─── State ──────────────────────────────────────────────────────────────────────────
    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(LoginCommand), nameof(LoadRealmsCommand))]
    private bool isBusy;
    [ObservableProperty] private string? errorMessage;

    private readonly ConfigurationService _config;
    private readonly Func<ServerInfo, ApiClient> _createApi;
    private ApiClient? _api;
    public  IApiClient? ApiClient => _api;

    public LoginViewModel(ConfigurationService config) : this(config, info => new ApiClient(info)) { }

    internal LoginViewModel(ConfigurationService config, Func<ServerInfo, ApiClient> createApi)
    {
        _config = config;
        _createApi = createApi;
        LoadSaved();
    }

    // ─── Commands ─────────────────────────────────────────────────────────────────────

    private bool CanLoadRealms() => !IsBusy && !string.IsNullOrWhiteSpace(Server) && !string.IsNullOrWhiteSpace(Port);

    [RelayCommand(CanExecute = nameof(CanLoadRealms))]
    public async Task LoadRealmsAsync(CancellationToken ct = default)
    {
        if (!CanLoadRealms()) return;
        IsBusy = true;
        try { await LoadEndpointAsync(ct); }
        finally { IsBusy = false; }
    }

    private async Task LoadEndpointAsync(CancellationToken ct)
    {
        var selectedRealm = SelectedRealm?.Realm;
        var preferredRealm = selectedRealm ?? _savedRealm;
        _savedRealm = null;
        var pendingOtp = Otp;
        var pendingTotp = TotpVisible;
        ErrorMessage = null;
        _loadingEndpoint = true;
        SelectedRealm = null;
        Realms.Clear();
        try
        {
            _api?.Dispose();
            _api = _createApi(new ServerInfo(NormalizeServer(Server), int.Parse(NormalizePort(Port)), SkipSsl));
            var version = await _api.VerifyProxmoxAsync(ct);
            foreach (var r in await _api.GetRealmsAsync(ct)) Realms.Add(r);
            if (selectedRealm is not null && !Realms.Any(r => r.Realm == selectedRealm))
                throw new InvalidOperationException($"Authentication realm '{selectedRealm}' is no longer available. Reload realms and select one before connecting.");
            SelectedRealm = Realms.FirstOrDefault(r => r.Realm == preferredRealm)
                ?? Realms.FirstOrDefault(r => r.Realm == "pam")
                ?? Realms.FirstOrDefault();
            Otp = pendingOtp;
            TotpVisible = pendingTotp;
            if (Realms.Count == 0)
                throw new InvalidOperationException($"Proxmox VE {version} was detected, but no authentication realms were returned.");
        }
        catch (UriFormatException) { ErrorMessage = "Enter a valid server hostname or IP address."; }
        catch (HttpRequestException ex) when (ex.StatusCode == System.Net.HttpStatusCode.Unauthorized)
        {
            // A reverse proxy can protect the public version endpoint with HTTP auth.
            // Keep the API client alive and let the Proxmox login endpoint validate credentials.
            Realms.Add(new RealmData { Realm = "pam", Type = "pam", Comment = "Default Proxmox realm" });
            SelectedRealm = Realms[0];
        }
        catch (HttpRequestException ex) { ErrorMessage = $"This address is not reachable as Proxmox VE: {ex.Message}"; }
        catch (FormatException) { ErrorMessage = "Port must be a number between 1 and 65535."; }
        catch (Exception ex)
        {
            ErrorMessage = $"This address is not a Proxmox VE server: {ex.Message}";
        }
        finally
        {
            _loadingEndpoint = false;
            ValidateRestoredRealm();
            if (ErrorMessage is not null)
            {
                _api?.Dispose();
                _api = null;
                Realms.Clear();
                SelectedRealm = null;
            }
        }
    }

    [RelayCommand(CanExecute = nameof(CanLogin))]
    public async Task LoginAsync(CancellationToken ct = default)
    {
        if (!CanLogin()) return;
        IsBusy = true; ErrorMessage = null;
        try
        {
            // Always validate the current endpoint before sending credentials.
            await LoadEndpointAsync(ct);
            if (_api is null) return;
            if (!UseApiToken && (string.IsNullOrEmpty(Password) || SelectedRealm is null))
            {
                ErrorMessage = "Enter the password for the selected account and realm.";
                return;
            }
            var result = UseApiToken
                ? await _api.LoginWithTokenAsync(TokenId.Trim(), TokenSecret.Trim(), ct)
                : await _api.LoginAsync(
                    Username.Trim(), Password,
                    SelectedRealm?.Realm ?? "pam",
                    TotpVisible ? Otp : null, ct);

            if      (result.IsSuccess) { SaveCredentials(); OnLoginSuccess?.Invoke(_api); }
            else if (result.NeedsTotp) TotpVisible = true;
            else                       ErrorMessage = result.Message;
        }
        catch (Exception ex) { ErrorMessage = $"Login error: {ex.Message}"; }
        finally { IsBusy = false; }
    }

    private bool CanLogin()
    {
        if (IsBusy || string.IsNullOrWhiteSpace(Server)) return false;
        return UseApiToken
            ? !string.IsNullOrWhiteSpace(TokenId) && !string.IsNullOrWhiteSpace(TokenSecret)
            : !string.IsNullOrWhiteSpace(Username)
              && !string.IsNullOrWhiteSpace(Password)
              && SelectedRealm is not null;
    }

    public event Action<IApiClient>? OnLoginSuccess;

    // ─── Persistence ───────────────────────────────────────────────────────────────────

    private void LoadSaved()
    {
        var c       = _config.Config;
        Server      = c.Server;
        Port        = c.Port;
        Username    = c.Username;
        SkipSsl     = c.SkipSsl;
        UseApiToken = c.UseApiToken;
        TokenId     = c.TokenId;
        RememberMe  = c.RememberMe;
        _savedRealm = c.Realm;
        var saved = RememberedCredential.Restore(c);
        if (saved is not null)
        {
            if (UseApiToken) TokenSecret = saved.Secret;
            else { Password = saved.Secret; _restoredRealm = saved.Realm; }
        }
        else if (c.RememberMe)
            PersistenceMessage = "Saved credentials could not be restored. Enter your password or token again.";
    }

    private void SaveCredentials()
    {
        PersistenceMessage = null;
        var c           = _config.Config;
        c.Server        = Server;
        c.Port          = Port;
        c.SkipSsl       = SkipSsl;
        c.UseApiToken   = UseApiToken;
        if (UseApiToken) c.TokenId  = TokenId;
        else             c.Username = Username;
        c.Realm = SelectedRealm?.Realm ?? "pam";
        c.RememberMe = RememberMe;
        c.ProtectedCredential = null;
        if (RememberMe)
        {
            try
            {
                c.ProtectedCredential = new RememberedCredential(c.Server, c.Port, c.SkipSsl,
                    c.UseApiToken, UseApiToken ? c.TokenId : c.Username, c.Realm,
                    UseApiToken ? TokenSecret : Password).Protect();
            }
            catch
            {
                c.RememberMe = false;
                PersistenceMessage = "Connected, but Windows could not securely save your credentials.";
            }
        }
        if (!_config.Save()) PersistenceMessage = "Connected, but your connection preferences could not be saved. Check access to your application data folder.";
    }

    private static string NormalizeServer(string value)
    {
        var input = value.Trim();
        if (!input.Contains("://", StringComparison.Ordinal))
            return input;
        return new Uri(input, UriKind.Absolute).Host;
    }

    private static string NormalizePort(string value)
    {
        if (!int.TryParse(value.Trim(), out var parsed) || parsed is < 1 or > 65535)
            throw new FormatException();
        return parsed.ToString(System.Globalization.CultureInfo.InvariantCulture);
    }
}
