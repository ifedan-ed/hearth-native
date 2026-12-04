using Hearth.Desktop.Core.Types;
using Hearth.Desktop.Logic;

namespace Hearth.Desktop.Tests;

public class AttentionTests
{
    private readonly FakeHearth hearth = new();
    private readonly FakeShell shell = new();
    private readonly Hub hub;
    private readonly AttentionViewModel vm;

    public AttentionTests()
    {
        hub = new Hub(hearth);
        vm = new AttentionViewModel(hub, shell);
    }

    [Fact]
    public async Task A_stop_offers_its_one_action()
    {
        hearth.Status.Add(Reports.Status(Reports.Make(State.Stopped, "The synced folder was replaced", StopKind.RootUnavailable), TrayState.Attention, "Needs attention"));
        await hub.RefreshAsync();
        Assert.Equal("The synced folder was replaced", vm.StopReason);
        Assert.Equal("Confirm folder", vm.StopActionLabel);
        await vm.RunStopActionAsync();
        Assert.Equal("confirm_root a1", hearth.Calls.Single());
    }

    [Fact]
    public async Task Sign_in_again_is_the_apps_to_do()
    {
        hearth.Status.Add(Reports.Status(Reports.Make(State.Stopped, "Signed out on Hearth", StopKind.SignedOut), TrayState.Attention));
        await hub.RefreshAsync();
        string? asked = null;
        vm.SignInAgain += id => asked = id;
        await vm.RunStopActionAsync();
        Assert.Equal("a1", asked);
        Assert.Empty(hearth.Calls);
    }

    [Fact]
    public async Task A_large_removal_waits_for_allow()
    {
        var change = new MassChangeLine("m_own", "Hearth", 1204, 4812, ["Photos/IMG_2041.jpg"]);
        hearth.Status.Add(Reports.Status(Reports.Make(massChange: [change]), TrayState.Attention));
        await hub.RefreshAsync();
        var item = Assert.Single(vm.MassChanges);
        Assert.Equal("Large removal on Hearth", item.Title);
        Assert.Equal("1,204 of 4,812 items", item.Detail.Replace(' ', ',').Replace('.', ','));
        Assert.False(vm.IsClear);
        await vm.AllowAsync();
        Assert.Equal("approve a1", hearth.Calls.Single());
    }

    [Fact]
    public async Task Items_not_synced_show_their_reasons()
    {
        hearth.Status.Add(Reports.Status(Reports.Make(problems: [new ProblemLine("Shared/Team/Budget.xlsx", "file", "Read-only on Hearth")])));
        await hub.RefreshAsync();
        var p = Assert.Single(vm.Problems);
        Assert.Equal(("Budget.xlsx", "Team", "Read-only on Hearth"), (p.Name, p.Folder, p.Reason));
        Assert.False(vm.HasStop);
    }
}

public class ConflictsTests
{
    private const string Copy = "Documents/Report (conflict laptop, 2026-12-04 09.12.05).docx";
    private readonly FakeHearth hearth = new();
    private readonly FakeShell shell = new();
    private readonly Hub hub;
    private readonly ConflictsViewModel vm;

    public ConflictsTests()
    {
        hub = new Hub(hearth);
        vm = new ConflictsViewModel(hub, shell);
        hearth.Status.Add(Reports.Status(Reports.Make(conflicts: [Copy, "Notes/odd name.txt"])));
    }

    [Fact]
    public async Task Each_copy_shows_its_original_device_and_time()
    {
        await hub.RefreshAsync();
        Assert.Equal(2, vm.Items.Count);
        var item = vm.Items[0];
        Assert.Equal("Report.docx", item.Original);
        Assert.StartsWith("laptop · ", item.Made, StringComparison.Ordinal);
        Assert.True(item.CanKeep);
        Assert.False(vm.Items[1].CanKeep);
    }

