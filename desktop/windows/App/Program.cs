using System.Diagnostics;
using Hearth.Desktop.Logic;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;
using Windows.ApplicationModel.Activation;

namespace Hearth.Desktop;

/// <summary>
/// Main: one Hearth per Windows user. A second start (the Start menu while
/// the app is in the tray) hands its activation to the first, which opens
/// its panel, and ends. With <see cref="StopFlag"/> it ends the first and
/// the sync services instead: the installer's step before it replaces or
/// removes their files.
/// </summary>
internal static class Program
{
    private const string Key = "hearth", StopFlag = "--stop";

    [STAThread]
    private static int Main(string[] args)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        if (args.Contains(StopFlag))
        {
            return Stop();
        }
        var instance = AppInstance.FindOrRegisterForKey(Key);
        if (!instance.IsCurrent)
        {
            Redirect(instance);
            return 0;
        }
        // Started at sign-in to Windows: the Run key's flag, or the
        // package's StartupTask, which passes none.
        var background = args.Contains(Platform.Startup.BackgroundFlag)
            || AppInstance.GetCurrent().GetActivatedEventArgs()?.Kind == ExtendedActivationKind.StartupTask;
        Application.Start(_ =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
            var app = new App(background);
            instance.Activated += (_, e) =>
            {
                if (e.Data is ILaunchActivatedEventArgs launch && launch.Arguments.TrimEnd().EndsWith(StopFlag, StringComparison.Ordinal))
                {
                    app.Ended();
                }
                else
                {
                    app.Reopened();
                }
            };
        });
        return 0;
    }

    private static void Redirect(AppInstance to) =>
        to.RedirectActivationToAsync(AppInstance.GetCurrent().GetActivatedEventArgs()).AsTask().Wait();

    /// <summary>Ends the running app, then each account's service; 1 when one of them did not end.</summary>
    private static int Stop()
    {
        try
        {
            if (AppInstance.GetInstances().FirstOrDefault(i => i.Key == Key) is { } running)
            {
                using var process = Process.GetProcessById((int)running.ProcessId);
                Redirect(running);
                if (!process.WaitForExit(TimeSpan.FromSeconds(30)))
                {
                    return 1;
                }
            }
            var (config, program) = App.Places();
            var hearth = CoreHearth.Open(config, program);
            foreach (var account in hearth.Accounts())
            {
                hearth.StopService(account.Id);
            }
            return 0;
        }
        catch (Exception e)
        {
            // Seen in the installer's log as the exit code.
            Trace.WriteLine(e);
            return 1;
        }
    }
}
