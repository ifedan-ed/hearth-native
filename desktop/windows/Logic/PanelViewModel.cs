using System.Collections.ObjectModel;
using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;

namespace Hearth.Desktop.Logic;

/// <summary>
/// The tray's panel (docs/plans/desktop.md, section 3.2): the state line,
/// the transfers in progress, recent activity, and the foot's actions,
/// for the account the hub shows. <see cref="Apply"/> turns a status into
/// what is drawn; the actions run on a background task and ask the hub
/// again after.
/// </summary>
public sealed class PanelViewModel : Observable
{
    private readonly Hub hub;
    private readonly IShell shell;
    private readonly Func<long> now;
    private AccountStatus? shown;
    private TrayState state = TrayState.SignedOut;
    private string stateLabel = "Signed out";
    private string where = "";
    private string? attention;
    private string? conflicts;
    private string? recovered;
    private string? error;
    private bool busy;
    private bool live = true;

    /// <summary>A panel over <paramref name="hub"/>; <paramref name="now"/> gives seconds since 1970.</summary>
    public PanelViewModel(Hub hub, IShell shell, Func<long> now)
    {
        this.hub = hub;
        this.shell = shell;
        this.now = now;
        hub.Refreshed += () =>
        {
            if (live)
            {
                Apply(hub.Current);
            }
            else
            {
                // Unseen: the account is kept for the menu's Pause and
                // Open folder, and nothing is raised, so nothing redraws.
                shown = hub.Current;
            }
        };
    }

    /// <summary>
    /// Whether the panel follows each refresh (true while it can be seen).
    /// A panel at rest (closed a while) stops, so a refresh changes nothing
    /// on the screen and the memory the app gave back stays given back;
    /// set true again, it shows the latest status at once.
    /// </summary>
    public bool Live
    {
        get => live;
        set
        {
            if (live == value)
            {
                return;
            }
            live = value;
            if (value)
            {
                Apply(hub.Current);
            }
        }
    }

    /// <summary>Transfers in progress.</summary>
    public ObservableCollection<TransferItem> Transfers { get; } = [];

    /// <summary>Recent activity, newest first.</summary>
    public ObservableCollection<ActivityItem> Activity { get; } = [];

    /// <summary>The state's icon.</summary>
    public TrayState State { get => state; private set => Set(ref state, value); }

    /// <summary>The state line: "Up to date", "Syncing 3 files".</summary>
    public string StateLabel { get => stateLabel; private set => Set(ref stateLabel, value); }

    /// <summary>Who and where: "ada · hearth.example".</summary>
    public string Where { get => where; private set => Set(ref where, value); }

    /// <summary>The attention row's title; null when nothing waits.</summary>
    public string? Attention { get => attention; private set { if (Set(ref attention, value)) { Raise(nameof(HasAttention)); } } }

    /// <summary>Whether something waits for the person.</summary>
    public bool HasAttention => attention is not null;

    /// <summary>The conflicts row's title ("2 conflicts"); null without any.</summary>
    public string? Conflicts { get => conflicts; private set { if (Set(ref conflicts, value)) { Raise(nameof(HasConflicts)); } } }

    /// <summary>Whether there are conflict copies.</summary>
    public bool HasConflicts => conflicts is not null;

    /// <summary>The recovered row's title ("2 recovered items"); null without any.</summary>
    public string? Recovered { get => recovered; private set { if (Set(ref recovered, value)) { Raise(nameof(HasRecovered)); } } }

    /// <summary>Whether the service keeps recovered items for the person.</summary>
    public bool HasRecovered => recovered is not null;

    /// <summary>The last action's failure, shown until the next action.</summary>
    public string? Error { get => error; private set { if (Set(ref error, value)) { Raise(nameof(HasError)); } } }

    /// <summary>Whether the last action failed.</summary>
    public bool HasError => error is not null;

    /// <summary>Whether an action is under way (its button waits).</summary>
    public bool Busy { get => busy; private set => Set(ref busy, value); }

