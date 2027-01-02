using Hearth.Desktop.Core.Types;
using Hearth.Desktop.Logic;

namespace Hearth.Desktop.Tests;

public class FormatTests
{
    [Theory]
    [InlineData(0ul, "0 bytes")]
    [InlineData(1ul, "1 byte")]
    [InlineData(820_000ul, "801 KB")]
    [InlineData(4_200_000ul, "4 MB")]
    [InlineData(38_000_000ul, "36 MB")]
    [InlineData(5_368_709_120ul, "5 GB")]
    public void Sizes_read_as_explorer_shows_them(ulong bytes, string shown) =>
        Assert.Equal(shown, Format.Size(bytes).Replace(',', '.'));

    [Fact]
    public void Times_read_as_how_long_ago()
    {
        const long now = 1_796_375_525;
        Assert.Equal("Just now", Format.Ago(now - 20, now));
        Assert.Equal("2 min ago", Format.Ago(now - 120, now));
        Assert.Equal("3 hr ago", Format.Ago(now - 3 * 3600, now));
        Assert.Equal("Just now", Format.Ago(now + 30, now));
    }

    [Fact]
    public void An_item_shows_its_name_and_its_folders_name()
    {
        Assert.Equal("Budget.xlsx", Format.Name("Documents/2027/Budget.xlsx"));
        Assert.Equal("2027", Format.Folder("Documents/2027/Budget.xlsx", @"C:\Users\ada\Hearth"));
        Assert.Equal("Hearth", Format.Folder("Budget.xlsx", @"C:\Users\ada\Hearth\"));
        Assert.Equal("Hearth", Format.Folder("Budget.xlsx", "/home/ada/Hearth"));
    }

    [Fact]
    public void Counts_and_stop_actions_are_labels()
    {
        Assert.Equal("1 item", Format.Count(1, "item", "items"));
        Assert.Equal("Confirm folder", Format.StopAction(StopAction.ConfirmFolder));
        Assert.Equal("Try again", Format.StopAction(StopAction.TryAgain));
    }
}

public class ListsTests
{
    private sealed record Row(string Key, int Value);

    [Fact]
    public void Rows_already_shown_are_kept_and_reordered()
    {
        var list = new System.Collections.ObjectModel.ObservableCollection<Row>([new("a", 1), new("b", 2), new("c", 3)]);
        var b = list[1];
        Lists.Sync(list, [new("b", 9), new("d", 4)], r => r.Key, (_, _) => { });
        Assert.Equal(["b", "d"], list.Select(r => r.Key));
        Assert.Same(b, list[0]);
    }
}
