using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace Hearth.Desktop;

/// <summary>
/// Main: one Hearth per Windows user. A second start (the Start menu while
/// the app is in the tray) hands its activation to the first, which opens
/// its panel, and ends.
/// </summary>
internal static class Program
{
    [STAThread]
    private static int Main(string[] args)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        var instance = AppInstance.FindOrRegisterForKey("hearth");
        if (!instance.IsCurrent)
        {
            instance.RedirectActivationToAsync(AppInstance.GetCurrent().GetActivatedEventArgs()).AsTask().Wait();
            return 0;
        }
        Application.Start(_ =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
            var app = new App(args.Contains(Platform.Startup.BackgroundFlag));
            instance.Activated += (_, _) => app.Reopened();
        });
        return 0;
    }
}
