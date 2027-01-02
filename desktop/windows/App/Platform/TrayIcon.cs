using System.Runtime.InteropServices;
using Hearth.Desktop.Core.Types;
using Microsoft.Win32;
using static Hearth.Desktop.Platform.Native;

namespace Hearth.Desktop.Platform;

/// <summary>What the tray's menu asks for.</summary>
internal enum TrayCommand
{
    /// <summary>Open the synced folder.</summary>
    OpenFolder = 1,
    /// <summary>Pause or resume.</summary>
    PauseResume,
    /// <summary>The Settings window.</summary>
    Settings,
    /// <summary>End the app (the services go on).</summary>
    Quit,
}

/// <summary>
/// The notification-area icon, on Shell_NotifyIcon itself rather than a
/// library (H.NotifyIcon was the other choice): the panel is a window of its
/// own placed by the icon's rectangle (Shell_NotifyIconGetRect), the icons
/// are the generator's .ico files per tray state and taskbar theme, and the
/// menu is Windows' own; what is left for a library is a hidden window and
/// four messages, so this is about 200 lines with nothing between the app
/// and the shell. The hidden window is a normal top-level one, never shown:
/// a message-only window does not hear TaskbarCreated, which re-adds the
/// icon after Explorer restarts. It lives on the UI thread, whose message
/// loop is WinUI's, so its events arrive on the UI thread.
/// </summary>
internal sealed class TrayIcon : IDisposable
{
    private const int Id = 1;
    private const int CallbackMessage = WM_APP + 1;
    private static readonly TimeSpan FrameTime = TimeSpan.FromMilliseconds(150);

    private readonly WndProc proc;
    private readonly IntPtr window;
    private readonly int taskbarCreated;
    private readonly string iconFolder;
    private readonly Dictionary<string, IntPtr> icons = [];
    private readonly Microsoft.UI.Dispatching.DispatcherQueueTimer animation;
    private TrayView view = new(TrayState.SignedOut, "Signed out");
    private bool paused;
    private int frame;
    private bool added;

    /// <summary>The icon, with its .ico files in <paramref name="iconFolder"/> (Assets\Tray).</summary>
    public TrayIcon(string iconFolder, Microsoft.UI.Dispatching.DispatcherQueue queue)
    {
        this.iconFolder = iconFolder;
        proc = Proc;
        var instance = GetModuleHandleW(null);
        var wc = new WNDCLASSEXW
        {
            cbSize = Marshal.SizeOf<WNDCLASSEXW>(),
            lpfnWndProc = Marshal.GetFunctionPointerForDelegate(proc),
            hInstance = instance,
            lpszClassName = "HearthTray",
        };
        RegisterClassExW(ref wc);
        window = CreateWindowExW(0, "HearthTray", "Hearth", 0, 0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, instance, IntPtr.Zero);
        taskbarCreated = RegisterWindowMessageW("TaskbarCreated");
        // The menu follows the dark theme (1: allow dark).
        SetPreferredAppMode(1);
        FlushMenuThemes();
        animation = queue.CreateTimer();
        animation.Interval = FrameTime;
        animation.Tick += (_, _) =>
        {
            frame = (frame + 1) % 4;
            Apply();
        };
        Apply();
    }

    /// <summary>Left click (or Enter on the icon): the panel. The point is the icon's.</summary>
    public event Action? Clicked;

    /// <summary>A command of the right-click menu.</summary>
    public event Action<TrayCommand>? Command;

    /// <summary>The icon's rectangle on the screen, in pixels; null when the shell does not say.</summary>
    public RECT? Rect
    {
        get
        {
            var id = new NOTIFYICONIDENTIFIER { cbSize = Marshal.SizeOf<NOTIFYICONIDENTIFIER>(), hWnd = window, uID = Id };
            return Shell_NotifyIconGetRect(ref id, out var rect) == 0 ? rect : null;
        }
    }

    /// <summary>Shows <paramref name="tray"/>'s icon and label; <paramref name="isPaused"/> names the menu's item.</summary>
    public void Show(TrayView tray, bool isPaused)
    {
        view = tray;
        paused = isPaused;
        if (tray.State == TrayState.Syncing)
        {
            animation.Start();
        }
        else
        {
            animation.Stop();
            frame = 0;
        }
        Apply();
    }

