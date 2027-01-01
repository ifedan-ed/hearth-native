using System.Collections.ObjectModel;
using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;

namespace Hearth.Desktop.Logic;

/// <summary>
/// Settings, Account (docs/plans/desktop.md, section 3.5): each account
/// (the person, the server, the device's name, the folder) with Sign out
/// (the device is disconnected; the folder stays), and Add account.
/// </summary>
public sealed class AccountsViewModel : Observable
{
    private readonly Hub hub;
    private string? error;
    private bool busy;

    /// <summary>The page over <paramref name="hub"/>, kept current by its refreshes.</summary>
    public AccountsViewModel(Hub hub)
    {
        this.hub = hub;
        hub.Refreshed += Apply;
    }

    /// <summary>After an account was signed out (the app shows sign-in when none is left).</summary>
    public event Action? SignedOut;

    /// <summary>Says why a sign-out failed and asks what to do (the app's dialog).</summary>
    public Func<string, Task<AfterFailedSignOut>>? AskAfterFailure { get; set; }

    /// <summary>The accounts.</summary>
    public ObservableCollection<AccountRow> Items { get; } = [];

    /// <summary>The last action's failure.</summary>
    public string? Error { get => error; private set { if (Set(ref error, value)) { Raise(nameof(HasError)); } } }

    /// <summary>Whether the last action failed.</summary>
    public bool HasError => error is not null;

    /// <summary>Whether a sign-out is under way.</summary>
    public bool Busy { get => busy; private set => Set(ref busy, value); }

    /// <summary>Draws the hub's accounts.</summary>
    public void Apply() => Lists.Sync(Items, hub.Statuses.Select(AccountRow.Of).ToList(), r => r.Id, (_, _) => { });

