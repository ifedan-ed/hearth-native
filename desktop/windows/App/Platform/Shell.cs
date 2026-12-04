using System.Diagnostics;
using System.Runtime.InteropServices;
using Hearth.Desktop.Logic;
using Microsoft.Win32;
using static Hearth.Desktop.Platform.Native;

namespace Hearth.Desktop.Platform;

/// <summary>The view models' OS pieces on Windows: Explorer, the browser, the Recycle Bin.</summary>
internal sealed class Shell : IShell
{
    /// <inheritdoc/>
    public void OpenUri(string uri)
    {
#if HEARTH_TEST_SEAMS
        if (Shots.Current is { } shots)
        {
            shots.Opened(uri);
            return;
        }
#endif
        Start(uri);
    }

    /// <inheritdoc/>
    public void Open(string path) => Start(path);

    /// <inheritdoc/>
    public void ShowInFolder(string path) =>
        Process.Start(new ProcessStartInfo("explorer.exe") { ArgumentList = { $"/select,{path}" }, UseShellExecute = false });

    /// <inheritdoc/>
    public void Trash(string path)
    {
        var op = new SHFILEOPSTRUCTW
        {
            wFunc = FO_DELETE,
            // Double-null-terminated: a list of one.
            pFrom = path + "\0\0",
            fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
        };
        var result = SHFileOperationW(ref op);
        if (result != 0 || op.fAnyOperationsAborted != 0)
        {
            throw new IOException($"{Path.GetFileName(path)} could not be moved to the Recycle Bin ({result})");
        }
    }

    /// <inheritdoc/>
    public void Move(string from, string to) => File.Move(from, to);

    /// <inheritdoc/>
    public bool Exists(string path) => File.Exists(path) || Directory.Exists(path);

    private static void Start(string target) => Process.Start(new ProcessStartInfo(target) { UseShellExecute = true });
}

/// <summary>
/// Start at sign-in to Windows. The MSIX: the package's StartupTask
/// (HearthStartup in Package.appxmanifest), which the person can also turn
/// off in Task Manager; then Windows' answer wins. The unpackaged build: the
/// current user's Run key, with --background so it starts to the tray.
/// </summary>
internal sealed class Startup : IStartup
{
    /// <summary>What the app is started with at sign-in.</summary>
    public const string BackgroundFlag = "--background";

#if HEARTH_PACKAGED
    /// <inheritdoc/>
    public async Task<bool> Apply(bool enabled)
    {
        var task = await Windows.ApplicationModel.StartupTask.GetAsync("HearthStartup");
        if (!enabled)
        {
            task.Disable();
            return true;
        }
        var state = await task.RequestEnableAsync();
        return state is Windows.ApplicationModel.StartupTaskState.Enabled or Windows.ApplicationModel.StartupTaskState.EnabledByPolicy;
    }
#else
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";

    /// <inheritdoc/>
    public Task<bool> Apply(bool enabled)
    {
        using var key = Registry.CurrentUser.CreateSubKey(RunKey);
        if (enabled)
        {
            key.SetValue("Hearth", $"\"{Environment.ProcessPath}\" {BackgroundFlag}");
        }
        else
        {
            key.DeleteValue("Hearth", throwOnMissingValue: false);
        }
        return Task.FromResult(true);
    }
#endif
}
