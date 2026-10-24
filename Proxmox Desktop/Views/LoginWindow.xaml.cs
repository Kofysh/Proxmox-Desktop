using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Config;
using ProxmoxDesktop.Services;
using ProxmoxDesktop.ViewModels;

namespace ProxmoxDesktop.Views;

public sealed partial class LoginWindow : Window
{
    private readonly LoginViewModel _vm;
    private readonly Action<IApiClient>? _onConnected;
    private readonly CancellationTokenSource _lifetime = new();
    private bool _connected;
    private bool _closed;

    public LoginWindow(Action<IApiClient>? onConnected = null)
    {
        _vm = new LoginViewModel(new ConfigurationService());
        _onConnected = onConnected;
        InitializeComponent();
        Root.DataContext = _vm;
        WindowChrome.Apply(this, TitleBarDragRegion, 600, 840);
        _vm.OnLoginSuccess += OnLoginSuccess;
        Closed += (_, _) =>
        {
            _closed = true;
            _lifetime.Cancel();
            _vm.OnLoginSuccess -= OnLoginSuccess;
            if (!_connected) _vm.ApiClient?.Dispose();
        };
    }

    private void OnLoginSuccess(IApiClient api)
    {
        if (_closed) { api.Dispose(); return; }
        if (_onConnected is not null) _onConnected(api);
        else App.ShowMainWindow(api);
        _connected = true;
        Close();
    }

    private void PasswordInput_Changed(object sender, RoutedEventArgs e) => _vm.Password = ((PasswordBox)sender).Password;
    private void TokenSecretInput_Changed(object sender, RoutedEventArgs e) => _vm.TokenSecret = ((PasswordBox)sender).Password;

    private async void Root_Loaded(object sender, RoutedEventArgs e)
    {
        if (!string.IsNullOrWhiteSpace(_vm.Server)) await _vm.LoadRealmsAsync(_lifetime.Token);
    }
}
