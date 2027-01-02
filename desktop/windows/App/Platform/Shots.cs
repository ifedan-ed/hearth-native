#if HEARTH_TEST_SEAMS
using System.Diagnostics;
using System.Runtime.InteropServices;
using Hearth.Desktop.Logic;
using Hearth.Desktop.Ui;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;
using static Hearth.Desktop.Platform.Native;

namespace Hearth.Desktop.Platform;

/// <summary>
/// The test build's screenshot run (ci/windows/shots.ps1). Read from the
/// environment, each explicit:
/// <list type="bullet">
/// <item>HEARTH_TEST_SHOTS: "screen=path;screen=path", in order. Screens:
/// signin, signin-waiting, signin-denied, panel, attention, conflicts,
/// settings-account, settings-folders, settings-network, settings-general;
/// settings-sign-out-failed (a server that does not answer) and, after it,
/// settings-account-removed, which presses the dialog's Try again and Remove
/// from this computer.</item>
/// <item>HEARTH_TEST_SIGN_IN: the server to sign in to first (the
/// stand-in's grant decides the end), or absent.</item>
/// <item>HEARTH_TEST_LOG: a file the run writes its facts to: the text
/// scale and theme Windows gave the app, the panel's time to show, the
/// idle memory. The script asserts them; the app exits when done.</item>
/// </list>
/// Each picture is the window's own frame (DWM's bounds, shadow excluded)
/// read from the screen, so it shows the backdrop as Windows draws it.
/// </summary>
internal sealed class Shots(App app)
{
    private static readonly TimeSpan Patience = TimeSpan.FromSeconds(30);
    private readonly StreamWriter log = new(Required("HEARTH_TEST_LOG"), append: false) { AutoFlush = true };

    /// <summary>The run under way, if any (Shell records into it).</summary>
    public static Shots? Current { get; private set; }

    /// <summary>
    /// What the app asked the browser to open: written down, not opened (a
    /// browser's window would cover the app's on the runner's screen).
    /// </summary>
    public void Opened(string uri) => log.WriteLine($"opened {uri}");

    /// <summary>Whether this run is a screenshot run.</summary>
    public static bool Requested => Environment.GetEnvironmentVariable("HEARTH_TEST_SHOTS") is { Length: > 0 };

    /// <summary>Takes every picture asked for, writes the facts, ends the app.</summary>
    public async Task RunAsync()
    {
        var exit = 0;
        Current = this;
        try
        {
            var settings = new Windows.UI.ViewManagement.UISettings();
            log.WriteLine($"text-scale {settings.TextScaleFactor}");
            var shots = Required("HEARTH_TEST_SHOTS").Split(';', StringSplitOptions.RemoveEmptyEntries)
                .Select(s => s.Split('=', 2)).Select(p => (Screen: p[0], Path: p[1])).ToList();
            var server = Environment.GetEnvironmentVariable("HEARTH_TEST_SIGN_IN");
            foreach (var (screen, path) in shots)
            {
                await Show(screen, server);
                await Settle();
                var window = Window(screen);
                log.WriteLine($"theme {screen} {((FrameworkElement)window.Content).ActualTheme}");
                await Capture(window, path);
                log.WriteLine($"shot {screen} {path}");
            }
            await Budgets();
        }
        catch (Exception e)
        {
            log.WriteLine($"error {e}");
            exit = 1;
        }
        log.Dispose();
        app.Quit();
        Environment.Exit(exit);
    }

    private Window Window(string screen) => screen switch
    {
        "panel" => app.Panel,
        _ when screen.StartsWith("settings-", StringComparison.Ordinal) => app.Settings,
        _ => app.Main,
    };

    private async Task Show(string screen, string? server)
    {
        if (screen != "panel")
        {
            // The panel stays on top; the other windows are shot alone.
            app.HidePanel();
        }
        switch (screen)
        {
            case "signin":
                app.ShowSignIn();
                app.SignIn.Server = server ?? "";
                break;
            case "signin-waiting":
                await StartSignIn(server);
                await Until(() => app.SignIn.IsWaiting && app.SignIn.QrCode is not null, "the sign-in's wait");
                break;
            case "signin-denied":
                if (!app.SignIn.HasProblem)
                {
                    await StartSignIn(server);
                }
                await Until(() => app.SignIn.HasProblem, "the sign-in's answer");
                break;
            case "panel":
                await SignedIn(server);
                app.Panel.StayOpen = true;
                app.ShowPanel();
                await Until(() => app.PanelVm.HasAccount && !app.PanelVm.NotRunning, "the service's status");
                break;
            case "attention":
                await SignedIn(server);
                app.ShowAttention();
                break;
            case "conflicts":
                await SignedIn(server);
                app.ShowConflicts();
                await Until(() => app.Conflicts.Items.Count > 0 || app.Conflicts.IsClear, "the conflicts");
                break;
            case "settings-sign-out-failed":
                await SignedIn(server);
                app.ShowSettings(SettingsPage.Account);
                await Settle();
                _ = app.Accounts.SignOutAsync(app.Accounts.Items.Single());
                await Until(() => DialogButton("Remove from this computer") is not null, "the failed sign-out's dialog");
                break;
            case "settings-account-removed":
                var again = DialogButton("Try again")!;
                Press(again);
                await Until(() => DialogButton("Try again") is { } b && b != again, "the second failure");
                await Settle();
                Press(DialogButton("Remove from this computer")!);
                await Until(() => app.HubOf.Statuses.Count == 0, "the account's end");
                break;
            default:
                await SignedIn(server);
                app.ShowSettings(Enum.Parse<SettingsPage>(screen["settings-".Length..], ignoreCase: true));
                break;
        }
    }

