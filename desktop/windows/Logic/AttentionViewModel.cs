using System.Collections.ObjectModel;
using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;

namespace Hearth.Desktop.Logic;

/// <summary>
/// Needs attention (docs/plans/desktop.md, section 3.3): the service's
/// stop with its one action (the shared code's <c>stop_action</c>), the
/// large removal that waits with Keep files and Allow, and the items not synced with
/// their reasons, for the account the hub shows.
/// </summary>
public sealed class AttentionViewModel : Observable
{
    private readonly Hub hub;
    private readonly IShell shell;
    private string? accountId;
    // Which large removal is drawn, for its answer to name.
    private ulong? token;
    private string root = "";
    private string? stopReason;
    private StopAction? stopAction;
    private string? error;
    private bool busy;

    /// <summary>The screen over <paramref name="hub"/>, kept current by its refreshes.</summary>
    public AttentionViewModel(Hub hub, IShell shell)
    {
        this.hub = hub;
        this.shell = shell;
        hub.Refreshed += () => Apply(hub.Current);
    }

    /// <summary>"Sign in again" was chosen and the account is signed out: the app shows sign-in for it.</summary>
    public event Action<Account>? SignInAgain;

    /// <summary>Large changes that wait.</summary>
    public ObservableCollection<MassChangeItem> MassChanges { get; } = [];

    /// <summary>Items not synced.</summary>
    public ObservableCollection<ProblemItem> Problems { get; } = [];

    /// <summary>Why the service stopped (its words); null when it did not.</summary>
    public string? StopReason { get => stopReason; private set { if (Set(ref stopReason, value)) { Raise(nameof(HasStop)); } } }

    /// <summary>Whether the service stopped.</summary>
    public bool HasStop => stopReason is not null;

    /// <summary>The stop's one action's label.</summary>
    public string StopActionLabel => stopAction is { } a ? Format.StopAction(a) : "";

    /// <summary>Whether there are large changes.</summary>
    public bool HasMassChanges => MassChanges.Count > 0;

    /// <summary>Whether there are items not synced.</summary>
    public bool HasProblems => Problems.Count > 0;

    /// <summary>Whether nothing waits.</summary>
    public bool IsClear => !HasStop && !HasMassChanges && !HasProblems;

    /// <summary>The last action's failure.</summary>
    public string? Error { get => error; private set { if (Set(ref error, value)) { Raise(nameof(HasError)); } } }

    /// <summary>Whether the last action failed.</summary>
    public bool HasError => error is not null;

    /// <summary>Whether an action is under way.</summary>
    public bool Busy { get => busy; private set => Set(ref busy, value); }

    /// <summary>What the screen draws for <paramref name="status"/>.</summary>
    public void Apply(AccountStatus? status)
    {
        accountId = status?.Account.Id;
        var report = status?.Report;
        token = report?.MassChangeToken;
        root = report?.Root ?? status?.Account.Folder ?? "";
        // None too while it only waits for the large removal's answer.
        stopAction = report is null ? null : HearthDesktopMethods.StopAction(report);
        StopReason = stopAction is null ? null : report?.Stopped ?? "Stopped";
        Lists.Sync(MassChanges, report?.MassChange.Select((m, i) => MassChangeItem.Of(m, i == 0 ? report.MassRemovedBefore : 0)).ToList() ?? [], m => m.Key, (_, _) => { });
        Lists.Sync(Problems, report?.Problems.Select(p => ProblemItem.Of(p, root)).ToList() ?? [], p => p.Key, (_, _) => { });
        Raise(nameof(StopActionLabel));
        Raise(nameof(HasMassChanges));
        Raise(nameof(HasProblems));
        Raise(nameof(IsClear));
    }

    /// <summary>Allow: the large change goes on.</summary>
    public Task AllowAsync() => Answer(hub.Hearth.Approve);

    /// <summary>Keep files: what the large removal would take stays.</summary>
    public Task KeepFilesAsync() => Answer(hub.Hearth.KeepFiles);

    private Task Answer(Func<string, ulong?, string> answer)
    {
        var shown = token;
        return Act(id => answer(id, shown));
    }

    /// <summary>The stop's one action.</summary>
    public Task RunStopActionAsync()
    {
        switch (stopAction)
        {
            case StopAction.ConfirmServer:
                return Act(id => hub.Hearth.ConfirmInstance(id));
            case StopAction.ConfirmFolder:
                return Act(id => hub.Hearth.ConfirmRoot(id));
            case StopAction.SignInAgain:
                return SignInAgainAsync();
            default:
                return Act(id => hub.Hearth.Resume(id));
        }
    }

    /// <summary>Signs the account out (Hearth ended its device already), then asks for its sign-in.</summary>
    private async Task SignInAgainAsync()
    {
        if (hub.Current?.Account is not { } account || Busy)
        {
            return;
        }
        await Act(id =>
        {
            hub.Hearth.SignOut(id);
            return "";
        });
        if (!HasError)
        {
            SignInAgain?.Invoke(account);
        }
    }

    /// <summary>Shows an item not synced in its folder.</summary>
    public void ShowInFolder(ProblemItem item) => shell.ShowInFolder(item.LocalPath);

    private async Task Act(Func<string, string> call)
    {
        if (accountId is not { } id || Busy)
        {
            return;
        }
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

/// <summary>A large removal or overwrite that waits for Allow.</summary>
/// <param name="Key">The mount and side, which tell two apart.</param>
/// <param name="Title">"Large removal on Hearth".</param>
/// <param name="Detail">"1,204 items · 16 removed already".</param>
/// <param name="Examples">A few of their paths.</param>
public sealed record MassChangeItem(string Key, string Title, string Detail, IReadOnlyList<string> Examples)
{
    /// <summary>The item for the service's line; <paramref name="before"/> items were removed already.</summary>
    public static MassChangeItem Of(MassChangeLine line, ulong before) =>
        new($"{line.Mount}\n{line.Side}", $"Large removal on {line.Side}",
            Format.Count(line.Count, "item", "items") + (before > 0 ? $" · {Format.Count(before, "item", "items")} removed already" : ""),
            line.Examples);
}

/// <summary>An item not synced, with the reason.</summary>
/// <param name="Key">Its path.</param>
/// <param name="Name">Its name.</param>
/// <param name="Folder">The folder it is in.</param>
/// <param name="Reason">Why it is not synced (the service's words).</param>
/// <param name="LocalPath">Where it is on disk.</param>
public sealed record ProblemItem(string Key, string Name, string Folder, string Reason, string LocalPath)
{
    /// <summary>The item for the service's line under <paramref name="root"/>.</summary>
    public static ProblemItem Of(ProblemLine line, string root) =>
        new(line.Path, Format.Name(line.Path), Format.Folder(line.Path, root), line.Reason, Paths.Local(root, line.Path));
}
