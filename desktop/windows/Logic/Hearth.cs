using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;
using CoreDesktop = Hearth.Desktop.Core.Desktop;

namespace Hearth.Desktop.Logic;

/// <summary>
/// The app's calls into the shared code (hearth-core-desktop-ffi's
/// <see cref="CoreDesktop"/>): one interface so the view models are tested
/// with a fake. Every call blocks (it asks a service over its pipe, or
/// starts one): the view models run them on <see cref="Task.Run(Action)"/>.
/// Failures are the bindings' <see cref="DesktopException"/>s.
/// </summary>
public interface IHearth
{
    /// <summary>The connected accounts.</summary>
    IReadOnlyList<Account> Accounts();
    /// <summary>Each account's status, asked of its service.</summary>
    IReadOnlyList<AccountStatus> Statuses();
    /// <summary>The one tray icon for all of them.</summary>
    TrayView Overall(IReadOnlyList<AccountStatus> statuses);
    /// <summary>The folders selective sync offers.</summary>
    IReadOnlyList<FolderLine> Folders(string id);
    /// <summary>Pauses syncing.</summary>
    string Pause(string id);
    /// <summary>Resumes it (also Try again after a stop).</summary>
    string Resume(string id);
    /// <summary>Stops syncing a folder on this device.</summary>
    string Exclude(string id, string path);
    /// <summary>Syncs a folder again.</summary>
    string Include(string id, string path);
    /// <summary>Lets the large change that waits go on.</summary>
    string Approve(string id, ulong? token);
    /// <summary>Keeps the files the large removal that waits would take.</summary>
    string KeepFiles(string id, ulong? token);
    /// <summary>The Hearth answering now is the person's.</summary>
    string ConfirmInstance(string id);
    /// <summary>The folder now at the synced folder's place is the one.</summary>
    string ConfirmRoot(string id);
    /// <summary>Sends the transfer limits to every service and keeps them.</summary>
    void SetLimits(Limit upload, Limit download);
    /// <summary>The app's settings.</summary>
    Settings Settings();
    /// <summary>Saves the app's settings.</summary>
    void SaveSettings(Settings settings);
    /// <summary>Starts signing in (the service's device grant).</summary>
    ISigningIn SignIn(string server, string folder, string deviceName);
    /// <summary>Signs an account out; its folder stays.</summary>
    void SignOut(string id);
    /// <summary>Removes an account from this computer without asking Hearth; its folder stays.</summary>
    void RemoveAccount(string id);
    /// <summary>The last server signed in to; none before the first sign-in.</summary>
    string? LastServer();
    /// <summary>Starts an account's service.</summary>
    void StartService(string id);
    /// <summary>Ends an account's service and waits until it has ended.</summary>
    void StopService(string id);
}

/// <summary>A sign-in in progress.</summary>
public interface ISigningIn
{
    /// <summary>The next event (blocks until the service says it).</summary>
    ConnectEvent NextEvent();
    /// <summary>Ends it: the service's grant is stopped, nothing is kept.</summary>
    void Cancel();
}

/// <summary><see cref="IHearth"/> over the shared code itself.</summary>
public sealed class CoreHearth(CoreDesktop desktop) : IHearth
{
    /// <summary>
    /// Opens the app's state in <paramref name="configDir"/> with the sync
    /// service's program at <paramref name="serviceProgram"/>.
    /// </summary>
    public static CoreHearth Open(string configDir, string serviceProgram) => new(new CoreDesktop(configDir, serviceProgram));

    /// <inheritdoc/>
    public IReadOnlyList<Account> Accounts() => desktop.Accounts();
    /// <inheritdoc/>
    public IReadOnlyList<AccountStatus> Statuses() => desktop.Statuses();
    /// <inheritdoc/>
    public TrayView Overall(IReadOnlyList<AccountStatus> statuses) => desktop.Overall([.. statuses]);
    /// <inheritdoc/>
    public IReadOnlyList<FolderLine> Folders(string id) => desktop.Folders(id);
    /// <inheritdoc/>
    public string Pause(string id) => desktop.Pause(id);
    /// <inheritdoc/>
    public string Resume(string id) => desktop.Resume(id);
    /// <inheritdoc/>
    public string Exclude(string id, string path) => desktop.Exclude(id, path);
    /// <inheritdoc/>
    public string Include(string id, string path) => desktop.Include(id, path);
    /// <inheritdoc/>
    public string Approve(string id, ulong? token) => desktop.Approve(id, token);
    /// <inheritdoc/>
    public string KeepFiles(string id, ulong? token) => desktop.KeepFiles(id, token);
    /// <inheritdoc/>
    public string ConfirmInstance(string id) => desktop.ConfirmInstance(id);
    /// <inheritdoc/>
    public string ConfirmRoot(string id) => desktop.ConfirmRoot(id);
    /// <inheritdoc/>
    public void SetLimits(Limit upload, Limit download) => desktop.SetLimits(upload, download);
    /// <inheritdoc/>
    public Settings Settings() => desktop.Settings();
    /// <inheritdoc/>
    public void SaveSettings(Settings settings) => desktop.SaveSettings(settings);
    /// <inheritdoc/>
    public ISigningIn SignIn(string server, string folder, string deviceName) => new CoreSigningIn(desktop.SignIn(server, folder, deviceName));
    /// <inheritdoc/>
    public void SignOut(string id) => desktop.SignOut(id);
    /// <inheritdoc/>
    public void RemoveAccount(string id) => desktop.RemoveAccount(id);
    /// <inheritdoc/>
    public string? LastServer() => desktop.LastServer();
    /// <inheritdoc/>
    public void StartService(string id) => desktop.StartService(id);
    /// <inheritdoc/>
    public void StopService(string id) => desktop.StopService(id);

    private sealed class CoreSigningIn(SignIn signIn) : ISigningIn
    {
        public ConnectEvent NextEvent() => signIn.NextEvent();
        public void Cancel() => signIn.Cancel();
    }
}

/// <summary>The words a failed call shows: the service's or the shared code's own.</summary>
public static class Errors
{
    /// <summary>What to show for <paramref name="e"/>.</summary>
    public static string Text(Exception e) => e switch
    {
        DesktopException.Refused r => r.@reason,
        DesktopException.Failed f => f.@detail,
        DesktopException.NotRunning => "Not running",
        DesktopException.NoAccount => "No such account",
        _ => e.Message,
    };
}
