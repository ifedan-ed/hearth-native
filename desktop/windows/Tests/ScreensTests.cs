using Hearth.Desktop.Core;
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
    public async Task Sign_in_again_signs_out_then_asks_for_the_same_account()
    {
        hearth.Status.Add(Reports.Status(Reports.Make(State.Stopped, "Signed out on Hearth", StopKind.SignedOut), TrayState.Attention));
        await hub.RefreshAsync();
        Account? asked = null;
        vm.SignInAgain += account => asked = account;
        await vm.RunStopActionAsync();
        Assert.Equal("a1", asked?.Id);
        Assert.Equal("sign_out a1", hearth.Calls.Single());
    }

    [Fact]
    public async Task A_large_removal_waits_for_allow()
    {
        var change = new MassChangeLine("m_own", "Hearth", 1204, ["Photos/IMG_2041.jpg"]);
        hearth.Status.Add(Reports.Status(Reports.Make(massChange: [change]), TrayState.Attention));
        await hub.RefreshAsync();
        var item = Assert.Single(vm.MassChanges);
        Assert.Equal("Large removal on Hearth", item.Title);
        Assert.Equal("1,204 items", item.Detail.Replace(' ', ',').Replace('.', ','));
        Assert.False(vm.IsClear);
        await vm.AllowAsync();
        await vm.KeepFilesAsync();
        Assert.Equal(["approve a1 7", "keep_files a1 7"], hearth.Calls);
    }

    [Fact]
    public async Task A_stop_that_waits_for_the_large_removal_is_said_once()
    {
        var change = new MassChangeLine("m_own", "Hearth", 1204, []);
        hearth.Status.Add(Reports.Status(Reports.Make(State.Stopped, "a large number of files would be removed", StopKind.MassChange, massChange: [change]), TrayState.Attention));
        await hub.RefreshAsync();
        Assert.Single(vm.MassChanges);
        Assert.False(vm.HasStop);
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
        hearth.Status.Add(Reports.Status(Reports.Make(
            conflicts: [Copy, "Notes/odd name.txt", "Plan (conflict desktop, 2026-12-04 09.12.05).md"],
            originals: [new OriginalLine(Copy, "Documents/Report.docx")])));
    }

    [Fact]
    public async Task Each_copy_shows_its_original_device_and_time()
    {
        await hub.RefreshAsync();
        Assert.Equal(3, vm.Items.Count);
        var item = vm.Items[0];
        Assert.Equal("Report.docx", item.Original);
        Assert.StartsWith("laptop · ", item.Made, StringComparison.Ordinal);
        Assert.True(item.CanKeep);
        Assert.True(item.HasOriginal);
        Assert.False(vm.Items[1].CanKeep);
        // Its name alone does not say which file is the original.
        Assert.Equal(("Plan.md", true, false), (vm.Items[2].Original, vm.Items[2].CanKeep, vm.Items[2].HasOriginal));
    }

    [Fact]
    public async Task Keep_this_copy_takes_the_originals_place_and_bins_the_original()
    {
        var root = Directory.CreateTempSubdirectory("hearth-conflicts").FullName;
        try
        {
            Directory.CreateDirectory(Path.Combine(root, "Documents"));
            var original = Paths.Local(root, "Documents/Report.docx");
            var replaced = Paths.Local(root, "Documents/Report (replaced).docx");
            File.WriteAllText(original, "theirs");
            File.WriteAllText(Paths.Local(root, Copy), "mine");
            hearth.Status[0] = Reports.Status(Reports.Make(conflicts: [Copy], originals: [new OriginalLine(Copy, "Documents/Report.docx")], root: root));
            await hub.RefreshAsync();
            await vm.KeepThisAsync(vm.Items[0]);
            Assert.Null(vm.Error);
            Assert.Equal("mine", File.ReadAllText(original));
            Assert.Equal("theirs", File.ReadAllText(replaced));
            Assert.Equal([$"trash {replaced}"], shell.Did);

            // Another file took the original's place since it was shown:
            // said, and the list is drawn again with that one.
            var copy = Paths.Local(root, Copy);
            File.WriteAllText(copy, "mine again");
            await hub.RefreshAsync();
            File.WriteAllText(original, "another version");
            await vm.KeepThisAsync(vm.Items[0]);
            Assert.Equal("Report.docx has changed since it was shown", vm.Error);
            Assert.Equal("another version", File.ReadAllText(original));
            Assert.Single(shell.Did);
            File.Delete(copy);

            // The copy is gone now: said, and nothing else moves.
            await vm.KeepThisAsync(vm.Items[0]);
            Assert.NotNull(vm.Error);
            Assert.Equal("another version", File.ReadAllText(original));
            Assert.Single(shell.Did);
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public async Task Keep_both_names_the_copy_after_its_device_past_names_taken()
    {
        const string folder = "Trip (conflict laptop, 2026-12-04 09.12.05)";
        var root = Directory.CreateTempSubdirectory("hearth-conflicts").FullName;
        try
        {
            Directory.CreateDirectory(Path.Combine(root, "Documents"));
            Directory.CreateDirectory(Path.Combine(root, folder));
            File.WriteAllText(Path.Combine(root, folder, "a.txt"), "in the folder");
            File.WriteAllText(Paths.Local(root, Copy), "mine");
            File.WriteAllText(Paths.Local(root, "Documents/Report (laptop).docx"), "older");
            hearth.Status[0] = Reports.Status(Reports.Make(conflicts: [Copy, folder], root: root));
            await hub.RefreshAsync();
            await vm.KeepBothAsync(vm.Items[0]);
            await vm.KeepBothAsync(vm.Items[1]);
            Assert.Null(vm.Error);
            Assert.Equal("mine", File.ReadAllText(Paths.Local(root, "Documents/Report (laptop 2).docx")));
            Assert.Equal("older", File.ReadAllText(Paths.Local(root, "Documents/Report (laptop).docx")));
            Assert.Equal("in the folder", File.ReadAllText(Path.Combine(root, "Trip (laptop)", "a.txt")));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }
}

public class SettingsTests
{
    private readonly FakeHearth hearth = new();

    [Theory]
    [InlineData(AfterFailedSignOut.Cancel)]
    [InlineData(AfterFailedSignOut.TryAgain)]
    [InlineData(AfterFailedSignOut.Remove)]
    public async Task A_sign_out_that_fails_says_why_and_asks_what_to_do(AfterFailedSignOut choice)
    {
        hearth.Status.Add(Reports.Status(Reports.Make(), TrayState.UpToDate));
        var vm = new AccountsViewModel(new Hub(hearth));
        var row = AccountRow.Of(hearth.Status[0]);
        hearth.Throw = new DesktopException.Refused("Hearth could not be told");
        await vm.SignOutAsync(row);
        Assert.Equal("Hearth could not be told", vm.Error);
        var asked = new List<string>();
        vm.AskAfterFailure = why =>
        {
            asked.Add(why);
            hearth.Throw = null;
            return Task.FromResult(choice);
        };
        hearth.Calls.Clear();
        await vm.SignOutAsync(row);
        Assert.False(vm.HasError);
        Assert.Equal(["Hearth could not be told"], asked);
        Assert.Equal(choice == AfterFailedSignOut.Remove, hearth.Calls.Contains("remove a1"));
        Assert.Equal(choice == AfterFailedSignOut.TryAgain ? 2 : 1, hearth.Calls.Count(c => c == "sign_out a1"));
    }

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
