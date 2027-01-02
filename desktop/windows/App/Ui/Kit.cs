using System.Collections.Specialized;
using System.ComponentModel;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;

namespace Hearth.Desktop.Ui;

/// <summary>
/// The app's building blocks in Fluent 2's terms: the type ramp's styles,
/// the theme's brushes, icons from the generated path data, cards and
/// settings rows as Windows 11's Settings draws them. The UI is written in
/// C#, so these stand where XAML's styles would. Brushes are looked up in
/// the theme in force; each window builds its content again when the theme
/// changes (<see cref="Themed"/>).
/// </summary>
internal static class Kit
{
    /// <summary>A resource of the app's theme dictionaries (WinUI's and Hearth's accent).</summary>
    public static T Res<T>(string key) => (T)Application.Current.Resources[key];

    /// <summary>A brush of the theme: "TextFillColorSecondaryBrush" and the like.</summary>
    public static Brush Brush(string key) => Res<Brush>(key);

    /// <summary>Text in one of the type ramp's styles ("BodyTextBlockStyle"...).</summary>
    public static TextBlock Text(string text, string style = "BodyTextBlockStyle", string? brush = null)
    {
        // One line, shortened at the end (the ramp's styles wrap): rows keep
        // their height at any text size; Wrapped is the exception.
        var t = new TextBlock { Text = text, Style = Res<Style>(style), TextWrapping = TextWrapping.NoWrap, TextTrimming = TextTrimming.CharacterEllipsis };
        if (brush is not null)
        {
            t.Foreground = Brush(brush);
        }
        return t;
    }

    /// <summary>Secondary text in Caption (12 px).</summary>
    public static TextBlock Caption(string text) => Text(text, "CaptionTextBlockStyle", "TextFillColorSecondaryBrush");

    /// <summary>Body text that wraps.</summary>
    public static TextBlock Wrapped(string text, string? brush = null)
    {
        var t = Text(text, brush: brush);
        t.TextWrapping = TextWrapping.WrapWholeWords;
        t.TextTrimming = TextTrimming.None;
        return t;
    }

    /// <summary>
    /// A Fluent System Icon (20 px design) drawn at <paramref name="size"/>
    /// px (larger with larger text) in the text colour, or in <paramref name="brush"/>.
    /// </summary>
    public static PathIcon Icon(string data, double size = 16, string? brush = null)
    {
        // A geometry belongs to one element: each icon parses its own (a
        // converted string is cached and shared, and a shared geometry
        // draws in one place only).
        size *= TextGrowth(0.5);
        var icon = (PathIcon)XamlReader.Load($"<PathIcon xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' Data='{data}'/>");
        // The paths are drawn for 20 px; other sizes scale them. At 20 the
        // geometry keeps no transform: an identity ScaleTransform left every
        // 20 px icon blank on Windows (seen in the screenshot runs).
        if (size != 20)
        {
            icon.Data.Transform = new ScaleTransform { ScaleX = size / 20, ScaleY = size / 20 };
        }
        icon.Width = size;
        icon.Height = size;
        if (brush is not null)
        {
            icon.Foreground = Brush(brush);
        }
        return icon;
    }

    /// <summary>A row of an icon and a label, as a button's content.</summary>
    public static StackPanel IconLabel(string icon, string label, double size = 16) => new()
    {
        Orientation = Orientation.Horizontal,
        Spacing = 8,
        Children = { Icon(icon, size), new TextBlock { Text = label, VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis } },
    };

    /// <summary>A button with an icon and a label.</summary>
    public static Button Button(string icon, string label, Action click, bool accent = false)
    {
        var b = new Button { Content = IconLabel(icon, label) };
        // A panel as content gives a button no name of its own.
        AutomationName(b, label);
        if (accent)
        {
            b.Style = Res<Style>("AccentButtonStyle");
        }
        b.Click += (_, _) => click();
        return b;
    }

    /// <summary>A plain text button (the accent's when <paramref name="accent"/>).</summary>
    public static Button Button(string label, Action click, bool accent = false)
    {
        var b = new Button { Content = label };
        if (accent)
        {
            b.Style = Res<Style>("AccentButtonStyle");
        }
        b.Click += (_, _) => click();
        return b;
    }

    /// <summary>A borderless icon button with its name as tooltip and for screen readers.</summary>
    public static Button IconButton(string icon, string name, Action click)
    {
        var b = new Button
        {
            Content = Icon(icon, 16),
            Style = Res<Style>("SubtleButtonStyle"),
            Padding = new Thickness(8),
        };
        ToolTipService.SetToolTip(b, name);
        AutomationName(b, name);
        b.Click += (_, _) => click();
        return b;
    }

    /// <summary>Names an element for screen readers and UI tests.</summary>
    public static T AutomationName<T>(T element, string name) where T : DependencyObject
    {
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(element, name);
        return element;
    }

