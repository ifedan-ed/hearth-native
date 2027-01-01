using Hearth.Desktop.Icons;
using Hearth.Desktop.Logic;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Hearth.Desktop.Ui;

/// <summary>
/// Needs attention (docs/plans/desktop.md, section 3.3): the service's
/// stop with its one action, the large removal with Allow, the items not
/// synced with their reasons. Cards in Windows 11's Settings manner.
/// </summary>
internal static class AttentionPage
{
    /// <summary>The page over <paramref name="vm"/>.</summary>
    public static UIElement Build(AttentionViewModel vm)
    {
        var body = new StackPanel { Spacing = 8 };
        var error = Kit.Bar(InfoBarSeverity.Error);
        body.Children.Add(error);

        var clear = Kit.SettingsRow(FluentIcons.Checkmark, "Nothing needs attention", null, null);
        body.Children.Add(clear);

        var stopReason = Kit.Caption("");
        stopReason.TextWrapping = TextWrapping.WrapWholeWords;
        var stopAction = Kit.Button("", () => _ = vm.RunStopActionAsync(), accent: true);
        var stop = Kit.SettingsRow(FluentIcons.Warning, "Syncing stopped", null, stopAction);
        ((StackPanel)((Grid)stop.Child).Children[1]).Children.Add(stopReason);
        body.Children.Add(stop);

        var changes = new StackPanel { Spacing = 8 };
        body.Children.Add(changes);
        void DrawChanges()
        {
            changes.Children.Clear();
            foreach (var m in vm.MassChanges)
            {
                changes.Children.Add(MassChange(vm, m));
            }
        }
        Kit.Changes(changes, vm.MassChanges, DrawChanges);
        DrawChanges();

        var problemsHeading = Kit.Heading("Not synced");
        var problems = new StackPanel { Spacing = 2 };
        body.Children.Add(problemsHeading);
        body.Children.Add(problems);
        void DrawProblems()
        {
            problems.Children.Clear();
            foreach (var p in vm.Problems)
            {
                var show = Kit.IconButton(FluentIcons.FolderArrowRight, "Show in folder", () => vm.ShowInFolder(p));
                problems.Children.Add(Kit.SettingsRow(FluentIcons.Document, p.Name, $"{p.Reason} · {p.Folder}", show));
            }
        }
        Kit.Changes(problems, vm.Problems, DrawProblems);
        DrawProblems();

        Kit.Watch(body, vm, () =>
        {
            clear.Visibility = vm.IsClear ? Visibility.Visible : Visibility.Collapsed;
            stop.Visibility = vm.HasStop ? Visibility.Visible : Visibility.Collapsed;
            stopReason.Text = vm.StopReason ?? "";
            stopAction.Content = vm.StopActionLabel;
            stopAction.IsEnabled = !vm.Busy;
            problemsHeading.Visibility = problems.Visibility = vm.HasProblems ? Visibility.Visible : Visibility.Collapsed;
            error.Title = vm.Error ?? "";
            error.IsOpen = vm.HasError;
        });
        return PageFrame.Of("Needs attention", body);
    }

    private static UIElement MassChange(AttentionViewModel vm, MassChangeItem m)
    {
        var column = new StackPanel { Spacing = 4 };
        var head = new Grid { ColumnSpacing = 16 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var icon = Kit.Icon(FluentIcons.Delete, 20, "SystemFillColorCautionBrush");
        icon.VerticalAlignment = VerticalAlignment.Center;
        head.Children.Add(icon);
        var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        var title = Kit.Text(m.Title, "BodyStrongTextBlockStyle");
        var detail = Kit.Caption(m.Detail);
        title.TextWrapping = detail.TextWrapping = TextWrapping.WrapWholeWords;
        texts.Children.Add(title);
        texts.Children.Add(detail);
        Grid.SetColumn(texts, 1);
        head.Children.Add(texts);
        var allow = Kit.Button("Allow", () => _ = vm.AllowAsync(), accent: true);
        allow.VerticalAlignment = VerticalAlignment.Center;
        var keep = Kit.Button("Keep files", () => _ = vm.KeepFilesAsync());
        var answers = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, Children = { keep, allow } };
        Grid.SetColumn(answers, 2);
        head.Children.Add(answers);
        column.Children.Add(head);
        var examples = new StackPanel { Margin = new Thickness(16 + 20 * Kit.TextGrowth(0.5), 8, 0, 0), Spacing = 2 };
        foreach (var e in m.Examples)
        {
            examples.Children.Add(Kit.Caption(e));
        }
        column.Children.Add(examples);
        Kit.Watch(allow, vm, () => keep.IsEnabled = allow.IsEnabled = !vm.Busy, nameof(vm.Busy));
        return Kit.Card(column);
    }
}

