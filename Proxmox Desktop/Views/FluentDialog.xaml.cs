using System.Windows;
using Wpf.Ui.Common;
using Wpf.Ui.Controls;

namespace ProxmoxDesktop.Views;

public partial class FluentDialog : UiWindow
{
    public FluentDialog(Window owner, string heading, string message, bool confirm = false, bool destructive = false)
    {
        InitializeComponent();
        Owner = owner;
        Heading.Text = heading;
        Message.Text = message;
        CancelAction.Visibility = confirm ? Visibility.Visible : Visibility.Collapsed;
        AcceptAction.Content = confirm ? "Confirm" : "OK";
        AcceptAction.Appearance = destructive ? ControlAppearance.Danger : ControlAppearance.Primary;
        DialogIcon.Symbol = confirm ? SymbolRegular.Warning24 : SymbolRegular.Info24;
        // Keep Enter from confirming a potentially destructive operation accidentally.
        if (confirm) Loaded += (_, _) => CancelAction.Focus();
        else AcceptAction.IsDefault = true;
    }

    private void Accept_Click(object sender, RoutedEventArgs e) => DialogResult = true;
}
