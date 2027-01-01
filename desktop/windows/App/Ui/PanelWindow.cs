using Hearth.Desktop.Core.Types;
using Hearth.Desktop.Icons;
using Hearth.Desktop.Logic;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using static Hearth.Desktop.Platform.Native;

namespace Hearth.Desktop.Ui;

/// <summary>
/// The tray's panel, as OneDrive's: a borderless window with rounded
/// corners and the acrylic backdrop, placed over the notification area by
/// the icon's rectangle, closed when it loses focus. Between clicks it is
/// cloaked (DWM keeps it, unseen and out of reach), never hidden or
/// closed: showing it again is an uncloak, well within the plan's 150 ms,
/// where showing a hidden window waits for its first frame to be drawn
/// again (160-200 ms on GitHub's runners).
/// </summary>
internal sealed class PanelWindow : Window
{
    /// <summary>The panel's size in effective pixels (Windows' own flyouts are 360 wide).</summary>
    public const double PanelWidth = 360, PanelHeight = 560;

    private readonly PanelViewModel vm;
    private readonly Actions actions;
    private readonly ContentControl host;
    private bool resting;
    private DateTime hiddenAt;
    private bool shown;

    /// <summary>What the panel's buttons ask of the app.</summary>
    public sealed record Actions(Action Attention, Action Conflicts, Action Settings, Action Quit, Action SignIn);