    /// <summary>Whether there is an account to show.</summary>
    public bool HasAccount => shown is not null;

    /// <summary>Whether the service is not running (Start shows).</summary>
    public bool NotRunning => shown is { Report: null };

    /// <summary>Whether the person paused syncing.</summary>
    public bool Paused => shown?.Report?.State == Core.Types.State.PausedByYou;

    /// <summary>Pause or Resume, as the foot's button reads.</summary>
    public string PauseLabel => Paused ? "Resume syncing" : "Pause syncing";

    /// <summary>Whether there are transfers.</summary>
    public bool HasTransfers => Transfers.Count > 0;

    /// <summary>Whether there is recent activity.</summary>
    public bool HasActivity => Activity.Count > 0;

    /// <summary>The account shown, for the screens the panel opens.</summary>
    public AccountStatus? Shown => shown;

    /// <summary>What the panel draws for <paramref name="status"/> (none: signed out).</summary>
    public void Apply(AccountStatus? status)
    {
        shown = status;
        var report = status?.Report;
        State = status?.Tray.State ?? TrayState.SignedOut;
        StateLabel = status?.Tray.Label ?? "Signed out";
        Where = status is null ? "" : $"{status.Account.User} · {HearthDesktopMethods.ServerShown(status.Account.Server)}";
        Attention = report is null ? null : AttentionTitle(report);
        Conflicts = report is null || report.Conflicts.Length == 0 ? null : Format.Count((ulong)report.Conflicts.Length, "conflict", "conflicts");
        Recovered = report is null || report.Recovered == 0 ? null : Format.Count(report.Recovered, "recovered item", "recovered items");
        var root = report?.Root ?? status?.Account.Folder ?? "";
        Lists.Sync(Transfers, report?.Transfers.Select(t => TransferItem.Of(t, root)).ToList() ?? [], t => t.Path, (old, fresh) => old.Update(fresh));
        var at = now();
        Lists.Sync(Activity, report?.Activity.Select(a => ActivityItem.Of(a, root, at)).ToList() ?? [], a => a.Key, (old, fresh) => old.Update(fresh));
        foreach (var name in new[] { nameof(HasAccount), nameof(NotRunning), nameof(Paused), nameof(PauseLabel), nameof(HasTransfers), nameof(HasActivity), nameof(Shown) })
        {
            Raise(name);
        }
    }

    /// <summary>
    /// The attention row's title, the most pressing first (the state line
    /// above it already says "Needs attention"): the first large removal
    /// ("Large removal on Hearth"), then "Syncing stopped", then the count
    /// of items not synced; null when nothing waits.
    /// </summary>
    public static string? AttentionTitle(StatusReport report)
    {
        if (report.MassChange.Length > 0)
        {
            return MassChangeItem.Of(report.MassChange[0], 0).Title;
        }
        if (report.State == Core.Types.State.Stopped)
        {
            return "Syncing stopped";
        }
        return report.Problems.Length > 0 ? Format.Count((ulong)report.Problems.Length, "item not synced", "items not synced") : null;
    }

    /// <summary>Pauses, or resumes a paused service.</summary>
    public Task TogglePauseAsync()
    {
        var paused = Paused;
        return Act(id => paused ? hub.Hearth.Resume(id) : hub.Hearth.Pause(id));
    }

    /// <summary>Starts a service that is not running.</summary>
    public Task StartAsync() => Act(id => { hub.Hearth.StartService(id); return ""; });

    /// <summary>Opens the synced folder in Explorer.</summary>
    public void OpenFolder()
    {
        if (shown is not null)
        {
            shell.Open(shown.Report?.Root ?? shown.Account.Folder);
        }
    }

    /// <summary>Opens the folder that holds what was recovered.</summary>
    public void OpenRecovered()
    {
        if (shown?.Report is { } report && HearthDesktopMethods.RecoveredFolder(report) is { } folder)
        {
            shell.Open(Paths.Local(report.Root, folder));
        }
    }

