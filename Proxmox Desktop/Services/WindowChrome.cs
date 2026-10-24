using System.IO;
using Microsoft.UI.Xaml;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;

namespace ProxmoxDesktop.Services;

public static class WindowChrome
{
    public static void Apply(Window window, FrameworkElement dragRegion, int width, int height)
    {
        window.ExtendsContentIntoTitleBar = true;
        window.SetTitleBar(dragRegion);
        window.SystemBackdrop = new MicaBackdrop();
        var display = DisplayArea.GetFromWindowId(window.AppWindow.Id, DisplayAreaFallback.Nearest);
        var area = display.WorkArea;
        var actualWidth = Math.Min(width, Math.Max(320, area.Width - 32));
        var actualHeight = Math.Min(height, Math.Max(400, area.Height - 32));
        window.AppWindow.MoveAndResize(new RectInt32(
            area.X + (area.Width - actualWidth) / 2,
            area.Y + (area.Height - actualHeight) / 2, actualWidth, actualHeight));
        var icon = Path.Combine(AppContext.BaseDirectory, "Assets", "App.ico");
        if (File.Exists(icon)) window.AppWindow.SetIcon(icon);
        window.AppWindow.TitleBar.ButtonBackgroundColor = Windows.UI.Color.FromArgb(0, 0, 0, 0);
        window.AppWindow.TitleBar.ButtonInactiveBackgroundColor = Windows.UI.Color.FromArgb(0, 0, 0, 0);
        void UpdateCaptionInsets() => dragRegion.Margin = new Thickness(0, 0, Math.Max(140, window.AppWindow.TitleBar.RightInset), 0);
        window.AppWindow.Changed += (_, _) => UpdateCaptionInsets();
        UpdateCaptionInsets();
    }
}