    /// <summary>The button saying <paramref name="words"/> in a dialog over Settings.</summary>
    private Button? DialogButton(string words) =>
        VisualTreeHelper.GetOpenPopupsForXamlRoot(app.Settings.Content.XamlRoot)
            .SelectMany(p => Within(p.Child)).OfType<Button>().FirstOrDefault(b => b.Content as string == words);

    private static IEnumerable<DependencyObject> Within(DependencyObject top) =>
        Enumerable.Range(0, VisualTreeHelper.GetChildrenCount(top))
            .SelectMany(i => Within(VisualTreeHelper.GetChild(top, i))).Prepend(top);

    private static void Press(Button button) =>
        ((IInvokeProvider)new ButtonAutomationPeer(button).GetPattern(PatternInterface.Invoke)).Invoke();

    private async Task StartSignIn(string? server)
    {
        app.ShowSignIn();
        app.SignIn.Server = server ?? throw new InvalidOperationException("HEARTH_TEST_SIGN_IN is not set");
        if (!app.SignIn.Busy && !app.SignIn.IsWaiting)
        {
            _ = app.SignIn.ContinueAsync();
        }
        await Task.Delay(100);
    }

    /// <summary>Signs in (once) and waits for the service's first status.</summary>
    private async Task SignedIn(string? server)
    {
        if (app.HubOf.Statuses.Count == 0)
        {
            await StartSignIn(server);
            await Until(() => app.HubOf.Statuses.Count > 0, "the sign-in");
        }
        await Until(() => app.HubOf.Current?.Report is not null, "the service's status", refresh: true);
    }

    private async Task Until(Func<bool> done, string what, bool refresh = false)
    {
        var clock = Stopwatch.StartNew();
        while (!done())
        {
            if (clock.Elapsed > Patience)
            {
                throw new TimeoutException($"waited {Patience.TotalSeconds} s for {what}");
            }
            if (refresh)
            {
                await app.HubOf.RefreshAsync();
            }
            await Task.Delay(100);
        }
    }

    /// <summary>Layout, the first frames and the backdrop's fade-in (Mica and acrylic fade for about 300 ms).</summary>
    private static Task Settle() => Task.Delay(1200);

    /// <summary>
    /// The budgets the plan sets: the panel shows within 150 ms of the
    /// click (from the call until DWM has composed the screen with it
    /// uncloaked, DwmFlush: it is on the screen then; the app's next own
    /// frame, which brings it up to date, is logged beside it), and the
    /// app idles under
    /// 60 MB with its windows closed, counted as Task Manager's Memory
    /// column counts (the private working set: pages the app alone holds
    /// in memory; the shared code of Windows' and .NET's libraries, which
    /// every app maps, is not its own). Measured here; the script fails the
    /// run on them, and the log keeps the whole working set and the
    /// private commit beside it.
    /// </summary>
    private async Task Budgets()
    {
        if (app.HubOf.Statuses.Count == 0)
        {
            return;
        }
        var times = new List<double>();
        var parts = new List<string>();
        for (var i = 0; i < 5; i++)
        {
            app.Panel.Hide();
            await Task.Delay(400);
            var clock = Stopwatch.StartNew();
            var shown = new TaskCompletionSource();
            double rendered = -1, active = -1;
            void Frame(object? s, object e)
            {
                rendered = rendered < 0 ? clock.Elapsed.TotalMilliseconds : rendered;
                shown.TrySetResult();
            }
            void Active(object s, WindowActivatedEventArgs e)
            {
                if (e.WindowActivationState != WindowActivationState.Deactivated)
                {
                    active = active < 0 ? clock.Elapsed.TotalMilliseconds : active;
                    shown.TrySetResult();
                }
            }
            Microsoft.UI.Xaml.Media.CompositionTarget.Rendered += Frame;
            app.Panel.Activated += Active;
            app.ShowPanel();
            var call = clock.Elapsed.TotalMilliseconds;
            DwmFlush();
            times.Add(clock.Elapsed.TotalMilliseconds);
            await Task.WhenAny(shown.Task, Task.Delay(1000));
            await Task.Delay(300);
            Microsoft.UI.Xaml.Media.CompositionTarget.Rendered -= Frame;
            app.Panel.Activated -= Active;
            parts.Add($"call {call:F0} active {active:F0} frame {rendered:F0}");
        }
        log.WriteLine($"panel-ms {times.Skip(1).Max():F1}");
        log.WriteLine($"panel-parts {string.Join(" | ", parts)}");
        app.Panel.Hide();
        app.CloseWindows();
        await Task.Delay(500);
        Mem("closed");
        await app.HubOf.RefreshAsync();
        Mem("trimmed");
        // Idle: what the app holds once its windows are closed and it has
        // trimmed (App.Idle), after the services' own settling.
        await Task.Delay(TimeSpan.FromSeconds(12));
        await app.HubOf.RefreshAsync();
        var me = Process.GetCurrentProcess();
        me.Refresh();
        Mem("idle");
        log.WriteLine($"idle-mb {Counters().PrivateWorkingSetSize / 1048576.0:F1}");
        log.WriteLine($"working-set-mb {me.WorkingSet64 / 1048576.0:F1}");
        log.WriteLine($"private-mb {me.PrivateMemorySize64 / 1048576.0:F1}");

        // A click after the idle spell: the panel rested, so it is drawn
        // once before it shows (until it is on the screen).
        var cold = Stopwatch.StartNew();
        app.ShowPanel();
        DwmFlush();
        log.WriteLine($"panel-cold-ms {cold.Elapsed.TotalMilliseconds:F1}");
        await Task.Delay(300);
        app.Panel.Hide();
    }