    /// <summary>Sign out.</summary>
    public async Task SignOutAsync(AccountRow row)
    {
        if (Busy)
        {
            return;
        }
        Busy = true;
        Error = null;
        try
        {
            var next = AfterFailedSignOut.TryAgain;
            while (next == AfterFailedSignOut.TryAgain)
            {
                try
                {
                    await Task.Run(() => hub.Hearth.SignOut(row.Id));
                    SignedOut?.Invoke();
                    break;
                }
                catch (DesktopException e) when (AskAfterFailure is not null)
                {
                    next = await AskAfterFailure(Errors.Text(e));
                }
            }
            if (next == AfterFailedSignOut.Remove)
            {
                await Task.Run(() => hub.Hearth.RemoveAccount(row.Id));
                SignedOut?.Invoke();
            }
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

/// <summary>What the person chose after a sign-out that failed.</summary>
public enum AfterFailedSignOut
{
    /// <summary>Leave the account as it is.</summary>
    Cancel,
    /// <summary>Sign out again.</summary>
    TryAgain,
    /// <summary>Remove the account from this computer alone.</summary>
    Remove,
}

/// <summary>One account on the Account page.</summary>
/// <param name="Id">The app's id for it.</param>
/// <param name="User">Whose files.</param>
/// <param name="Server">The server, as the field shows it.</param>
/// <param name="Device">The device's name (the service's word; its id while it is not running).</param>
/// <param name="Folder">The synced folder.</param>
public sealed record AccountRow(string Id, string User, string Server, string Device, string Folder)
{
    /// <summary>The row for an account's status.</summary>
    public static AccountRow Of(AccountStatus s) =>
        new(s.Account.Id, s.Account.User, HearthDesktopMethods.ServerShown(s.Account.Server), s.Report?.Device ?? s.Account.Device, s.Account.Folder);
}

/// <summary>
/// Settings, Folders: selective sync as a tree of Hearth's folders with
/// checks (the service's <c>folders</c>, <c>exclude</c> and
/// <c>include</c>). A folder under one left out is left out too and
/// cannot be checked on its own; a choice that waits shows as such.
/// </summary>
public sealed class FoldersViewModel : Observable
{
    private readonly IHearth hearth;
    private string? accountId;
    private string? error;
    private bool busy;
    private bool loaded;

    /// <summary>The page over the shared code.</summary>
    public FoldersViewModel(IHearth hearth) => this.hearth = hearth;

    /// <summary>The top folders, each with its children.</summary>
    public ObservableCollection<FolderNode> Roots { get; } = [];

    /// <summary>The last action's failure (the service's words).</summary>
    public string? Error { get => error; private set { if (Set(ref error, value)) { Raise(nameof(HasError)); } } }

    /// <summary>Whether the last action failed.</summary>
    public bool HasError => error is not null;

    /// <summary>Whether a change is under way.</summary>
    public bool Busy { get => busy; private set => Set(ref busy, value); }

    /// <summary>Whether the first answer came.</summary>
    public bool Loaded { get => loaded; private set => Set(ref loaded, value); }

    /// <summary>Asks account <paramref name="id"/>'s service for its folders.</summary>
    public async Task LoadAsync(string id)
    {
        accountId = id;
        try
        {
            var lines = await Task.Run(() => hearth.Folders(id));
            Merge(lines);
            Error = null;
        }
        catch (DesktopException e)
        {
            Error = Errors.Text(e);
        }
        Loaded = true;
    }

    /// <summary>The person checked or cleared <paramref name="node"/>.</summary>
    internal async Task ChooseAsync(FolderNode node, bool synced)
    {
        if (accountId is not { } id)
        {
            return;
        }
        Busy = true;
        Error = null;
        try
        {
            await Task.Run(() => synced ? hearth.Include(id, node.Path) : hearth.Exclude(id, node.Path));
        }
        catch (DesktopException e)
        {
            Error = Errors.Text(e);
        }
        finally
        {
            Busy = false;
        }
        await LoadAsync(id);
    }

    /// <summary>
    /// Builds the tree from the service's lines, keeping the nodes already
    /// shown (their expansion stays): a folder's parent is the line whose
    /// path is its path up to the last '/'; one whose parent is not listed
    /// sits at the top under its whole path.
    /// </summary>
    public void Merge(IReadOnlyList<FolderLine> lines)
    {
        var byPath = new Dictionary<string, FolderNode>();
        foreach (var node in All(Roots))
        {
            byPath[node.Path] = node;
        }
        var known = lines.Select(l => l.Path).ToHashSet();
        var nodes = new List<FolderNode>();
        var roots = new List<FolderNode>();
        var children = new Dictionary<string, List<FolderNode>>();
        foreach (var line in lines.OrderBy(l => l.Path, StringComparer.OrdinalIgnoreCase))
        {
            var cut = line.Path.LastIndexOf('/');
            var parent = cut > 0 ? line.Path[..cut] : null;
            var listed = parent is not null && known.Contains(parent);
            if (!byPath.TryGetValue(line.Path, out var node))
            {
                node = new FolderNode(this, line.Path, listed ? line.Path[(cut + 1)..] : line.Path);
            }
            node.Take(HearthDesktopMethods.FolderChoice(line), line.State);
            nodes.Add(node);
            if (listed)
            {
                if (!children.TryGetValue(parent!, out var list))
                {
                    children[parent!] = list = [];
                }
                list.Add(node);
            }
            else
            {
                roots.Add(node);
            }
        }
        foreach (var node in nodes)
        {
            Lists.Sync(node.Children, children.TryGetValue(node.Path, out var list) ? list : [], n => n.Path, (_, _) => { });
        }
        Lists.Sync(Roots, roots, n => n.Path, (_, _) => { });
        foreach (var root in Roots)
        {
            root.Enable(true);
        }
    }

    private static IEnumerable<FolderNode> All(IEnumerable<FolderNode> nodes) =>
        nodes.SelectMany(n => new[] { n }.Concat(All(n.Children)));
}

/// <summary>One folder of the Folders tree.</summary>
public sealed class FolderNode : Observable
{
    private readonly FoldersViewModel owner;
    private bool isChecked;
    private bool isEnabled = true;
    private string note = "";

    internal FolderNode(FoldersViewModel owner, string path, string name)
    {
        this.owner = owner;
        Path = path;
        Name = name;
    }

    /// <summary>The folder, from the synced folder.</summary>
    public string Path { get; }
    /// <summary>What the tree shows.</summary>
    public string Name { get; }
    /// <summary>The folders in it.</summary>
    public ObservableCollection<FolderNode> Children { get; } = [];

    /// <summary>Synced to this device; setting it asks the service.</summary>
    public bool IsChecked
    {
        get => isChecked;
        set
        {
            if (Set(ref isChecked, value))
            {
                _ = owner.ChooseAsync(this, value);
            }
        }
    }

    /// <summary>Whether its check can change (its parent is synced).</summary>
    public bool IsEnabled { get => isEnabled; private set => Set(ref isEnabled, value); }

    /// <summary>"Waiting", or the service's own word for a state this app does not know.</summary>
    public string Note { get => note; private set { if (Set(ref note, value)) { Raise(nameof(HasNote)); } } }

    /// <summary>Whether there is a note.</summary>
    public bool HasNote => note.Length > 0;

    internal void Take(FolderChoice? choice, string word)
    {
        // Set the field, not the property: this is the service's answer,
        // not the person's choice.
        if (isChecked != (choice == FolderChoice.Synced))
        {
            isChecked = choice == FolderChoice.Synced;
            Raise(nameof(IsChecked));
        }
        Note = choice switch
        {
            FolderChoice.Waiting => "Waiting",
            null => word,
            _ => "",
        };
    }

    internal void Enable(bool parentSynced)
    {
        IsEnabled = parentSynced;
        foreach (var child in Children)
        {
            child.Enable(parentSynced && isChecked);
        }
    }
}

/// <summary>
/// Settings, Network: the upload and download limits (none, or a rate in
/// KB/s), sent to every account's service and kept in the settings.
/// </summary>
public sealed class NetworkViewModel(IHearth hearth) : Observable
{
    private bool uploadLimited;
    private bool downloadLimited;
    private double uploadRate = double.NaN;
    private double downloadRate = double.NaN;
    private string? error;

    /// <summary>Whether uploads are limited.</summary>
    public bool UploadLimited { get => uploadLimited; set { if (Set(ref uploadLimited, value)) { _ = ApplyAsync(); } } }
    /// <summary>Whether downloads are limited.</summary>
    public bool DownloadLimited { get => downloadLimited; set { if (Set(ref downloadLimited, value)) { _ = ApplyAsync(); } } }
    /// <summary>The upload limit in KB/s (NaN until typed).</summary>
    public double UploadRate { get => uploadRate; set { if (Set(ref uploadRate, value)) { _ = ApplyAsync(); } } }
    /// <summary>The download limit in KB/s (NaN until typed).</summary>
    public double DownloadRate { get => downloadRate; set { if (Set(ref downloadRate, value)) { _ = ApplyAsync(); } } }

    /// <summary>The last change's failure (a service that does not take limits says so).</summary>
    public string? Error { get => error; private set { if (Set(ref error, value)) { Raise(nameof(HasError)); } } }

    /// <summary>Whether the last change failed.</summary>
    public bool HasError => error is not null;

    /// <summary>Reads the kept limits.</summary>
    public async Task LoadAsync()
    {
        var s = await Task.Run(hearth.Settings);
        (uploadLimited, uploadRate) = Read(s.Upload);
        (downloadLimited, downloadRate) = Read(s.Download);
        foreach (var n in new[] { nameof(UploadLimited), nameof(UploadRate), nameof(DownloadLimited), nameof(DownloadRate) })
        {
            Raise(n);
        }
    }

    /// <summary>
    /// The limit a direction's two controls give: a rate when limited and a
    /// whole number above 0 is typed, none otherwise (a limit switched on
    /// with no rate yet limits nothing until one is typed).
    /// </summary>
    public static Limit LimitOf(bool limited, double rate) =>
        limited && !double.IsNaN(rate) && rate >= 1 && rate <= uint.MaxValue ? new Limit.Rate((uint)Math.Round(rate)) : new Limit.None();

    private static (bool, double) Read(Limit limit) => limit is Limit.Rate r ? (true, r.KibPerSecond) : (false, double.NaN);

    private async Task ApplyAsync()
    {
        var up = LimitOf(uploadLimited, uploadRate);
        var down = LimitOf(downloadLimited, downloadRate);
        try
        {
            await Task.Run(() => hearth.SetLimits(up, down));
            Error = null;
        }
        catch (DesktopException e)
        {
            Error = Errors.Text(e);
        }
    }
}

/// <summary>
/// Settings, General: start at sign-in to Windows (the one setting, applied
/// by <see cref="IStartup"/>), notifications, and the version.
/// </summary>
public sealed class GeneralViewModel(IHearth hearth, IStartup startup, string version) : Observable
{
    private bool startAtLogin;
    private bool notifications;
    private string? error;

    /// <summary>The app's version.</summary>
    public string Version { get; } = version;

    /// <summary>Start Hearth when the person signs in to Windows.</summary>
    public bool StartAtLogin { get => startAtLogin; set { if (Set(ref startAtLogin, value)) { _ = SaveStartAsync(value); } } }

    /// <summary>Show Windows' notifications (conflicts, attention).</summary>
    public bool Notifications { get => notifications; set { if (Set(ref notifications, value)) { _ = SaveAsync(s => s with { Notifications = value }); } } }

    /// <summary>The last change's failure.</summary>
    public string? Error { get => error; private set { if (Set(ref error, value)) { Raise(nameof(HasError)); } } }

    /// <summary>Whether the last change failed.</summary>
    public bool HasError => error is not null;

    /// <summary>Reads the settings.</summary>
    public async Task LoadAsync()
    {
        var s = await Task.Run(hearth.Settings);
        startAtLogin = s.StartAtLogin;
        notifications = s.Notifications;
        Raise(nameof(StartAtLogin));
        Raise(nameof(Notifications));
    }

    private async Task SaveStartAsync(bool enabled)
    {
        if (!await startup.Apply(enabled))
        {
            // Windows refused (the person turned it off in Task Manager's
            // Startup apps): the switch shows what is true.
            startAtLogin = !enabled;
            Raise(nameof(StartAtLogin));
            Error = "Turned off in Windows' startup apps";
            return;
        }
        await SaveAsync(s => s with { StartAtLogin = enabled });
    }

    private async Task SaveAsync(Func<Settings, Settings> change)
    {
        try
        {
            await Task.Run(() => hearth.SaveSettings(change(hearth.Settings())));
            Error = null;
        }
        catch (DesktopException e)
        {
            Error = Errors.Text(e);
        }
    }
}
