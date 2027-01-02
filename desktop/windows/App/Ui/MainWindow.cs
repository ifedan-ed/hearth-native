using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Hearth.Desktop.Ui;

/// <summary>
/// The app's window for sign-in, needs attention and conflicts: Mica, the
/// content drawn into the title bar's area (Windows 11's look), one page
/// at a time. Closing it ends the window and frees what it drew (the app
/// lives in the tray and makes a new one when asked: the 60 MB idle
/// budget counts what a hidden window keeps).
/// </summary>
internal sealed class MainWindow : Window
{
    private readonly ContentControl page = new() { HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch };
    private readonly TextBlock caption;

    /// <summary>A window with nothing in it yet (<see cref="Show"/> puts a page in).</summary>
    public MainWindow()
    {
        Title = "Hearth";
        SystemBackdrop = new MicaBackdrop();
        ExtendsContentIntoTitleBar = true;
        // Caption buttons as tall as the title bar below (48 px).
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon("Assets/Hearth.ico");
        if (AppWindow.Presenter is OverlappedPresenter p)
        {
            p.IsMaximizable = false;
        }
        var titleBar = new Grid { Height = 48, Padding = new Thickness(16, 0, 0, 0) };
        caption = Kit.Caption("Hearth");
        caption.VerticalAlignment = VerticalAlignment.Center;
        var mark = new Image
        {
            Source = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri(Path.Combine(AppContext.BaseDirectory, "Assets", "Square44x44Logo.png"))),
            Width = 16,
            Height = 16,
            VerticalAlignment = VerticalAlignment.Center,
        };
        titleBar.Children.Add(new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12, Children = { mark, caption } });
        var root = new Grid();
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.Children.Add(titleBar);
        Grid.SetRow(page, 1);
        root.Children.Add(page);
        Content = root;
        SetTitleBar(titleBar);
    }

    /// <summary>The page shown.</summary>
    public UIElement? Page => page.Content as UIElement;

    /// <summary>
    /// Shows <paramref name="content"/> at <paramref name="width"/> x
    /// <paramref name="height"/> effective pixels at 100 % text, larger with
    /// larger text (as the panel), within the screen's work area.
    /// </summary>
    public void Show(string title, Func<UIElement> content, double width, double height)
    {
        Title = title == "Hearth" ? "Hearth" : $"{title} - Hearth";
        caption.Text = Title;
        Kit.Themed(page, content);
        var scale = Platform.Native.GetDpiForWindow(Microsoft.UI.Win32Interop.GetWindowFromWindowId(AppWindow.Id)) / 96.0;
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        AppWindow.Resize(new Windows.Graphics.SizeInt32(
            Math.Min((int)(width * Kit.TextGrowth(0.5) * scale), area.Width),
            Math.Min((int)(height * Kit.TextGrowth(1 / 3.0) * scale), area.Height)));
        Center();
        AppWindow.Show(true);
        Activate();
    }

    private void Center()
    {
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        var size = AppWindow.Size;
        AppWindow.Move(new Windows.Graphics.PointInt32(area.X + (area.Width - size.Width) / 2, area.Y + (area.Height - size.Height) / 2));
    }
}

/// <summary>A page's frame: a column of a readable width with the page's title.</summary>
internal static class PageFrame
{
    /// <summary>A scrolling column with <paramref name="title"/> over <paramref name="body"/>.</summary>
    public static UIElement Of(string? title, UIElement body, double maxWidth = 640)
    {
        var column = new StackPanel { Spacing = 8, MaxWidth = maxWidth * Kit.TextGrowth(0.5), Padding = new Thickness(24, 4, 24, 24), HorizontalAlignment = HorizontalAlignment.Stretch };
        if (title is not null)
        {
            var t = Kit.Text(title, "TitleTextBlockStyle");
            t.Margin = new Thickness(0, 0, 0, 12);
            column.Children.Add(t);
        }
        column.Children.Add(body);
        return new ScrollViewer { Content = column, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
    }

    /// <summary>A transparent brush (rows' resting background).</summary>
    public static Brush Clear => new SolidColorBrush(Microsoft.UI.Colors.Transparent);
}
