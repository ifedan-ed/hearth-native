using Hearth.Desktop.Core.Types;
using Hearth.Desktop.Logic;
using Hearth.Desktop.Platform;
using Hearth.Desktop.Ui;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Hub = Hearth.Desktop.Logic.Hub;
using Microsoft.UI.Xaml.Markup;
using Microsoft.Windows.AppNotifications;
using Microsoft.Windows.AppNotifications.Builder;
using Windows.UI;

namespace Hearth.Desktop;

/// <summary>
/// The app: the tray icon, the panel, the main window (sign-in, needs
/// attention, conflicts) and Settings over one <see cref="Hub"/>, asked
/// again every 2 s while a window is open and every 10 s otherwise. The
/// windows are made on first use and then kept hidden, so a click shows
/// them at once; nothing is built at start that the tray does not need.
/// </summary>
internal sealed partial class App : Application, IXamlMetadataProvider
{
    private static readonly TimeSpan Often = TimeSpan.FromSeconds(2), Seldom = TimeSpan.FromSeconds(10);

    // WinUI's controls resolve their own types through this provider; an app
    // with XAML files gets it generated, this one passes it on itself.
    private readonly Microsoft.UI.Xaml.XamlTypeInfo.XamlControlsXamlMetaDataProvider controls = new();
    private readonly bool background;
    private DispatcherQueue queue = null!;
    private DispatcherQueueTimer timer = null!;
    private Hub hub = null!;
    private Shell shell = null!;
    private TrayIcon tray = null!;
    private PanelViewModel panelVm = null!;
    private PanelWindow? panel;
    private MainWindow? main;
    private SettingsWindow? settings;
    private Settings? saved;
    private string? lastAttention, lastConflicts;

    /// <summary>The app; <paramref name="background"/> when started at sign-in (to the tray only).</summary>
    public App(bool background)
    {
        this.background = background;
    }

