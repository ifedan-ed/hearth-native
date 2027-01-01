using System.Collections.ObjectModel;
using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;

namespace Hearth.Desktop.Logic;

/// <summary>
/// Conflicts (docs/plans/desktop.md, section 3.4): each conflict copy,
/// read back from its name by the shared code (the device and the time),
/// with its original where the service knows it: Open both, Show in folder,
/// Keep this copy (the copy takes the original's name and the original goes
/// to the Recycle Bin; not offered without a known original) and Keep both (the copy is renamed after its device and leaves
/// the list). The files are the synced folder's: the service syncs what
/// these do.
/// </summary>
public sealed class ConflictsViewModel : Observable
{
    private readonly Hub hub;
    private readonly IShell shell;
    private string? error;
    private bool busy;

    /// <summary>The screen over <paramref name="hub"/>, kept current by its refreshes.</summary>
    public ConflictsViewModel(Hub hub, IShell shell)
    {
        this.hub = hub;
        this.shell = shell;
        hub.Refreshed += () => Apply(hub.Current);
    }

    /// <summary>The conflict copies.</summary>
    public ObservableCollection<ConflictItem> Items { get; } = [];

    /// <summary>Whether there are none.</summary>
    public bool IsClear => Items.Count == 0;

    /// <summary>The last action's failure.</summary>
    public string? Error { get => error; private set { if (Set(ref error, value)) { Raise(nameof(HasError)); } } }

    /// <summary>Whether the last action failed.</summary>
    public bool HasError => error is not null;

    /// <summary>Whether an action is under way.</summary>
    public bool Busy { get => busy; private set => Set(ref busy, value); }

    /// <summary>What the screen draws for <paramref name="status"/>.</summary>
    public void Apply(AccountStatus? status)
    {
        var report = status?.Report;
        var root = report?.Root ?? status?.Account.Folder ?? "";
        Lists.Sync(Items, report?.Conflicts.Select(c => ConflictItem.Of(c, report.Originals, root)).ToList() ?? [], i => $"{i.Path}\n{i.Copy?.Original}", (_, _) => { });
        Raise(nameof(IsClear));
    }

    /// <summary>Opens the copy and the original.</summary>
    public void OpenBoth(ConflictItem item)
    {
        shell.Open(item.LocalCopy);
        if (item.LocalOriginal is { } original && shell.Exists(original))
        {
            shell.Open(original);
        }
    }

    /// <summary>Shows the copy in its folder.</summary>
    public void ShowInFolder(ConflictItem item) => shell.ShowInFolder(item.LocalCopy);

    /// <summary>Keep this copy: the copy in the original's place, the original to the Recycle Bin.</summary>
    public Task KeepThisAsync(ConflictItem item) => Act(() =>
    {
        if (item.Copy is { Original: not null } copy)
        {
            shell.Trash(Paths.Local(item.Root, HearthDesktopMethods.TakePlace(item.Root, copy)));
        }
    });

    /// <summary>Keep both: the copy is renamed after its device, beside the original.</summary>
    public Task KeepBothAsync(ConflictItem item) => Act(() =>
    {
        if (item.Copy is not { } copy)
        {
            return;
        }
        var number = 1u;
        string target;
        do
        {
            target = Paths.Local(item.Root, HearthDesktopMethods.KeptName(copy, number++));
        }
        while (shell.Exists(target));
        shell.Move(item.LocalCopy, target);
    });

    private async Task Act(Action change)
    {
        if (Busy)
        {
            return;
        }
        Busy = true;
        Error = null;
        try
        {
            await Task.Run(change);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Error = e.Message;
        }
        catch (DesktopException e)
        {
            Error = Errors.Text(e);
        }
        finally
        {
            Busy = false;
        }
        if (HasError)
        {
            // Drawn again from the files as they are now.
            Items.Clear();
        }
        await hub.RefreshAsync();
    }
}

/// <summary>One conflict copy as the screen shows it.</summary>
public sealed class ConflictItem
{
    private ConflictItem(string path, string root, ConflictCopy? copy)
    {
        Path = path;
        Root = root;
        Copy = copy;
        Name = Format.Name(path);
        Folder = Format.Folder(path, root);
        LocalCopy = Paths.Local(root, path);
        LocalOriginal = copy?.Original is { } original ? Paths.Local(root, original) : null;
        Original = copy is null ? "" : Format.Name(copy.Original ?? copy.Name);
        Made = copy is null ? "" : $"{copy.Device} · {Format.WallClock(copy.Made)}";
    }

    /// <summary>The copy, from the synced folder.</summary>
    public string Path { get; }
    /// <summary>The synced folder.</summary>
    public string Root { get; }
    /// <summary>The copy as the shared code read it when the row was made; null for a name it does not know.</summary>
    public ConflictCopy? Copy { get; }
    /// <summary>The copy's name.</summary>
    public string Name { get; }
    /// <summary>The folder it is in.</summary>
    public string Folder { get; }
    /// <summary>The original's name; where it is not known, the copy's without its marker.</summary>
    public string Original { get; }
    /// <summary>The device and time of the copy's version: "laptop · 04/12/2026 09:12".</summary>
    public string Made { get; }
    /// <summary>The copy on disk.</summary>
    public string LocalCopy { get; }
    /// <summary>The original on disk; null where the service does not know it.</summary>
    public string? LocalOriginal { get; }
    /// <summary>Whether the copy's name was read (Keep both needs it).</summary>
    public bool CanKeep => Copy is not null;
    /// <summary>Whether the original is known (Open both and Keep this copy need it).</summary>
    public bool HasOriginal => LocalOriginal is not null;

    /// <summary>The item for a conflict copy's path under <paramref name="root"/>, with the same report's originals.</summary>
    public static ConflictItem Of(string path, OriginalLine[] originals, string root) =>
        new(path, root, HearthDesktopMethods.ConflictCopy(root, path, originals));
}
