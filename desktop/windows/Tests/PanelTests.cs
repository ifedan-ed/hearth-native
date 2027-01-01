using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;
using Hearth.Desktop.Logic;

namespace Hearth.Desktop.Tests;

public class PanelTests
{
    private const long Now = 1_796_375_525;
    private readonly FakeHearth hearth = new();
    private readonly FakeShell shell = new();
    private readonly Hub hub;
    private readonly PanelViewModel panel;

    public PanelTests()
    {
        hub = new Hub(hearth);
        panel = new PanelViewModel(hub, shell, () => Now);
    }

    [Fact]
    public async Task A_resting_panel_changes_nothing_until_it_is_live_again()
    {
        hearth.Status.Add(Reports.Status(Reports.Make(), TrayState.UpToDate, "Up to date"));
        await hub.RefreshAsync();
        panel.Live = false;
        var raised = 0;
        panel.PropertyChanged += (_, _) => raised++;
        hearth.Status[0] = Reports.Status(Reports.Make(State.PausedByYou), TrayState.Paused, "Paused");
        await hub.RefreshAsync();
        Assert.Equal(0, raised);
        Assert.Equal("Up to date", panel.StateLabel);
        // The menu's Pause/Resume still reads the latest state.
        Assert.True(panel.Paused);
        panel.Live = true;
        Assert.Equal("Paused", panel.StateLabel);
        Assert.True(raised > 0);
    }

    [Fact]
    public async Task Syncing_shows_its_transfers_and_moves_them_in_place()
    {
        var transfers = new[] { new TransferLine("Photos/IMG_1.HEIC", Direction.Up, 1_000_000, 4_000_000) };
        hearth.Status.Add(Reports.Status(Reports.Make(State.Syncing, transfers: transfers), TrayState.Syncing, "Syncing 1 file"));
        await hub.RefreshAsync();
        Assert.Equal("Syncing 1 file", panel.StateLabel);
        Assert.Equal("ada · hearth.example", panel.Where);
        var row = Assert.Single(panel.Transfers);
        Assert.Equal(25, row.Percent, 3);
        Assert.Equal("IMG_1.HEIC", row.Name);
        Assert.Equal("Photos", row.Folder);

        hearth.Status[0] = Reports.Status(Reports.Make(State.Syncing, transfers: [transfers[0] with { Done = 3_000_000 }]), TrayState.Syncing, "Syncing 1 file");
        await hub.RefreshAsync();
        Assert.Same(row, Assert.Single(panel.Transfers));
        Assert.Equal(75, row.Percent, 3);
    }

    [Fact]
    public async Task Activity_reads_what_where_and_when()
    {
        var activity = new[]
        {
            new ActivityLine("Documents/Budget.xlsx", ActivityKind.Uploaded, Now - 120),
            new ActivityLine("Old drafts", ActivityKind.Removed, Now - 7200),
        };
        hearth.Status.Add(Reports.Status(Reports.Make(activity: activity)));
        await hub.RefreshAsync();
        Assert.Equal(2, panel.Activity.Count);
        Assert.Equal("Uploaded · Documents", panel.Activity[0].What);
        Assert.Equal("2 min ago", panel.Activity[0].When);
        Assert.True(panel.Activity[0].CanOpen);
        Assert.Equal("Removed · Hearth", panel.Activity[1].What);
        Assert.False(panel.Activity[1].CanOpen);
        panel.ShowInFolder(panel.Activity[0]);
        Assert.Equal($"show {Reports.Local("Documents/Budget.xlsx")}", shell.Did.Single());
    }

    [Fact]
    public async Task Pause_and_resume_follow_the_state()
    {
        hearth.Status.Add(Reports.Status(Reports.Make()));
        await hub.RefreshAsync();
        Assert.Equal("Pause syncing", panel.PauseLabel);
        await panel.TogglePauseAsync();
        hearth.Status[0] = Reports.Status(Reports.Make(State.PausedByYou), TrayState.Paused, "Paused");
        await hub.RefreshAsync();
        Assert.Equal("Resume syncing", panel.PauseLabel);
        await panel.TogglePauseAsync();
        Assert.Equal(["pause a1", "resume a1"], hearth.Calls);
    }

    [Fact]
    public async Task What_waits_and_conflicts_have_their_rows()
    {
        var problems = new[] { new ProblemLine("a:b", "file", "name"), new ProblemLine("c", "file", "read-only") };
        hearth.Status.Add(Reports.Status(Reports.Make(problems: problems, conflicts: ["x (conflict pc, 2026-12-04 09.12.05).txt"]), TrayState.Attention, "2 items not synced"));
        await hub.RefreshAsync();
        Assert.Equal("2 items not synced", panel.Attention);
        Assert.Equal("1 conflict", panel.Conflicts);
        Assert.Equal("Syncing stopped", PanelViewModel.AttentionTitle(Reports.Make(State.Stopped)));
        Assert.Equal("Large removal on Hearth", PanelViewModel.AttentionTitle(Reports.Make(massChange: [new MassChangeLine("m_own", "Hearth", 1204, [])], problems: problems)));
        Assert.Null(PanelViewModel.AttentionTitle(Reports.Make()));
        Assert.False(panel.HasRecovered);
        hearth.Status[0] = Reports.Status(Reports.Make(recovered: 1));
        await hub.RefreshAsync();
        Assert.Equal("1 recovered item", panel.Recovered);
    }

    [Fact]
    public async Task A_service_not_running_offers_start_and_a_refusal_is_shown()
    {
        hearth.Status.Add(Reports.Status(null, TrayState.NotRunning, "Not running"));
        await hub.RefreshAsync();
        Assert.True(panel.NotRunning);
        Assert.Empty(panel.Activity);
        await panel.StartAsync();
        Assert.Equal("start a1", hearth.Calls.Single());

        hearth.Throw = new DesktopException.Refused("the folder is gone");
        await panel.StartAsync();
        Assert.Equal("the folder is gone", panel.Error);
    }

    [Fact]
    public async Task No_account_is_signed_out()
    {
        await hub.RefreshAsync();
        Assert.False(panel.HasAccount);
        Assert.Equal(TrayState.SignedOut, panel.State);
    }
}
