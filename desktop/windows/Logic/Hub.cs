using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;

namespace Hearth.Desktop.Logic;

/// <summary>
/// What the app knows of its accounts' services: the last status of each
/// and the one tray state for all, asked again by <see cref="RefreshAsync"/>
/// (the app's timer: often while the panel is open, seldom otherwise).
/// Every screen reads the same answer, so the tray icon and the panel
/// never disagree.
/// </summary>
public sealed class Hub(IHearth hearth) : Observable
{
    private bool refreshing;
    private string? chosen;

    /// <summary>The shared code, for the screens' own calls.</summary>
    public IHearth Hearth { get; } = hearth;

    /// <summary>Each account's last status, in the order they were added.</summary>
    public IReadOnlyList<AccountStatus> Statuses { get; private set; } = [];

    /// <summary>The tray's state; null until the first answer.</summary>
    public TrayView? Overall { get; private set; }

    /// <summary>
    /// The account the panel and the screens show: the one chosen, else the
    /// first; null when there is none.
    /// </summary>
    public AccountStatus? Current => Statuses.FirstOrDefault(s => s.Account.Id == chosen) ?? Statuses.FirstOrDefault();

    /// <summary>After each answer, on the UI thread.</summary>
    public event Action? Refreshed;

    /// <summary>Shows account <paramref name="id"/>.</summary>
    public void Choose(string id)
    {
        chosen = id;
        Raise(nameof(Current));
        Refreshed?.Invoke();
    }

    /// <summary>Asks every service again; a refresh already under way is not doubled.</summary>
    public async Task RefreshAsync()
    {
        if (refreshing)
        {
            return;
        }
        refreshing = true;
        try
        {
            var (statuses, overall) = await Task.Run(() =>
            {
                var s = Hearth.Statuses();
                return (s, Hearth.Overall(s));
            });
            Statuses = statuses;
            Overall = overall;
            Raise(nameof(Statuses));
            Raise(nameof(Overall));
            Raise(nameof(Current));
            Refreshed?.Invoke();
        }
        finally
        {
            refreshing = false;
        }
    }

    /// <summary>
    /// Starts the service of every account whose service is not running
    /// (the app's start at sign-in to Windows starts the services), then
    /// asks again. A service that cannot start stays "Not running", which
    /// the panel shows with Start.
    /// </summary>
    public async Task StartServicesAsync()
    {
        await Task.Run(() =>
        {
            foreach (var status in Hearth.Statuses().Where(s => s.Report is null))
            {
                try
                {
                    Hearth.StartService(status.Account.Id);
                }
                catch (DesktopException)
                {
                    // Shown as "Not running" by the refresh below.
                }
            }
        });
        await RefreshAsync();
    }
}