    /// <summary>Removes the icon.</summary>
    public void Dispose()
    {
        animation.Stop();
        var data = Data(0);
        Shell_NotifyIconW(NIM_DELETE, ref data);
        foreach (var icon in icons.Values)
        {
            DestroyIcon(icon);
        }
        DestroyWindow(window);
    }

    /// <summary>The .ico's name for a state: Assets\Tray\&lt;state&gt;[-&lt;frame&gt;]-&lt;dark|light&gt;.ico.</summary>
    internal static string IconName(TrayState state, int frame, bool lightTaskbar)
    {
        var name = state switch
        {
            TrayState.UpToDate => "up_to_date",
            TrayState.Syncing => $"syncing-{frame}",
            TrayState.Paused => "paused",
            TrayState.Offline => "offline",
            TrayState.Attention => "attention",
            TrayState.NotRunning => "not_running",
            _ => "signed_out",
        };
        return $"{name}-{(lightTaskbar ? "light" : "dark")}.ico";
    }

    private void Apply()
    {
        var data = Data(NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
        if (!added)
        {
            added = Shell_NotifyIconW(NIM_ADD, ref data);
            data.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, ref data);
            return;
        }
        Shell_NotifyIconW(NIM_MODIFY, ref data);
    }

    private NOTIFYICONDATAW Data(int flags) => new()
    {
        cbSize = Marshal.SizeOf<NOTIFYICONDATAW>(),
        hWnd = window,
        uID = Id,
        uFlags = flags,
        uCallbackMessage = CallbackMessage,
        hIcon = Icon(IconName(view.State, frame, LightTaskbar())),
        szTip = $"Hearth · {view.Label}",
        szInfo = "",
        szInfoTitle = "",
    };

    private IntPtr Icon(string name)
    {
        if (!icons.TryGetValue(name, out var icon))
        {
            var size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
            icon = LoadImageW(IntPtr.Zero, Path.Combine(iconFolder, name), IMAGE_ICON, size, size, LR_LOADFROMFILE);
            icons[name] = icon;
        }
        return icon;
    }

    /// <summary>Whether the taskbar is light (Settings, Personalisation, Colours, "Windows mode").</summary>
    private static bool LightTaskbar() =>
        Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme", 0) is int v && v == 1;

    private IntPtr Proc(IntPtr hWnd, int msg, IntPtr wParam, IntPtr lParam)
    {
        if (msg == CallbackMessage)
        {
            switch ((int)(lParam.ToInt64() & 0xFFFF))
            {
                case NIN_SELECT:
                case NIN_KEYSELECT:
                    Clicked?.Invoke();
                    break;
                case WM_CONTEXTMENU:
                    Menu((short)(wParam.ToInt64() & 0xFFFF), (short)((wParam.ToInt64() >> 16) & 0xFFFF));
                    break;
            }
            return IntPtr.Zero;
        }
        if (msg == taskbarCreated)
        {
            // Explorer restarted: the icon is gone with the old taskbar.
            added = false;
            Apply();
            return IntPtr.Zero;
        }
        if (msg == WM_SETTINGCHANGE && Marshal.PtrToStringUni(lParam) == "ImmersiveColorSet")
        {
            // The taskbar's theme may have changed: the icons are per theme.
            Apply();
        }
        return DefWindowProcW(hWnd, msg, wParam, lParam);
    }

    private void Menu(int x, int y)
    {
        var menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, view.Label);
        AppendMenuW(menu, MF_SEPARATOR, 0, null);
        AppendMenuW(menu, MF_STRING, (nuint)TrayCommand.OpenFolder, "Open Hearth folder");
        var signedIn = view.State != TrayState.SignedOut;
        AppendMenuW(menu, MF_STRING | (signedIn ? 0 : MF_GRAYED), (nuint)TrayCommand.PauseResume, paused ? "Resume syncing" : "Pause syncing");
        AppendMenuW(menu, MF_STRING, (nuint)TrayCommand.Settings, "Settings");
        AppendMenuW(menu, MF_SEPARATOR, 0, null);
        AppendMenuW(menu, MF_STRING, (nuint)TrayCommand.Quit, "Quit Hearth");
        // The menu closes when clicked away only if its window is in front.
        SetForegroundWindow(window);
        var chosen = TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN, x, y, window, IntPtr.Zero);
        PostMessageW(window, WM_NULL, IntPtr.Zero, IntPtr.Zero);
        DestroyMenu(menu);
        if (chosen > 0)
        {
            Command?.Invoke((TrayCommand)chosen);
        }
    }
}