    /// <summary>Opens the account's Hearth in the browser.</summary>
    public void OpenHearth()
    {
        if (shown is not null)
        {
            shell.OpenUri(shown.Account.Server);
        }
    }

    /// <summary>Opens an item of the activity.</summary>
    public void Open(ActivityItem item) => shell.Open(item.LocalPath);

    /// <summary>Shows an item of the activity in its folder.</summary>
    public void ShowInFolder(ActivityItem item) => shell.ShowInFolder(item.LocalPath);

    private async Task Act(Func<string, string> call)
    {
        if (shown is null || Busy)
        {
            return;
        }
        var id = shown.Account.Id;
        Busy = true;
        Error = null;
        try
        {
            await Task.Run(() => call(id));
        }
        catch (DesktopException e)
        {
            Error = Errors.Text(e);
        }
        finally
        {
            Busy = false;
        }
        await hub.RefreshAsync();
    }
}

/// <summary>One transfer in progress, kept while it moves so its bar is not redrawn.</summary>
public sealed class TransferItem : Observable
{
    private double percent;
    private string detail = "";

    private TransferItem(string path, string name, string folder, Direction direction)
    {
        Path = path;
        Name = name;
        Folder = folder;
        Direction = direction;
    }

    /// <summary>The item, from the synced folder.</summary>
    public string Path { get; }
    /// <summary>Its name.</summary>
    public string Name { get; }
    /// <summary>The folder it is in.</summary>
    public string Folder { get; }
    /// <summary>Which way it goes.</summary>
    public Direction Direction { get; }
    /// <summary>How far, 0 to 100.</summary>
    public double Percent { get => percent; private set => Set(ref percent, value); }
    /// <summary>"1.2 MB of 4.2 MB".</summary>
    public string Detail { get => detail; private set => Set(ref detail, value); }

    /// <summary>The item for a transfer under the synced folder <paramref name="root"/>.</summary>
    public static TransferItem Of(TransferLine line, string root)
    {
        var item = new TransferItem(line.Path, Format.Name(line.Path), Format.Folder(line.Path, root), line.Direction);
        item.Move(line.Done, line.Size);
        return item;
    }

    /// <summary>Takes <paramref name="fresh"/>'s progress.</summary>
    public void Update(TransferItem fresh)
    {
        Percent = fresh.Percent;
        Detail = fresh.Detail;
    }

    private void Move(ulong done, ulong size)
    {
        Percent = size == 0 ? 0 : Math.Min(100, 100.0 * done / size);
        Detail = Format.Progress(done, size);
    }
}

/// <summary>One finished operation of the recent activity.</summary>
public sealed class ActivityItem : Observable
{
    private string when = "";

    private ActivityItem(string key, string name, string what, string localPath)
    {
        Key = key;
        Name = name;
        What = what;
        LocalPath = localPath;
    }

    /// <summary>The item and the moment, which tell two operations apart.</summary>
    public string Key { get; }
    /// <summary>Its name.</summary>
    public string Name { get; }
    /// <summary>What happened and where: "Uploaded · Documents".</summary>
    public string What { get; }
    /// <summary>"5 min ago", moving on with each refresh.</summary>
    public string When { get => when; private set => Set(ref when, value); }
    /// <summary>The item on disk.</summary>
    public string LocalPath { get; }
    /// <summary>Whether it is still there to open (a removed item is not).</summary>
    public bool CanOpen { get; private init; }

    /// <summary>The item for <paramref name="line"/> under <paramref name="root"/>, at <paramref name="now"/>.</summary>
    public static ActivityItem Of(ActivityLine line, string root, long now) =>
        new($"{line.Path}\n{line.At}", Format.Name(line.Path), $"{Format.Activity(line.Kind)} · {Format.Folder(line.Path, root)}", Paths.Local(root, line.Path))
        {
            When = Format.Ago(line.At, now),
            CanOpen = line.Kind != ActivityKind.Removed,
        };

    /// <summary>Takes <paramref name="fresh"/>'s time.</summary>
    public void Update(ActivityItem fresh) => When = fresh.When;
}