    /// <summary>Where the app's state lives and the service program it starts (test builds: from the environment).</summary>
    internal static (string Config, string Program) Places()
    {
#if HEARTH_TEST_SEAMS
        static string Required(string name) =>
            Environment.GetEnvironmentVariable(name) is { Length: > 0 } v ? v : throw new InvalidOperationException($"{name} is not set (a test build)");
        return (Required("HEARTH_TEST_CONFIG"), Required("HEARTH_SYNC_PROGRAM"));
#else
        return (Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Hearth"), Path.Combine(AppContext.BaseDirectory, "hearth-sync.exe"));
#endif
    }

    /// <inheritdoc/>
    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        // The app lives in the tray: closing its last window does not end it.
        DispatcherShutdownMode = DispatcherShutdownMode.OnExplicitShutdown;
        Resources.MergedDictionaries.Add(new XamlControlsResources());
        Accent(Resources);
        queue = DispatcherQueue.GetForCurrentThread();
        var (config, program) = Places();
        Directory.CreateDirectory(config);
        hub = new Hub(CoreHearth.Open(config, program));
        shell = new Shell();
        panelVm = new PanelViewModel(hub, shell, () => DateTimeOffset.UtcNow.ToUnixTimeSeconds());
        tray = new TrayIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "Tray"), queue);
        tray.Clicked += TogglePanel;
        tray.Command += OnCommand;
        hub.Refreshed += OnRefreshed;
        timer = queue.CreateTimer();
        timer.Interval = Seldom;
        timer.Tick += (_, _) => _ = hub.RefreshAsync();
        timer.Start();
        Notifications();
        _ = StartAsync();
    }

    /// <inheritdoc/>
    public IXamlType GetXamlType(Type type) => controls.GetXamlType(type);

    /// <inheritdoc/>
    public IXamlType GetXamlType(string fullName) => controls.GetXamlType(fullName);

    /// <inheritdoc/>
    public XmlnsDefinition[] GetXmlnsDefinitions() => controls.GetXmlnsDefinitions();

    /// <summary>A second start of the app: the panel (or sign-in) comes up.</summary>
    public void Reopened() => queue.TryEnqueue(() =>
    {
        if (hub.Statuses.Count == 0)
        {
            ShowSignIn();
        }
        else
        {
            ShowPanel();
        }
    });

    /// <summary>The installer asked the app to end (before it replaces or removes its files).</summary>
    public void Ended() => queue.TryEnqueue(Quit);

    /// <summary>
    /// Hearth's accent in place of the system's, in both themes: the ramp
    /// WinUI's controls draw from (buttons, toggles, focus, progress).
    /// Light mode draws with Dark1 on light; dark mode with Light2 on dark.
    /// </summary>
    internal static void Accent(ResourceDictionary resources)
    {
        static Color C(uint rgb) => Color.FromArgb(255, (byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb);
        var ramp = new Dictionary<string, Color>
        {
            ["SystemAccentColor"] = C(0x0086c9),
            ["SystemAccentColorLight1"] = C(0x2e99d3),
            ["SystemAccentColorLight2"] = C(0x5cb3e0),
            ["SystemAccentColorLight3"] = C(0x93cdec),
            ["SystemAccentColorDark1"] = C(0x006da9),
            ["SystemAccentColorDark2"] = C(0x005686),
            ["SystemAccentColorDark3"] = C(0x003e61),
        };
        foreach (var theme in new[] { "Light", "Dark", "Default" })
        {
            var d = new ResourceDictionary();
            foreach (var (k, v) in ramp)
            {
                d[k] = v;
            }
            resources.ThemeDictionaries[theme] = d;
        }
    }

    private async Task StartAsync()
    {
        await hub.RefreshAsync();
        saved = await Task.Run(hub.Hearth.Settings);
        // The one setting drives Windows' own switch (the Run key or the
        // package's StartupTask), so the two never disagree.
#if HEARTH_TEST_SEAMS
        // A screenshot run leaves Windows' start-up list alone.
        if (!Shots.Requested)
#endif
        {
            _ = new Startup().Apply(saved.StartAtLogin);
        }
        await hub.StartServicesAsync();
#if HEARTH_TEST_SEAMS
        if (Shots.Requested)
        {
            await new Shots(this).RunAsync();
            return;
        }
#endif
        if (background)
        {
            return;
        }
        if (hub.Statuses.Count == 0)
        {
            ShowSignIn();
        }
        else
        {
            ShowPanel();
        }
    }

    private void OnRefreshed()
    {
        if (hub.Overall is { } overall)
        {
            tray.Show(overall, hub.Current?.Report?.State == State.PausedByYou);
        }
        var anyOpen = panel?.IsOpen == true || main is not null || settings is not null;
        timer.Interval = anyOpen ? Often : Seldom;
        Idle(anyOpen);
        attentionVm?.Apply(hub.Current);
        conflictsVm?.Apply(hub.Current);
        accountsVm?.Apply();
        Notify();
    }

    private bool trimmed;

    /// <summary>
    /// With every window closed the app is a tray icon and a timer: it gives
    /// the pages the windows' drawing used back to Windows (once per idle
    /// spell), so it idles within the plan's 60 MB. They come back on the
    /// next click at the cost of a few page faults, well inside 150 ms.
    /// </summary>
    private void Idle(bool anyOpen)
    {
        if (anyOpen)
        {
            trimmed = false;
            return;
        }
        if (trimmed)
        {
            return;
        }
        trimmed = true;
        panel?.Rest();
        GC.Collect(GC.MaxGeneration, GCCollectionMode.Aggressive, blocking: true, compacting: true);
        Native.EmptyWorkingSet(Native.GetCurrentProcess());
    }

    // --- The panel ---------------------------------------------------------

    internal PanelWindow Panel => panel ??= new PanelWindow(panelVm, new PanelWindow.Actions(
        Attention: () => { panel!.Hide(); ShowAttention(); },
        Conflicts: () => { panel!.Hide(); ShowConflicts(); },
        Settings: () => { panel!.Hide(); ShowSettings(SettingsPage.Account); },
        Quit: Quit,
        SignIn: () => { panel!.Hide(); ShowSignIn(); }));

    private void TogglePanel()
    {
        if (panel is { } p && (p.IsOpen || p.JustHidden))
        {
            p.Hide();
            return;
        }
        ShowPanel();
    }

    /// <summary>Hides the panel when it was ever made.</summary>
    internal void HidePanel() => panel?.Hide();

    /// <summary>Shows the panel over the tray icon and asks the services at once.</summary>
    internal void ShowPanel()
    {
        Panel.ShowAt(tray.Rect);
        timer.Interval = Often;
        _ = hub.RefreshAsync();
    }

    // --- The main window's pages ------------------------------------------

    private SignInViewModel? signInVm;
    private AttentionViewModel? attentionVm;
    private ConflictsViewModel? conflictsVm;

    internal MainWindow Main
    {
        get
        {
            if (main is null)
            {
                main = new MainWindow();
                main.Closed += (_, _) => main = null;
            }
            return main;
        }
    }

    /// <summary>Closes the main window and Settings when open.</summary>
    internal void CloseWindows()
    {
        main?.Close();
        settings?.Close();
    }

    internal SignInViewModel SignIn => signInVm ??= NewSignIn(null);

    private SignInViewModel NewSignIn(Account? again)
    {
        var vm = new SignInViewModel(hub.Hearth, shell, Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Hearth"), Environment.MachineName, again);
        vm.SignedIn += () =>
        {
            signInVm = null;
            main?.Close();
            _ = AfterSignInAsync();
        };
        _ = vm.LoadAsync();
        return vm;
    }

    private async Task AfterSignInAsync()
    {
        await hub.RefreshAsync();
        ShowPanel();
    }

    /// <summary>The sign-in page for <paramref name="again"/>: its server, its folder.</summary>
    private void SignInAgain(Account again)
    {
        signInVm?.Cancel();
        signInVm = NewSignIn(again);
        ShowSignIn();
    }

    /// <summary>The sign-in page (a fresh form after each sign-in).</summary>
    internal void ShowSignIn() => Main.Show("Hearth", () => SignInPage.Build(SignIn, PickFolderAsync), 480, 620);

    internal AttentionViewModel Attention
    {
        get
        {
            if (attentionVm is null)
            {
                attentionVm = new AttentionViewModel(hub, shell);
                attentionVm.SignInAgain += SignInAgain;
                attentionVm.Apply(hub.Current);
            }
            return attentionVm;
        }
    }

    internal void ShowAttention() => Main.Show("Needs attention", () => AttentionPage.Build(Attention), 640, 560);

    internal ConflictsViewModel Conflicts
    {
        get
        {
            if (conflictsVm is null)
            {
                conflictsVm = new ConflictsViewModel(hub, shell);
                conflictsVm.Apply(hub.Current);
            }
            return conflictsVm;
        }
    }

    internal void ShowConflicts() => Main.Show("Conflicts", () => ConflictsPage.Build(Conflicts), 640, 560);

    private async Task<string?> PickFolderAsync()
    {
        var picker = new Microsoft.Windows.Storage.Pickers.FolderPicker(Main.AppWindow.Id);
        var result = await picker.PickSingleFolderAsync();
        return result?.Path;
    }

    // --- Settings ----------------------------------------------------------

    private AccountsViewModel? accountsVm;

    internal SettingsWindow Settings
    {
        get
        {
            if (settings is null)
            {
                settings = new SettingsWindow(SettingsPages());
                settings.Closed += (_, _) => settings = null;
            }
            return settings;
        }
    }

    /// <summary>The Account page's model, while Settings is open.</summary>
    internal AccountsViewModel Accounts => accountsVm!;

    private SettingsWindow.Pages SettingsPages()
    {
        accountsVm = new AccountsViewModel(hub);
        accountsVm.SignedOut += () => _ = hub.RefreshAsync();
        accountsVm.Apply();
        return new SettingsWindow.Pages(
            accountsVm,
            new FoldersViewModel(hub.Hearth),
            new NetworkViewModel(hub.Hearth),
            General(),
            () => hub.Current?.Account.Id,
            () => { settings?.Close(); ShowSignIn(); });
    }

    private GeneralViewModel General()
    {
        var general = new GeneralViewModel(hub.Hearth, new Startup(), Version());
        // The notifications switch takes effect at once.
        general.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(GeneralViewModel.Notifications) && saved is not null)
            {
                saved = saved with { Notifications = general.Notifications };
            }
        };
        return general;
    }

    internal void ShowSettings(SettingsPage page) => Settings.Show(page);

    private static string Version()
    {
        var v = typeof(App).Assembly.GetName().Version!;
        return $"{v.Major}.{v.Minor}.{v.Build}";
    }

    // --- The tray's menu ---------------------------------------------------

    private void OnCommand(TrayCommand command)
    {
        switch (command)
        {
            case TrayCommand.OpenFolder:
                panelVm.OpenFolder();
                break;
            case TrayCommand.PauseResume:
                _ = panelVm.TogglePauseAsync();
                break;
            case TrayCommand.Settings:
                ShowSettings(SettingsPage.Account);
                break;
            case TrayCommand.Quit:
                Quit();
                break;
        }
    }

    /// <summary>Ends the app; the sync services go on (they are their own processes).</summary>
    internal void Quit()
    {
        tray.Dispose();
        if (notificationsOn)
        {
            AppNotificationManager.Default.Unregister();
        }
        Exit();
    }

    // --- Notifications -----------------------------------------------------

    private bool notificationsOn;

    private void Notifications()
    {
        // A click on a notification opens what it is about.
        AppNotificationManager.Default.NotificationInvoked += (_, e) => queue.TryEnqueue(() =>
        {
            if (e.Arguments.TryGetValue("open", out var what) && what == "conflicts")
            {
                ShowConflicts();
            }
            else
            {
                ShowAttention();
            }
        });
        AppNotificationManager.Default.Register();
        notificationsOn = true;
    }

    /// <summary>A notification when something new needs the person: attention or conflicts.</summary>
    private void Notify()
    {
        var report = hub.Current?.Report;
        var attention = report is null ? null : PanelViewModel.AttentionTitle(report);
        var conflicts = report is { Conflicts.Length: > 0 } r ? Format.Count((ulong)r.Conflicts.Length, "conflict", "conflicts") : null;
        var show = saved?.Notifications == true && notificationsOn;
        if (show && attention is not null && attention != lastAttention)
        {
            AppNotificationManager.Default.Show(new AppNotificationBuilder().AddArgument("open", "attention").AddText(attention).BuildNotification());
        }
        if (show && conflicts is not null && conflicts != lastConflicts)
        {
            AppNotificationManager.Default.Show(new AppNotificationBuilder().AddArgument("open", "conflicts").AddText(conflicts).BuildNotification());
        }
        lastAttention = attention;
        lastConflicts = conflicts;
    }

    /// <summary>The panel's view model (the screenshot seam reads it).</summary>
    internal PanelViewModel PanelVm => panelVm;

    /// <summary>The hub (the screenshot seam waits on it).</summary>
    internal Hub HubOf => hub;
}
