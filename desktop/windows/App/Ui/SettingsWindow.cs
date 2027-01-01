using Hearth.Desktop.Icons;
using Hearth.Desktop.Logic;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Hearth.Desktop.Ui;

/// <summary>The Settings window's pages.</summary>
internal enum SettingsPage
{
    /// <summary>The accounts, Sign out, Add account.</summary>
    Account,
    /// <summary>Selective sync.</summary>
    Folders,
    /// <summary>Transfer limits.</summary>
    Network,
    /// <summary>Start at sign-in, notifications, version.</summary>
    General,
}

/// <summary>
/// Settings in Windows 11's Settings manner (docs/plans/desktop.md,
/// section 3.5): Mica, the navigation pane at the left, each page a large
/// title over cards of rows with their controls at the end. Closing it
/// ends it (as the main window: nothing kept while unseen).
/// </summary>
internal sealed class SettingsWindow : Window
{
    private readonly NavigationView nav;
    private readonly Pages pages;

    /// <summary>The view models and actions the pages need.</summary>
    public sealed record Pages(AccountsViewModel Accounts, FoldersViewModel Folders, NetworkViewModel Network, GeneralViewModel General, Func<string?> CurrentAccount, Action AddAccount);

    /// <summary>The window over <paramref name="pages"/>; <see cref="Show"/> opens it.</summary>
    public SettingsWindow(Pages pages)
    {
        this.pages = pages;
        Title = "Settings - Hearth";
        SystemBackdrop = new MicaBackdrop();
        ExtendsContentIntoTitleBar = true;
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon("Assets/Hearth.ico");
        var titleBar = new Grid { Height = 48, Padding = new Thickness(16, 0, 0, 0) };
        var caption = Kit.Caption("Settings");
        caption.VerticalAlignment = VerticalAlignment.Center;
        titleBar.Children.Add(caption);
        nav = new NavigationView
        {
            PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
            IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
            IsSettingsVisible = false,
            IsPaneToggleButtonVisible = false,
            OpenPaneLength = 240 * Kit.TextGrowth(0.25),
            IsTitleBarAutoPaddingEnabled = false,
        };
        foreach (var (page, icon) in new[] { (SettingsPage.Account, FluentIcons.Person), (SettingsPage.Folders, FluentIcons.Folder), (SettingsPage.Network, FluentIcons.TopSpeed), (SettingsPage.General, FluentIcons.Settings) })
        {
            nav.MenuItems.Add(new NavigationViewItem { Content = page.ToString(), Icon = Kit.Icon(icon, 16), Tag = page });
        }
        nav.SelectionChanged += (_, e) =>
        {
            if (e.SelectedItem is NavigationViewItem { Tag: SettingsPage p })
            {
                Open(p);
            }
        };
        var root = new Grid();
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.Children.Add(titleBar);
        Grid.SetRow(nav, 1);
        root.Children.Add(nav);
        Content = root;
        SetTitleBar(titleBar);
        nav.ActualThemeChanged += (_, _) => Open(Shown);
    }

    /// <summary>The page shown.</summary>
    public SettingsPage Shown { get; private set; }

    /// <summary>Shows the window on <paramref name="page"/>.</summary>
    public void Show(SettingsPage page)
    {
        var scale = Platform.Native.GetDpiForWindow(Microsoft.UI.Win32Interop.GetWindowFromWindowId(AppWindow.Id)) / 96.0;
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        AppWindow.Resize(new Windows.Graphics.SizeInt32(
            Math.Min((int)(900 * Kit.TextGrowth(0.5) * scale), area.Width),
            Math.Min((int)(640 * Kit.TextGrowth(1 / 3.0) * scale), area.Height)));
        AppWindow.Move(new Windows.Graphics.PointInt32(area.X + (area.Width - AppWindow.Size.Width) / 2, area.Y + (area.Height - AppWindow.Size.Height) / 2));
        nav.SelectedItem = nav.MenuItems.OfType<NavigationViewItem>().First(i => (SettingsPage)i.Tag == page);
        Open(page);
        AppWindow.Show(true);
        Activate();
    }

    private void Open(SettingsPage page)
    {
        Shown = page;
        UIElement body = page switch
        {
            SettingsPage.Account => AccountPage(),
            SettingsPage.Folders => FoldersPage(),
            SettingsPage.Network => NetworkPage(),
            _ => GeneralPage(),
        };
        nav.Content = PageFrame.Of(page.ToString(), body, 1000);
    }

