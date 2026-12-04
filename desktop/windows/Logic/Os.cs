namespace Hearth.Desktop.Logic;

/// <summary>
/// The OS's pieces the view models ask for, filled by the app (Explorer,
/// the browser, the Recycle Bin) and by a fake in the tests. Paths are
/// the OS's own (the synced folder joined with an item's path).
/// </summary>
public interface IShell
{
    /// <summary>Opens a web page in the person's browser.</summary>
    void OpenUri(string uri);
    /// <summary>Opens a file or folder with its app (Explorer for a folder).</summary>
    void Open(string path);
    /// <summary>Opens the folder holding <paramref name="path"/> with it selected.</summary>
    void ShowInFolder(string path);
    /// <summary>Moves a file to the Recycle Bin (it can be restored there).</summary>
    void Trash(string path);
    /// <summary>Renames or moves a file.</summary>
    void Move(string from, string to);
    /// <summary>Whether a file or folder is at <paramref name="path"/>.</summary>
    bool Exists(string path);
}

/// <summary>
/// Starting the app when the person signs in to Windows: the package's
/// StartupTask in the MSIX, the current user's Run key in the unpackaged
/// build. The one setting is <c>Settings.StartAtLogin</c>; this applies it.
/// </summary>
public interface IStartup
{
    /// <summary>Turns starting at sign-in on or off; false when Windows refused.</summary>
    Task<bool> Apply(bool enabled);
}

/// <summary>Where an item of a synced folder is on disk.</summary>
public static class Paths
{
    /// <summary>
    /// The synced folder <paramref name="root"/> joined with an item's path
    /// as the service writes it (names joined by '/').
    /// </summary>
    public static string Local(string root, string path) =>
        path.Length == 0 ? root : Path.Combine(root, path.Replace('/', Path.DirectorySeparatorChar));
}
