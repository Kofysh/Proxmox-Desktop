using Microsoft.UI.Xaml;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Views;

namespace ProxmoxDesktop;

public partial class App : Application
{
    private static readonly HashSet<Window> Windows = [];
    public App()
    {
        UnhandledException += (_, args) => RecordStartupFailure(args.Exception, args.Message);
        try { InitializeComponent(); }
        catch (Exception ex) { RecordStartupFailure(ex); throw; }
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        try
        {
            WriteStartupDiagnostic($"Application resource entries: {Resources.Count}; merged dictionaries: {Resources.MergedDictionaries.Count}; converters available: {Resources.ContainsKey("Not")}");
            OpenLogin();
        }
        catch (Exception ex) { RecordStartupFailure(ex); throw; }
    }

    // Only enabled by the isolated CI smoke test. No credentials are submitted in that test.
    private static void RecordStartupFailure(Exception exception, string? nativeMessage = null)
    {
        WriteStartupDiagnostic($"{nativeMessage}\n{exception}");
    }

    private static void WriteStartupDiagnostic(string message)
    {
        var path = Environment.GetEnvironmentVariable("PROXMOX_STARTUP_LOG");
        if (string.IsNullOrWhiteSpace(path)) return;
        try { System.IO.File.AppendAllText(path, message + "\n"); }
        catch { }
    }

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