    private UIElement AccountPage()
    {
        var vm = pages.Accounts;
        var body = new StackPanel { Spacing = 4 };
        var error = Kit.Bar(InfoBarSeverity.Error);
        body.Children.Add(error);
        var list = new StackPanel { Spacing = 4 };
        body.Children.Add(list);
        void Draw()
        {
            list.Children.Clear();
            foreach (var a in vm.Items)
            {
                var signOut = Kit.Button(FluentIcons.SignOut, "Sign out", () => _ = vm.SignOutAsync(a));
                list.Children.Add(Kit.SettingsRow(FluentIcons.Person, a.User, a.Server, signOut));
                list.Children.Add(Kit.SettingsRow(FluentIcons.Laptop, "Device name", null, Kit.Text(a.Device, brush: "TextFillColorSecondaryBrush")));
                var folder = Kit.Text(a.Folder, brush: "TextFillColorSecondaryBrush");
                folder.MaxWidth = 360;
                list.Children.Add(Kit.SettingsRow(FluentIcons.Folder, "Folder", null, folder));
                var gap = new Border { Height = 12 };
                list.Children.Add(gap);
            }
        }
        Kit.Changes(list, vm.Items, Draw);
        Draw();
        vm.AskAfterFailure = async why =>
        {
            var ask = new ContentDialog
            {
                XamlRoot = Content.XamlRoot,
                Title = "Sign out failed",
                Content = why + "\n\nThe files stay in the folder. The device can still be removed in Hearth's Settings, under Devices.",
                PrimaryButtonText = "Try again",
                SecondaryButtonText = "Remove from this computer",
                SecondaryButtonStyle = WrappingButton(),
                CloseButtonText = "Cancel",
                DefaultButton = ContentDialogButton.Close,
            };
            return await ask.ShowAsync() switch
            {
                ContentDialogResult.Primary => AfterFailedSignOut.TryAgain,
                ContentDialogResult.Secondary => AfterFailedSignOut.Remove,
                _ => AfterFailedSignOut.Cancel,
            };
        };
        body.Children.Add(Kit.SettingsRow(FluentIcons.Add, "Add account", null, Kit.Button("Add", pages.AddAccount)));
        Kit.Watch(error, vm, () =>
        {
            error.Title = vm.Error ?? "";
            error.IsOpen = vm.HasError;
        });
        return body;
    }

    /// <summary>A dialog's button whose words take a second line where one is too short for them.</summary>
    private static Style WrappingButton() => new(typeof(Button))
    {
        BasedOn = (Style)Application.Current.Resources["DefaultButtonStyle"],
        Setters =
        {
            new Setter(ContentControl.ContentTemplateProperty, Microsoft.UI.Xaml.Markup.XamlReader.Load(
                "<DataTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'>" +
                "<TextBlock Text='{Binding}' TextWrapping='Wrap' TextAlignment='Center'/></DataTemplate>")),
        },
    };

    private UIElement FoldersPage()
    {
        var vm = pages.Folders;
        var body = new StackPanel { Spacing = 8 };
        var error = Kit.Bar(InfoBarSeverity.Error);
        body.Children.Add(error);
        var tree = new TreeView { SelectionMode = TreeViewSelectionMode.None, CanDragItems = false, CanReorderItems = false, ItemTemplate = NodeTemplate };
        Kit.AutomationName(tree, "Folders");
        body.Children.Add(Kit.Card(tree, new Thickness(4, 8, 4, 8)));
        void Draw()
        {
            tree.RootNodes.Clear();
            foreach (var n in vm.Roots)
            {
                tree.RootNodes.Add(Node(n));
            }
        }
        Kit.Changes(tree, vm.Roots, Draw);
        Draw();
        Kit.Watch(error, vm, () =>
        {
            error.Title = vm.Error ?? "";
            error.IsOpen = vm.HasError;
        }, nameof(vm.Error));
        if (pages.CurrentAccount() is { } id)
        {
            _ = vm.LoadAsync(id);
        }
        return body;
    }

    /// <summary>
    /// Each node's row shows the node's Content (the check built below):
    /// without a template the tree prints the node's type name. TreeViewNode
    /// is WinUI's own type, so {Binding} reads it without generated metadata.
    /// </summary>
    private static readonly DataTemplate NodeTemplate = (DataTemplate)Microsoft.UI.Xaml.Markup.XamlReader.Load(
        "<DataTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'>" +
        "<TreeViewItem Content='{Binding Content}' IsExpanded='{Binding IsExpanded, Mode=TwoWay}'/></DataTemplate>");