    /// <summary>A card: the card fill, its hairline stroke, Fluent's 8 px corners.</summary>
    public static Border Card(UIElement child, Thickness? padding = null) => new()
    {
        Background = Brush("CardBackgroundFillColorDefaultBrush"),
        BorderBrush = Brush("CardStrokeColorDefaultBrush"),
        BorderThickness = new Thickness(1),
        CornerRadius = new CornerRadius(8),
        Padding = padding ?? new Thickness(16),
        Child = child,
    };

    /// <summary>
    /// A row of Windows 11's Settings: an icon, a title and its secondary
    /// line, and the control at the end, on a card of its own.
    /// </summary>
    public static Border SettingsRow(string? icon, string title, string? detail, UIElement? control)
    {
        var grid = new Grid { ColumnSpacing = 16, MinHeight = 36 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        if (icon is not null)
        {
            var i = Icon(icon, 20);
            i.VerticalAlignment = VerticalAlignment.Center;
            grid.Children.Add(i);
        }
        var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(Text(title));
        if (detail is not null)
        {
            var line = Caption(detail);
            line.TextWrapping = TextWrapping.WrapWholeWords;
            texts.Children.Add(line);
        }
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);
        if (control is not null)
        {
            if (control is FrameworkElement f)
            {
                f.VerticalAlignment = VerticalAlignment.Center;
            }
            Grid.SetColumn((FrameworkElement)control, 2);
            grid.Children.Add(control);
        }
        return Card(grid, new Thickness(16, 12, 16, 12));
    }

    /// <summary>A section's heading above a group of rows (BodyStrong, as Settings' groups).</summary>
    public static TextBlock Heading(string text)
    {
        var t = Text(text, "BodyStrongTextBlockStyle");
        t.Margin = new Thickness(2, 12, 0, 4);
        return t;
    }

    /// <summary>
    /// Calls <paramref name="apply"/> now and whenever <paramref name="source"/>
    /// raises a change of one of <paramref name="names"/> (none: any), while
    /// <paramref name="owner"/> is in a window: the view models outlive the
    /// pages, so a page that leaves lets go of them.
    /// </summary>
    public static void Watch(FrameworkElement owner, INotifyPropertyChanged source, Action apply, params string[] names)
    {
        void Changed(object? sender, PropertyChangedEventArgs e)
        {
            if (names.Length == 0 || names.Contains(e.PropertyName))
            {
                apply();
            }
        }
        apply();
        While(owner, () => source.PropertyChanged += Changed, () => source.PropertyChanged -= Changed, apply);
    }

    /// <summary>
    /// Calls <paramref name="draw"/> after <paramref name="list"/> changes,
    /// while <paramref name="owner"/> is shown: once per batch (a refresh
    /// moves, adds and removes rows one event at a time; the list is drawn
    /// again once, when the dispatcher next turns, not once per event).
    /// </summary>
    public static void Changes(FrameworkElement owner, INotifyCollectionChanged list, Action draw)
    {
        var pending = false;
        void Changed(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (pending)
            {
                return;
            }
            pending = true;
            owner.DispatcherQueue.TryEnqueue(() =>
            {
                pending = false;
                draw();
            });
        }
        While(owner, () => list.CollectionChanged += Changed, () => list.CollectionChanged -= Changed, draw);
    }

    /// <summary>
    /// Holds a subscription from now and again each time <paramref name="owner"/>
    /// is loaded (bringing it up to date with <paramref name="refresh"/>), and
    /// drops it when it is unloaded.
    /// </summary>
    private static void While(FrameworkElement owner, Action subscribe, Action unsubscribe, Action refresh)
    {
        var held = true;
        subscribe();
        owner.Loaded += (_, _) =>
        {
            if (!held)
            {
                held = true;
                subscribe();
                refresh();
            }
        };
        owner.Unloaded += (_, _) =>
        {
            if (held)
            {
                held = false;
                unsubscribe();
            }
        };
    }

    /// <summary>An InfoBar of <paramref name="severity"/>, shown by the caller.</summary>
    public static InfoBar Bar(InfoBarSeverity severity) => new() { Severity = severity, IsClosable = false, IsOpen = false };

    /// <summary>
    /// Builds <paramref name="build"/> into <paramref name="host"/> and again
    /// whenever the theme changes, so every brush is the new theme's.
    /// </summary>
    public static void Themed(ContentControl host, Func<UIElement> build)
    {
        host.Content = build();
        host.ActualThemeChanged += (_, _) => host.Content = build();
    }

    private static readonly Windows.UI.ViewManagement.UISettings Ui = new();

    /// <summary>
    /// How much a window or column grows with Windows' text size
    /// (Accessibility, Text size): <paramref name="share"/> of the text's
    /// own growth, so at 225 % text a share of one half makes it 1.6 times
    /// as wide. Icons grow by half too; margins do not.
    /// </summary>
    public static double TextGrowth(double share) => 1 + (Ui.TextScaleFactor - 1) * share;

    /// <summary>A bold weight for emphasis inside a line.</summary>
    public static readonly Windows.UI.Text.FontWeight SemiBold = FontWeights.SemiBold;
}
