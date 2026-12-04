using System.Globalization;
using Hearth.Desktop.Core.Types;

namespace Hearth.Desktop.Logic;

/// <summary>
/// The few words and numbers the screens show, in one place: sizes, how
/// long ago, an item's name and folder, what happened to it. Labels only,
/// never a sentence (AGENTS.md). Sizes in Explorer's units (1 KB = 1024
/// bytes) so they match what the person sees in the folder.
/// </summary>
public static class Format
{
    private static readonly string[] Units = ["bytes", "KB", "MB", "GB", "TB"];

    /// <summary>"820 KB", "4.2 MB", "38 MB": one decimal under ten.</summary>
    public static string Size(ulong bytes)
    {
        if (bytes < 1024)
        {
            return bytes == 1 ? "1 byte" : $"{bytes} bytes";
        }
        double value = bytes;
        var unit = 0;
        while (value >= 1024 && unit < Units.Length - 1)
        {
            value /= 1024;
            unit++;
        }
        var number = value < 10 ? value.ToString("0.#", CultureInfo.CurrentCulture) : Math.Round(value).ToString("0", CultureInfo.CurrentCulture);
        return $"{number} {Units[unit]}";
    }

    /// <summary>"1.2 MB of 4.2 MB".</summary>
    public static string Progress(ulong done, ulong size) => $"{Size(done)} of {Size(size)}";

    /// <summary>
    /// How long ago <paramref name="at"/> was, from <paramref name="now"/>
    /// (both seconds since 1970): "Just now", "5 min ago", "3 hr ago",
    /// "Yesterday", then the date.
    /// </summary>
    public static string Ago(long at, long now)
    {
        var seconds = Math.Max(0, now - at);
        if (seconds < 60)
        {
            return "Just now";
        }
        if (seconds < 3600)
        {
            return $"{seconds / 60} min ago";
        }
        if (seconds < 86_400)
        {
            return $"{seconds / 3600} hr ago";
        }
        var day = DateTimeOffset.FromUnixTimeSeconds(at).ToLocalTime().Date;
        var today = DateTimeOffset.FromUnixTimeSeconds(now).ToLocalTime().Date;
        return (today - day).Days == 1 ? "Yesterday" : day.ToString("d MMM", CultureInfo.CurrentCulture);
    }

    /// <summary>
    /// A wall-clock time as the engine wrote it (seconds since 1970 of the
    /// device's local time, no zone) in the person's short date and time.
    /// </summary>
    public static string WallClock(long localSeconds) =>
        DateTime.UnixEpoch.AddSeconds(localSeconds).ToString("g", CultureInfo.CurrentCulture);

    /// <summary>The last name of a path (names joined by '/').</summary>
    public static string Name(string path)
    {
        var at = path.LastIndexOf('/');
        return at < 0 ? path : path[(at + 1)..];
    }

    /// <summary>
    /// The name of the folder an item is in; the synced folder's own name
    /// (<paramref name="root"/>'s last name) for an item at its top.
    /// </summary>
    public static string Folder(string path, string root)
    {
        var at = path.LastIndexOf('/');
        if (at >= 0)
        {
            return Name(path[..at]);
        }
        var trimmed = root.TrimEnd('/', '\\');
        var cut = trimmed.LastIndexOfAny(['/', '\\']);
        return cut < 0 ? trimmed : trimmed[(cut + 1)..];
    }

    /// <summary>What happened to an item, in one word or two.</summary>
    public static string Activity(ActivityKind kind) => kind switch
    {
        ActivityKind.Uploaded => "Uploaded",
        ActivityKind.Downloaded => "Downloaded",
        ActivityKind.Removed => "Removed",
        ActivityKind.Moved => "Moved",
        ActivityKind.Conflict => "Conflict copy",
        _ => kind.ToString(),
    };

    /// <summary>A number with the person's digit grouping: "1,204".</summary>
    public static string Number(ulong n) => n.ToString("N0", CultureInfo.CurrentCulture);

    /// <summary>A count with its noun: "1 item", "1,204 items".</summary>
    public static string Count(ulong n, string one, string many) => n == 1 ? $"1 {one}" : $"{Number(n)} {many}";

    /// <summary>The label of a stop's one action.</summary>
    public static string StopAction(Core.Types.StopAction action) => action switch
    {
        Core.Types.StopAction.ConfirmServer => "Confirm server",
        Core.Types.StopAction.ConfirmFolder => "Confirm folder",
        Core.Types.StopAction.SignInAgain => "Sign in again",
        _ => "Try again",
    };
}