/// <summary>
/// Conflicts (docs/plans/desktop.md, section 3.4): a card per conflict
/// copy with its original, device and time; Open both and Show in folder
/// at its corner, Keep this copy and Keep both under it.
/// </summary>
internal static class ConflictsPage
{
    /// <summary>The page over <paramref name="vm"/>.</summary>
    public static UIElement Build(ConflictsViewModel vm)
    {
        var body = new StackPanel { Spacing = 8 };
        var error = Kit.Bar(InfoBarSeverity.Error);
        body.Children.Add(error);
        var clear = Kit.SettingsRow(FluentIcons.Checkmark, "No conflicts", null, null);
        body.Children.Add(clear);
        var items = new StackPanel { Spacing = 8 };
        body.Children.Add(items);
        void Draw()
        {
            items.Children.Clear();
            foreach (var item in vm.Items)
            {
                items.Children.Add(Card(vm, item));
            }
        }
        Kit.Changes(items, vm.Items, Draw);
        Draw();
        Kit.Watch(body, vm, () =>
        {
            clear.Visibility = vm.IsClear ? Visibility.Visible : Visibility.Collapsed;
            error.Title = vm.Error ?? "";
            error.IsOpen = vm.HasError;
        });
        return PageFrame.Of("Conflicts", body);
    }

    private static UIElement Card(ConflictsViewModel vm, ConflictItem item)
    {
        var column = new StackPanel { Spacing = 12 };
        var head = new Grid { ColumnSpacing = 16 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var icon = Kit.Icon(FluentIcons.DocumentCopy, 20);
        icon.VerticalAlignment = VerticalAlignment.Top;
        icon.Margin = new Thickness(0, 2, 0, 0);
        head.Children.Add(icon);
        var texts = new StackPanel { Spacing = 2 };
        var name = Kit.Text(item.Name, "BodyStrongTextBlockStyle");
        name.TextWrapping = TextWrapping.WrapWholeWords;
        name.TextTrimming = TextTrimming.None;
        texts.Children.Add(name);
        if (item.CanKeep)
        {
            texts.Children.Add(Kit.Caption($"{item.Original} · {item.Folder}"));
            texts.Children.Add(Kit.Caption(item.Made));
        }
        else
        {
            texts.Children.Add(Kit.Caption(item.Folder));
        }
        Grid.SetColumn(texts, 1);
        head.Children.Add(texts);
        var corner = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Top };
        corner.Children.Add(Kit.IconButton(FluentIcons.Open, item.HasOriginal ? "Open both" : "Open", () => vm.OpenBoth(item)));
        corner.Children.Add(Kit.IconButton(FluentIcons.FolderArrowRight, "Show in folder", () => vm.ShowInFolder(item)));
        Grid.SetColumn(corner, 2);
        head.Children.Add(corner);
        column.Children.Add(head);
        if (item.CanKeep)
        {
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, Margin = new Thickness(16 + 20 * Kit.TextGrowth(0.5), 0, 0, 0) };
            var keep = Kit.Button("Keep this copy", () => _ = vm.KeepThisAsync(item));
            keep.Visibility = item.HasOriginal ? Visibility.Visible : Visibility.Collapsed;
            var both = Kit.Button("Keep both", () => _ = vm.KeepBothAsync(item));
            buttons.Children.Add(keep);
            buttons.Children.Add(both);
            column.Children.Add(buttons);
            Kit.Watch(keep, vm, () => keep.IsEnabled = both.IsEnabled = !vm.Busy, nameof(vm.Busy));
        }
        return Kit.Card(column);
    }
}