    /// <summary>A tree node holding the folder's check, name and note.</summary>
    private static TreeViewNode Node(FolderNode n)
    {
        // Content centred on the box (the template's default sets text, not
        // an icon and text, on the box's line).
        var check = new CheckBox { MinWidth = 0, Padding = new Thickness(8, 0, 0, 0), VerticalContentAlignment = VerticalAlignment.Center };
        var name = new TextBlock { Text = n.Name, VerticalAlignment = VerticalAlignment.Center };
        var note = Kit.Caption("");
        note.VerticalAlignment = VerticalAlignment.Center;
        note.Margin = new Thickness(12, 0, 0, 0);
        check.Content = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center, Children = { Kit.Icon(FluentIcons.Folder, 16), new Border { Width = 8 }, name, note } };
        Kit.AutomationName(check, n.Path);
        var node = new TreeViewNode { Content = check, IsExpanded = true };
        foreach (var c in n.Children)
        {
            node.Children.Add(Node(c));
        }
        Kit.Watch(check, n, () =>
        {
            check.IsChecked = n.IsChecked;
            check.IsEnabled = n.IsEnabled;
            note.Text = n.Note;
        });
        check.Click += (_, _) => n.IsChecked = check.IsChecked == true;
        Kit.Changes(check, n.Children, () =>
        {
            node.Children.Clear();
            foreach (var c in n.Children)
            {
                node.Children.Add(Node(c));
            }
        });
        return node;
    }

    private UIElement NetworkPage()
    {
        var vm = pages.Network;
        var body = new StackPanel { Spacing = 4 };
        var error = Kit.Bar(InfoBarSeverity.Error);
        body.Children.Add(error);
        body.Children.Add(LimitRows(FluentIcons.ArrowUpload, "Upload rate", () => vm.UploadLimited, v => vm.UploadLimited = v, () => vm.UploadRate, v => vm.UploadRate = v, vm));
        body.Children.Add(new Border { Height = 8 });
        body.Children.Add(LimitRows(FluentIcons.ArrowDownload, "Download rate", () => vm.DownloadLimited, v => vm.DownloadLimited = v, () => vm.DownloadRate, v => vm.DownloadRate = v, vm));
        Kit.Watch(error, vm, () =>
        {
            error.Title = vm.Error ?? "";
            error.IsOpen = vm.HasError;
        }, nameof(vm.Error));
        _ = vm.LoadAsync();
        return body;
    }

    private static UIElement LimitRows(string icon, string title, Func<bool> limited, Action<bool> setLimited, Func<double> rate, Action<double> setRate, NetworkViewModel vm)
    {
        var choice = new ComboBox { MinWidth = 160, Items = { "Don't limit", "Limit to" } };
        Kit.AutomationName(choice, title);
        var number = new NumberBox { Minimum = 1, Maximum = 1_000_000, SmallChange = 10, LargeChange = 100, SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Compact, MinWidth = 160 };
        Kit.AutomationName(number, $"{title} in KB/s");
        var rateRow = Kit.SettingsRow(null, "KB/s", null, number);
        rateRow.Margin = new Thickness(0, 2, 0, 0);
        var column = new StackPanel { Spacing = 2, Children = { Kit.SettingsRow(icon, title, null, choice), rateRow } };
        Kit.Watch(column, vm, () =>
        {
            choice.SelectedIndex = limited() ? 1 : 0;
            rateRow.Visibility = limited() ? Visibility.Visible : Visibility.Collapsed;
            if (!number.Value.Equals(rate()))
            {
                number.Value = rate();
            }
        });
        choice.SelectionChanged += (_, _) => setLimited(choice.SelectedIndex == 1);
        number.ValueChanged += (_, e) => setRate(e.NewValue);
        return column;
    }

    private UIElement GeneralPage()
    {
        var vm = pages.General;
        var body = new StackPanel { Spacing = 4 };
        var error = Kit.Bar(InfoBarSeverity.Warning);
        body.Children.Add(error);
        var start = new ToggleSwitch { MinWidth = 0, OnContent = "On", OffContent = "Off" };
        Kit.AutomationName(start, "Start at sign-in");
        var notify = new ToggleSwitch { MinWidth = 0, OnContent = "On", OffContent = "Off" };
        Kit.AutomationName(notify, "Notifications");
        body.Children.Add(Kit.SettingsRow(FluentIcons.PlayCircle, "Start at sign-in", null, start));
        body.Children.Add(Kit.SettingsRow(FluentIcons.Info, "Notifications", null, notify));
        body.Children.Add(Kit.Heading("About"));
        body.Children.Add(Kit.SettingsRow(FluentIcons.Info, "Hearth", vm.Version, null));
        Kit.Watch(body, vm, () =>
        {
            start.IsOn = vm.StartAtLogin;
            notify.IsOn = vm.Notifications;
            error.Title = vm.Error ?? "";
            error.IsOpen = vm.HasError;
        });
        start.Toggled += (_, _) => vm.StartAtLogin = start.IsOn;
        notify.Toggled += (_, _) => vm.Notifications = notify.IsOn;
        _ = vm.LoadAsync();
        return body;
    }
}