    private void Mem(string when)
    {
        var me = Process.GetCurrentProcess();
        log.WriteLine($"mem {when}: ws {me.WorkingSet64 / 1048576.0:F1} private-ws {Counters().PrivateWorkingSetSize / 1048576.0:F1} private {me.PrivateMemorySize64 / 1048576.0:F1} gc-heap {GC.GetTotalMemory(false) / 1048576.0:F1} committed {GC.GetGCMemoryInfo().TotalCommittedBytes / 1048576.0:F1} threads {me.Threads.Count} modules {me.Modules.Count}");
    }

    private static PROCESS_MEMORY_COUNTERS_EX2 Counters()
    {
        var c = new PROCESS_MEMORY_COUNTERS_EX2 { cb = (uint)Marshal.SizeOf<PROCESS_MEMORY_COUNTERS_EX2>() };
        if (!GetProcessMemoryInfo(GetCurrentProcess(), ref c, c.cb))
        {
            throw new System.ComponentModel.Win32Exception();
        }
        return c;
    }

    /// <summary>Reads <paramref name="window"/>'s frame from the screen into a PNG at <paramref name="path"/>.</summary>
    private static async Task Capture(Window window, string path)
    {
        var hwnd = Microsoft.UI.Win32Interop.GetWindowFromWindowId(window.AppWindow.Id);
        Marshal.ThrowExceptionForHR(DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, out var r, Marshal.SizeOf<RECT>()));
        int w = r.Right - r.Left, h = r.Bottom - r.Top;
        var screen = GetDC(IntPtr.Zero);
        var mem = CreateCompatibleDC(screen);
        var bitmap = CreateCompatibleBitmap(screen, w, h);
        var old = SelectObject(mem, bitmap);
        BitBlt(mem, 0, 0, w, h, screen, r.Left, r.Top, SRCCOPY | CAPTUREBLT);
        SelectObject(mem, old);
        var info = new BITMAPINFOHEADER { biSize = Marshal.SizeOf<BITMAPINFOHEADER>(), biWidth = w, biHeight = -h, biPlanes = 1, biBitCount = 32 };
        var pixels = new byte[w * h * 4];
        GetDIBits(mem, bitmap, 0, (uint)h, pixels, ref info, 0);
        DeleteObject(bitmap);
        DeleteDC(mem);
        ReleaseDC(IntPtr.Zero, screen);
        for (var i = 3; i < pixels.Length; i += 4)
        {
            pixels[i] = 255;
        }
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        using var stream = new InMemoryRandomAccessStream();
        var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, stream);
        encoder.SetPixelData(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Ignore, (uint)w, (uint)h, 96, 96, pixels);
        await encoder.FlushAsync();
        var bytes = new byte[stream.Size];
        stream.Seek(0);
        using (var reader = new DataReader(stream))
        {
            await reader.LoadAsync((uint)stream.Size);
            reader.ReadBytes(bytes);
        }
        await File.WriteAllBytesAsync(path, bytes);
    }

    private static string Required(string name) =>
        Environment.GetEnvironmentVariable(name) is { Length: > 0 } v ? v : throw new InvalidOperationException($"{name} is not set");
}
#endif
