using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using ProxmoxDesktop.Api;
using ProxmoxDesktop.Api.Models;
using Windows.Foundation;

namespace ProxmoxDesktop.Views;

public sealed partial class HistoryView : UserControl, IDisposable
{
    private ApiClient? _api;
    private MachineData? _machine;
    private CancellationTokenSource? _request;
    private IReadOnlyList<ResourceSample> _samples = [];
    private bool _disposed;
    public HistoryView() { InitializeComponent(); }
    protected override AutomationPeer OnCreateAutomationPeer() => new HistoryAutomationPeer(this);
    private sealed class HistoryAutomationPeer(HistoryView owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override string GetClassNameCore() => nameof(HistoryView);
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Pane;
        protected override bool IsControlElementCore() => true;
        protected override bool IsContentElementCore() => true;
    }
    public HistoryView(ApiClient api, MachineData machine) : this() { _api = api; _machine = machine; Loaded += async (_, _) => await LoadAsync(); }
    private async void Period_SelectionChanged(object sender, SelectionChangedEventArgs e) { if (_api is not null) await LoadAsync(); }
    private async Task LoadAsync()
    {
        if (_disposed || _api is null || _machine is null) return;
        _request?.Cancel();
        using var request = new CancellationTokenSource();
        _request = request;
        Loading.Visibility = Visibility.Visible;
        Notice.IsOpen = false;
        _samples = [];
        Draw();
        try
        {
            var period = (Period.SelectedItem as ComboBoxItem)?.Tag?.ToString() ?? "hour";
            var samples = await _api.GetHistoryAsync(_machine, period, request.Token);
            if (request.IsCancellationRequested || _disposed) return;
            _samples = samples;
            Notice.Message = "No recorded resource data for this period.";
            Notice.Severity = InfoBarSeverity.Informational;
            Notice.IsOpen = !samples.Any(s => s.CpuPercent is not null || s.MemoryPercent is not null);
            Draw();
        }
        catch (OperationCanceledException) { }
        catch (Exception ex)
        { if (!request.IsCancellationRequested && !_disposed) { Notice.Message = ex.Message; Notice.Severity = InfoBarSeverity.Error; Notice.IsOpen = true; } }
        finally { if (ReferenceEquals(_request, request)) { _request = null; if (!_disposed) Loading.Visibility = Visibility.Collapsed; } }
    }
    private void Chart_SizeChanged(object sender, SizeChangedEventArgs e) => Draw();
    private void Draw()
    {
        if (Chart is null || FromLabel is null || ToLabel is null) return;
        Chart.Children.Clear();
        FromLabel.Text = _samples.Count == 0 ? "" : _samples[0].Time.ToLocalTime().ToString("g");
        ToLabel.Text = _samples.Count == 0 ? "" : _samples[^1].Time.ToLocalTime().ToString("g");
        var width = Chart.ActualWidth;
        if (width <= 0) return;
        foreach (var percent in new[] { 0, 25, 50, 75, 100 })
            Chart.Children.Add(new Line { X1 = 0, X2 = width, Y1 = 200 - percent * 2, Y2 = 200 - percent * 2, Stroke = new SolidColorBrush(Colors.DimGray), StrokeThickness = .5 });
        if (_samples.Count < 2) return;
        var start = _samples[0].Time;
        var duration = (_samples[^1].Time - start).TotalSeconds;
        if (duration <= 0) return;
        Plot(s => s.CpuPercent, ColorHelper.FromArgb(255, 73, 197, 248));
        Plot(s => s.MemoryPercent, ColorHelper.FromArgb(255, 201, 156, 255));
        void Plot(Func<ResourceSample, double?> value, Windows.UI.Color color)
        {
            Polyline? line = null;
            foreach (var sample in _samples)
            {
                if (value(sample) is not { } percent) { line = null; continue; }
                if (line is null) { line = new Polyline { Stroke = new SolidColorBrush(color), StrokeThickness = 2 }; Chart.Children.Add(line); }
                line.Points.Add(new Point((sample.Time - start).TotalSeconds / duration * width, 200 - percent * 2));
            }
        }
    }
    public void Dispose() { _disposed = true; _request?.Cancel(); }
}