    /// <summary>The panel over <paramref name="vm"/>.</summary>
    public PanelWindow(PanelViewModel vm, Actions actions)
    {
        this.vm = vm;
        this.actions = actions;
        Title = "Hearth";
        SystemBackdrop = new DesktopAcrylicBackdrop();
        var presenter = OverlappedPresenter.Create();
        presenter.SetBorderAndTitleBar(true, false);
        presenter.IsResizable = false;
        presenter.IsMaximizable = false;
        presenter.IsMinimizable = false;
        presenter.IsAlwaysOnTop = true;
        AppWindow.SetPresenter(presenter);
        AppWindow.IsShownInSwitchers = false;
        AppWindow.SetIcon("Assets/Hearth.ico");
        host = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch };
        Kit.Themed(host, Build);
        Content = host;
        Activated += (_, e) =>
        {
            if (e.WindowActivationState == WindowActivationState.Deactivated && IsOpen && !StayOpen)
            {
                Hide();
            }
        };
    }

    /// <summary>
    /// Kept open when another window comes to the front (the screenshot
    /// run, whose runner may not give it the focus); false in use.
    /// </summary>
    public bool StayOpen { get; set; }

    /// <summary>After each show, once the panel is on the screen.</summary>
    public event Action? Shown;

    /// <summary>Whether the panel is on the screen.</summary>
    public bool IsOpen { get; private set; }

    /// <summary>Whether it was hidden this instant by a click elsewhere (the tray icon's own click must not open it again).</summary>
    public bool JustHidden => DateTime.UtcNow - hiddenAt < TimeSpan.FromMilliseconds(300);

    /// <summary>Shows it over the icon's rectangle (pixels; null: the work area's corner).</summary>
    public void ShowAt(RECT? icon)
    {
        var hwnd = Microsoft.UI.Win32Interop.GetWindowFromWindowId(AppWindow.Id);
        var scale = GetDpiForWindow(hwnd) / 96.0;
        // Larger text (Accessibility, Text size) widens and lengthens the
        // panel by half and a third of the growth, so rows keep one line.
        var w = (int)Math.Round(PanelWidth * Kit.TextGrowth(0.65) * scale);
        var h = (int)Math.Round(PanelHeight * Kit.TextGrowth(1 / 3.0) * scale);
        var anchor = icon is { } r ? new POINT { X = (r.Left + r.Right) / 2, Y = (r.Top + r.Bottom) / 2 } : new POINT { X = int.MaxValue / 2, Y = int.MaxValue / 2 };
        var info = new MONITORINFO { cbSize = System.Runtime.InteropServices.Marshal.SizeOf<MONITORINFO>() };
        GetMonitorInfoW(MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST), ref info);
        var work = info.rcWork;
        var margin = (int)Math.Round(12 * scale);
        h = Math.Min(h, work.Bottom - work.Top - 2 * margin);
        w = Math.Min(w, work.Right - work.Left - 2 * margin);
        int x, y;
        if (icon is { } i && i.Top >= work.Bottom)
        {
            // Taskbar at the bottom (the usual): over the icon.
            x = Math.Clamp(anchor.X - w / 2, work.Left + margin, work.Right - w - margin);
            y = work.Bottom - h - margin;
        }
        else if (icon is { } t && t.Bottom <= work.Top)
        {
            x = Math.Clamp(anchor.X - w / 2, work.Left + margin, work.Right - w - margin);
            y = work.Top + margin;
        }
        else if (icon is { } l && l.Right <= work.Left)
        {
            x = work.Left + margin;
            y = Math.Clamp(anchor.Y - h / 2, work.Top + margin, work.Bottom - h - margin);
        }
        else
        {
            // At the right, or the icon's place unknown: the work area's corner.
            x = work.Right - w - margin;
            y = icon is { } rr ? Math.Clamp(anchor.Y - h / 2, work.Top + margin, work.Bottom - h - margin) : work.Bottom - h - margin;
        }
        AppWindow.MoveAndResize(new Windows.Graphics.RectInt32(x, y, w, h));
        IsOpen = true;
        Reveal(hwnd);
        if (resting)
        {
            // Back from rest: DWM shows the frame it kept at once; the
            // latest status follows once the panel is up (the dispatcher's
            // next turn), not before it.
            resting = false;
            DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => vm.Live = true);
        }
    }

    /// <summary>
    /// Long hidden (the app's idle spell): the panel stops following the
    /// status (<see cref="PanelViewModel.Live"/>), so nothing redraws while
    /// it is unseen and the memory the app gave back stays given back.
    /// </summary>
    public void Rest()
    {
        if (IsOpen || resting || !shown)
        {
            return;
        }
        resting = true;
        vm.Live = false;
    }

    private void Reveal(IntPtr hwnd)
    {
        if (!shown)
        {
            shown = true;
            AppWindow.Show(true);
        }
        Cloak(hwnd, false);
        Activate();
        SetForegroundWindow(hwnd);
        Shown?.Invoke();
    }

    /// <summary>Takes it off the screen (cloaked: the window stays for the next click).</summary>
    public void Hide()
    {
        if (!IsOpen)
        {
            return;
        }
        IsOpen = false;
        hiddenAt = DateTime.UtcNow;
        Cloak(Microsoft.UI.Win32Interop.GetWindowFromWindowId(AppWindow.Id), true);
    }

    private static void Cloak(IntPtr hwnd, bool on)
    {
        var value = on ? 1 : 0;
        DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, ref value, sizeof(int));
    }

    private UIElement Build()
    {
        var root = new Grid();
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        var head = Head();
        root.Children.Add(head);

        var body = new StackPanel { Spacing = 4, Padding = new Thickness(12, 0, 12, 12) };
        body.Children.Add(Rows());
        body.Children.Add(Transfers());
        body.Children.Add(Activity());
        var scroll = new ScrollViewer { Content = body, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        Grid.SetRow(scroll, 1);
        root.Children.Add(scroll);

        var foot = Foot();
        Grid.SetRow(foot, 2);
        root.Children.Add(foot);
        return root;
    }

    /// <summary>The state line: its icon, its label, who and where; Start or Sign in when needed.</summary>
    private Grid Head()
    {
        var grid = new Grid { Padding = new Thickness(20, 20, 16, 12), ColumnSpacing = 12 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var iconHost = new ContentControl { VerticalAlignment = VerticalAlignment.Center };
        grid.Children.Add(iconHost);
        var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        var label = Kit.Text("", "SubtitleTextBlockStyle");
        var where = Kit.Caption("");
        texts.Children.Add(label);
        texts.Children.Add(where);
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);
        var start = Kit.Button("Start", () => _ = vm.StartAsync(), accent: true);
        var signIn = Kit.Button("Sign in", actions.SignIn, accent: true);
        var end = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Children = { start, signIn } };
        Grid.SetColumn(end, 2);
        grid.Children.Add(end);
        Kit.Watch(grid, vm, () =>
        {
            var (data, brush) = StateIcon(vm.State);
            iconHost.Content = Kit.Icon(data, 28, brush);
            label.Text = vm.StateLabel;
            where.Text = vm.Where;
            where.Visibility = vm.Where.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
            start.Visibility = vm.NotRunning ? Visibility.Visible : Visibility.Collapsed;
            signIn.Visibility = vm.HasAccount ? Visibility.Collapsed : Visibility.Visible;
            start.IsEnabled = !vm.Busy;
        });
        return grid;
    }

    /// <summary>The state's icon and colour: the accent only where something waits.</summary>
    internal static (string Data, string? Brush) StateIcon(TrayState state) => state switch
    {
        TrayState.UpToDate => (FluentIcons.CloudCheckmark, null),
        TrayState.Syncing => (FluentIcons.CloudSync, "AccentTextFillColorPrimaryBrush"),
        TrayState.Paused => (FluentIcons.PauseCircle, null),
        TrayState.Offline => (FluentIcons.CloudOff, null),
        TrayState.Attention => (FluentIcons.Warning, "SystemFillColorCautionBrush"),
        _ => (FluentIcons.CloudDismiss, null),
    };

    /// <summary>The attention, conflicts and recovered rows, and an action's failure.</summary>
    private StackPanel Rows()
    {
        var panel = new StackPanel { Spacing = 4 };
        var attention = Row(FluentIcons.Warning, "SystemFillColorCautionBrush", actions.Attention);
        var conflicts = Row(FluentIcons.DocumentCopy, null, actions.Conflicts);
        var recovered = Row(FluentIcons.FolderOpen, null, vm.OpenRecovered);
        var error = Kit.Bar(InfoBarSeverity.Error);
        panel.Children.Add(attention.Element);
        panel.Children.Add(conflicts.Element);
        panel.Children.Add(recovered.Element);
        panel.Children.Add(error);
        Kit.Watch(panel, vm, () =>
        {
            attention.Title.Text = vm.Attention ?? "";
            attention.Element.Visibility = vm.HasAttention ? Visibility.Visible : Visibility.Collapsed;
            conflicts.Title.Text = vm.Conflicts ?? "";
            conflicts.Element.Visibility = vm.HasConflicts ? Visibility.Visible : Visibility.Collapsed;
            recovered.Title.Text = vm.Recovered ?? "";
            recovered.Element.Visibility = vm.HasRecovered ? Visibility.Visible : Visibility.Collapsed;
            error.Title = vm.Error ?? "";
            error.IsOpen = vm.HasError;
        });
        return panel;
    }

    private static (Button Element, TextBlock Title) Row(string icon, string? brush, Action open)
    {
        var grid = new Grid { ColumnSpacing = 12 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.Children.Add(Kit.Icon(icon, 20, brush));
        var title = Kit.Text("");
        Grid.SetColumn(title, 1);
        grid.Children.Add(title);
        var chevron = Kit.Icon(FluentIcons.ChevronRight, 12, "TextFillColorSecondaryBrush");
        Grid.SetColumn(chevron, 2);
        grid.Children.Add(chevron);
        var button = new Button
        {
            Content = grid,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(12, 10, 12, 10),
        };
        button.Click += (_, _) => open();
        // The row's name is its title, which changes with the status.
        title.RegisterPropertyChangedCallback(TextBlock.TextProperty, (_, _) => Kit.AutomationName(button, title.Text));
        return (button, title);
    }

    /// <summary>The transfers in progress: name, bar, "1.2 MB of 4.2 MB".</summary>
    private StackPanel Transfers()
    {
        var panel = new StackPanel { Spacing = 2 };
        var heading = Kit.Caption("Transfers");
        heading.Margin = new Thickness(8, 12, 0, 4);
        var list = new StackPanel { Spacing = 2 };
        panel.Children.Add(heading);
        panel.Children.Add(list);
        void Draw()
        {
            list.Children.Clear();
            foreach (var t in vm.Transfers)
            {
                list.Children.Add(TransferRow(t));
            }
            panel.Visibility = vm.HasTransfers ? Visibility.Visible : Visibility.Collapsed;
        }
        Kit.Changes(panel, vm.Transfers, Draw);
        Draw();
        return panel;
    }

    private static Grid TransferRow(TransferItem t)
    {
        var grid = new Grid { Padding = new Thickness(8, 6, 8, 6), ColumnSpacing = 12 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var icon = Kit.Icon(t.Direction == Direction.Up ? FluentIcons.ArrowUpload : FluentIcons.ArrowDownload, 20, "TextFillColorSecondaryBrush");
        icon.VerticalAlignment = VerticalAlignment.Top;
        icon.Margin = new Thickness(0, 2, 0, 0);
        grid.Children.Add(icon);
        var texts = new StackPanel { Spacing = 4 };
        texts.Children.Add(Kit.Text(t.Name));
        var bar = new ProgressBar { Minimum = 0, Maximum = 100 };
        var detail = Kit.Caption("");
        texts.Children.Add(bar);
        texts.Children.Add(detail);
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);
        Kit.Watch(grid, t, () =>
        {
            bar.Value = t.Percent;
            detail.Text = $"{t.Detail} · {t.Folder}";
        });
        Kit.AutomationName(grid, t.Name);
        return grid;
    }

    /// <summary>Recent activity: name, what and where, when; Open and Show in folder.</summary>
    private StackPanel Activity()
    {
        var panel = new StackPanel { Spacing = 0 };
        var heading = Kit.Caption("Recent");
        heading.Margin = new Thickness(8, 12, 0, 4);
        var list = new StackPanel();
        panel.Children.Add(heading);
        panel.Children.Add(list);
        void Draw()
        {
            list.Children.Clear();
            foreach (var a in vm.Activity)
            {
                list.Children.Add(ActivityRow(a));
            }
            panel.Visibility = vm.HasActivity ? Visibility.Visible : Visibility.Collapsed;
        }
        Kit.Changes(panel, vm.Activity, Draw);
        Draw();
        return panel;
    }

    private Grid ActivityRow(ActivityItem a)
    {
        var grid = new Grid { Padding = new Thickness(8, 6, 4, 6), ColumnSpacing = 12, CornerRadius = new CornerRadius(4), Background = new SolidColorBrush(Colors.Transparent) };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var icon = Kit.Icon(FluentIcons.Document, 20, "TextFillColorSecondaryBrush");
        icon.VerticalAlignment = VerticalAlignment.Center;
        grid.Children.Add(icon);
        var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(Kit.Text(a.Name));
        var line = Kit.Caption("");
        texts.Children.Add(line);
        Kit.Watch(line, a, () => line.Text = $"{a.What} · {a.When}");
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center, Opacity = 0 };
        if (a.CanOpen)
        {
            buttons.Children.Add(Kit.IconButton(FluentIcons.Open, "Open", () => vm.Open(a)));
        }
        buttons.Children.Add(Kit.IconButton(FluentIcons.FolderArrowRight, "Show in folder", () => vm.ShowInFolder(a)));
        Grid.SetColumn(buttons, 2);
        grid.Children.Add(buttons);
        // The row's actions show under the pointer and with the keyboard's focus, as OneDrive's.
        grid.PointerEntered += (_, _) => { buttons.Opacity = 1; grid.Background = Kit.Brush("SubtleFillColorSecondaryBrush"); };
        grid.PointerExited += (_, _) => { buttons.Opacity = 0; grid.Background = new SolidColorBrush(Colors.Transparent); };
        buttons.GotFocus += (_, _) => buttons.Opacity = 1;
        buttons.LostFocus += (_, _) => buttons.Opacity = 0;
        grid.DoubleTapped += (_, _) =>
        {
            if (a.CanOpen)
            {
                vm.Open(a);
            }
        };
        Kit.AutomationName(grid, a.Name);
        return grid;
    }

    /// <summary>
    /// The foot: Open folder with its label (the one action most used), then
    /// icons with their names as tooltips: Open Hearth, Pause/Resume,
    /// Settings, Quit. Labels on all five do not fit 360 px.
    /// </summary>
    private Grid Foot()
    {
        var grid = new Grid
        {
            Padding = new Thickness(8),
            ColumnSpacing = 2,
            Background = Kit.Brush("LayerOnAcrylicFillColorDefaultBrush"),
            BorderBrush = Kit.Brush("DividerStrokeColorDefaultBrush"),
            BorderThickness = new Thickness(0, 1, 0, 0),
        };
        for (var i = 0; i < 5; i++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = i == 0 ? new GridLength(1, GridUnitType.Star) : GridLength.Auto });
        }
        var folder = FootButton(FluentIcons.FolderOpen, "Open folder", vm.OpenFolder);
        folder.HorizontalAlignment = HorizontalAlignment.Left;
        var hearth = Kit.IconButton(FluentIcons.Globe, "Open Hearth", vm.OpenHearth);
        var pause = Kit.IconButton(FluentIcons.PauseCircle, "Pause syncing", () => _ = vm.TogglePauseAsync());
        var settings = Kit.IconButton(FluentIcons.Settings, "Settings", actions.Settings);
        var quit = Kit.IconButton(FluentIcons.Power, "Quit Hearth", actions.Quit);
        Grid.SetColumn(hearth, 1);
        Grid.SetColumn(pause, 2);
        Grid.SetColumn(settings, 3);
        Grid.SetColumn(quit, 4);
        foreach (var b in new UIElement[] { folder, hearth, pause, settings, quit })
        {
            grid.Children.Add(b);
        }
        Kit.Watch(grid, vm, () =>
        {
            folder.IsEnabled = hearth.IsEnabled = vm.HasAccount;
            pause.IsEnabled = vm.HasAccount && !vm.NotRunning && !vm.Busy;
            pause.Content = Kit.Icon(vm.Paused ? FluentIcons.PlayCircle : FluentIcons.PauseCircle, 16);
            ToolTipService.SetToolTip(pause, vm.PauseLabel);
            Kit.AutomationName(pause, vm.PauseLabel);
        });
        return grid;
    }

    private static Button FootButton(string icon, string label, Action click)
    {
        var b = new Button { Content = Kit.IconLabel(icon, label), Style = Kit.Res<Style>("SubtleButtonStyle"), Padding = new Thickness(10, 7, 10, 7) };
        Kit.AutomationName(b, label);
        b.Click += (_, _) => click();
        return b;
    }
}