    [Fact]
    public async Task Keep_this_copy_puts_the_original_in_the_recycle_bin()
    {
        await hub.RefreshAsync();
        shell.Files.Add(Reports.Local("Documents/Report.docx"));
        shell.Files.Add(Reports.Local(Copy));
        await vm.KeepThisAsync(vm.Items[0]);
        Assert.Equal(
            [$"trash {Reports.Local("Documents/Report.docx")}", $"move {Reports.Local(Copy)} -> {Reports.Local("Documents/Report.docx")}"],
            shell.Did);
    }

    [Fact]
    public async Task Keep_both_names_the_copy_after_its_device_past_names_taken()
    {
        await hub.RefreshAsync();
        shell.Files.Add(Reports.Local("Documents/Report (laptop).docx"));
        await vm.KeepBothAsync(vm.Items[0]);
        Assert.Equal($"move {Reports.Local(Copy)} -> {Reports.Local("Documents/Report (laptop 2).docx")}", shell.Did.Single());
    }
}

public class SettingsTests
{
    private readonly FakeHearth hearth = new();

    [Fact]
    public async Task Folders_are_a_tree_with_checks_that_ask_the_service()
    {
        hearth.FolderLines.AddRange([
            new FolderLine("Documents", "synced"),
            new FolderLine("Documents/Taxes", "synced"),
            new FolderLine("Photos", "not synced"),
            new FolderLine("Photos/Raw", "not synced"),
            new FolderLine("Shared/Team", "waiting"),
            new FolderLine("Music", "archived"),
        ]);
        var vm = new FoldersViewModel(hearth);
        await vm.LoadAsync("a1");
        Assert.Equal(["Documents", "Music", "Photos", "Shared/Team"], vm.Roots.Select(r => r.Name));
        var documents = vm.Roots[0];
        Assert.Equal("Taxes", Assert.Single(documents.Children).Name);
        Assert.True(documents.IsChecked);
        var photos = vm.Roots[2];
        Assert.False(photos.IsChecked);
        Assert.False(photos.Children[0].IsEnabled);
        Assert.Equal("Waiting", vm.Roots[3].Note);
        Assert.Equal("archived", vm.Roots[1].Note);

        documents.IsChecked = false;
        for (var i = 0; i < 200 && vm.Busy | hearth.Calls.Count == 0; i++)
        {
            await Task.Delay(10, TestContext.Current.CancellationToken);
        }
        Assert.Equal("exclude a1 Documents", hearth.Calls.Single());
        // The answer that came back still says synced: the check follows it.
        Assert.Same(documents, vm.Roots[0]);
    }

    [Fact]
    public void A_limit_needs_a_rate_of_one_or_more()
    {
        Assert.IsType<Limit.None>(NetworkViewModel.LimitOf(false, 500));
        Assert.IsType<Limit.None>(NetworkViewModel.LimitOf(true, double.NaN));
        Assert.IsType<Limit.None>(NetworkViewModel.LimitOf(true, 0));
        Assert.Equal(new Limit.Rate(512), NetworkViewModel.LimitOf(true, 512.2));
    }

    [Fact]
    public async Task General_keeps_its_switches_and_start_follows_windows()
    {
        var startup = new FakeStartup { Allow = false };
        var vm = new GeneralViewModel(hearth, startup, "0.1.0");
        await vm.LoadAsync();
        Assert.True(vm.StartAtLogin);
        vm.Notifications = false;
        for (var i = 0; i < 200 && hearth.Kept.Notifications; i++)
        {
            await Task.Delay(10, TestContext.Current.CancellationToken);
        }
        Assert.False(hearth.Kept.Notifications);
        vm.StartAtLogin = false;
        for (var i = 0; i < 200 && vm.Error is null; i++)
        {
            await Task.Delay(10, TestContext.Current.CancellationToken);
        }
        Assert.True(vm.StartAtLogin);
        Assert.True(hearth.Kept.StartAtLogin);
    }

    private sealed class FakeStartup : IStartup
    {
        public bool Allow { get; init; }
        public Task<bool> Apply(bool enabled) => Task.FromResult(Allow);
    }
}
