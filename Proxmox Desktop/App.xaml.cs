using Microsoft.UI.Xaml;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Views;

namespace ProxmoxDesktop;

public partial class App : Application
{
    private static readonly HashSet<Window> Windows = [];
    public App() => InitializeComponent();

    protected override void OnLaunched(LaunchActivatedEventArgs args) => OpenLogin();

    public static void Track(Window window)
    {
        Windows.Add(window);
        window.Closed += (_, _) => Windows.Remove(window);
    }

    public static void OpenLogin(Action<IApiClient>? onConnected = null)
    {
        var window = new LoginWindow(onConnected);
        Track(window);
        window.Activate();
    }

    public static void ShowMainWindow(IApiClient api)
    {
        var window = new MainWindow((ApiClient)api);
        Track(window);
        window.Activate();
    }
}
