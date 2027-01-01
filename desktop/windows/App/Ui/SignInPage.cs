using System.Runtime.InteropServices.WindowsRuntime;
using Hearth.Desktop.Core.Types;
using Hearth.Desktop.Icons;
using Hearth.Desktop.Logic;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;

namespace Hearth.Desktop.Ui;

/// <summary>
/// Sign in (docs/plans/desktop.md, section 3.1): Server (empty), the
/// folder with Change, Continue; then the wait with the page's QR code,
/// drawn module by module at whole pixels so a phone reads it at any
/// scale, Open browser again and Cancel. Denied, expired and failed are an
/// InfoBar over the form.
/// </summary>
internal static class SignInPage
{
    /// <summary>The page over <paramref name="vm"/>; <paramref name="pickFolder"/> is Windows' folder picker.</summary>
    public static UIElement Build(SignInViewModel vm, Func<Task<string?>> pickFolder)
    {
        var root = new Grid();
        var form = Form(vm, pickFolder);
        var wait = Wait(vm);
        root.Children.Add(form);
        root.Children.Add(wait);
        Kit.Watch(root, vm, () =>
        {
            form.Visibility = vm.IsForm ? Visibility.Visible : Visibility.Collapsed;
            wait.Visibility = vm.IsWaiting ? Visibility.Visible : Visibility.Collapsed;
        }, nameof(vm.Stage));
        return root;
    }

    private static UIElement Form(SignInViewModel vm, Func<Task<string?>> pickFolder)
    {
        var column = new StackPanel { Spacing = 16 };
        column.Children.Add(Mark());
        var title = Kit.Text("Sign in to Hearth", "TitleTextBlockStyle");
        title.HorizontalAlignment = HorizontalAlignment.Center;
        title.Margin = new Thickness(0, 0, 0, 8);
        column.Children.Add(title);

        var bar = Kit.Bar(InfoBarSeverity.Warning);
        column.Children.Add(bar);

        var server = new AutoSuggestBox { Header = "Server", Text = vm.Server };
        Kit.AutomationName(server, "Server");
        server.TextChanged += (s, e) =>
        {
            vm.Server = s.Text;
            if (e.Reason == AutoSuggestionBoxTextChangeReason.UserInput)
            {
                s.ItemsSource = vm.KnownServers.Where(k => k.Contains(s.Text, StringComparison.OrdinalIgnoreCase)).ToList();
            }
        };
        server.GotFocus += (s, _) => ((AutoSuggestBox)s!).ItemsSource = vm.KnownServers;
        server.QuerySubmitted += (_, _) => _ = vm.ContinueAsync();
        column.Children.Add(server);

        var folderGrid = new Grid { ColumnSpacing = 8 };
        folderGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        folderGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var folder = new TextBox { Header = "Folder", IsReadOnly = true, Text = vm.Folder };
        Kit.AutomationName(folder, "Folder");
        folderGrid.Children.Add(folder);
        var change = Kit.Button("Change", async () =>
        {
            if (await pickFolder() is { } picked)
            {
                vm.Folder = Path.Combine(picked, "Hearth");
            }
        });
        change.VerticalAlignment = VerticalAlignment.Bottom;
        Grid.SetColumn(change, 1);
        folderGrid.Children.Add(change);
        column.Children.Add(folderGrid);
        var notInside = Kit.Caption("The folder must not be inside iCloud, OneDrive or Dropbox.");
        notInside.TextWrapping = TextWrapping.WrapWholeWords;
        notInside.Margin = new Thickness(0, -8, 0, 0);
        column.Children.Add(notInside);

        var go = new Button { Style = Kit.Res<Style>("AccentButtonStyle"), HorizontalAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(0, 8, 0, 0) };
        var goLabel = new TextBlock { Text = "Continue" };
        var ring = new ProgressRing { Width = 16, Height = 16, IsActive = true };
        go.Content = new Grid { Children = { goLabel, ring } };
        go.Click += (_, _) => _ = vm.ContinueAsync();
        Kit.AutomationName(go, "Continue");
        column.Children.Add(go);

        Kit.Watch(column, vm, () =>
        {
            folder.Text = vm.Folder;
            if (server.Text != vm.Server)
            {
                server.Text = vm.Server;
            }
            go.IsEnabled = vm.CanContinue;
            goLabel.Visibility = vm.Busy ? Visibility.Collapsed : Visibility.Visible;
            ring.Visibility = vm.Busy ? Visibility.Visible : Visibility.Collapsed;
            bar.Title = vm.Problem ?? "";
            bar.Message = vm.ProblemDetail;
            bar.Severity = vm.ProblemIsError ? InfoBarSeverity.Error : InfoBarSeverity.Warning;
            bar.IsOpen = vm.HasProblem;
        });
        return Centered(column);
    }

    private static UIElement Wait(SignInViewModel vm)
    {
        var column = new StackPanel { Spacing = 16 };
        // Labels only (AGENTS.md): the page is open in the browser, the
        // code is for a phone; neither needs a sentence.
        var title = Kit.Text("Waiting for approval", "SubtitleTextBlockStyle");
        title.HorizontalAlignment = HorizontalAlignment.Center;
        title.Margin = new Thickness(0, 24, 0, 0);
        column.Children.Add(title);

        var image = new Image { Stretch = Microsoft.UI.Xaml.Media.Stretch.None };
        Kit.AutomationName(image, "QR code");
        var card = new Border
        {
            // A QR code is dark on light in every theme: a camera reads it so.
            Background = new Microsoft.UI.Xaml.Media.SolidColorBrush(Microsoft.UI.Colors.White),
            CornerRadius = new CornerRadius(8),
            Padding = new Thickness(0),
            HorizontalAlignment = HorizontalAlignment.Center,
            Child = image,
        };
        column.Children.Add(card);

        var code = Kit.Text("", "SubtitleTextBlockStyle");
        code.HorizontalAlignment = HorizontalAlignment.Center;
        code.IsTextSelectionEnabled = true;
        column.Children.Add(code);

        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Center };
        buttons.Children.Add(Kit.Button(FluentIcons.Globe, "Open browser again", vm.OpenAgain));
        buttons.Children.Add(Kit.Button("Cancel", vm.Cancel));
        column.Children.Add(buttons);

        image.Loaded += (_, _) => Draw(image, vm.QrCode);
        Kit.Watch(column, vm, () =>
        {
            Draw(image, vm.QrCode);
            code.Text = vm.Code;
            code.Visibility = vm.HasCode ? Visibility.Visible : Visibility.Collapsed;
        }, nameof(vm.QrCode), nameof(vm.Code));
        return Centered(column);
    }

    /// <summary>
    /// Draws <paramref name="qr"/> with whole-pixel modules about 200
    /// effective pixels wide, the four-module quiet zone included, and
    /// sizes the image in effective pixels so it lands 1:1 on the screen.
    /// </summary>
    private static void Draw(Image image, Qr? qr)
    {
        if (qr is null || image.XamlRoot is null)
        {
            image.Source = null;
            return;
        }
        var scale = image.XamlRoot.RasterizationScale;
        var modules = (int)qr.Size + 8;
        var px = Math.Max(2, (int)Math.Floor(200 * scale / modules));
        var side = modules * px;
        var pixels = new byte[side * side * 4];
        Array.Fill(pixels, (byte)255);
        for (var row = 0; row < qr.Size; row++)
        {
            for (var col = 0; col < qr.Size; col++)
            {
                if (!qr.Dark[row * qr.Size + col])
                {
                    continue;
                }
                for (var y = (row + 4) * px; y < (row + 5) * px; y++)
                {
                    var at = (y * side + (col + 4) * px) * 4;
                    for (var x = 0; x < px; x++, at += 4)
                    {
                        pixels[at] = pixels[at + 1] = pixels[at + 2] = 0;
                    }
                }
            }
        }
        var bitmap = new WriteableBitmap(side, side);
        using (var stream = bitmap.PixelBuffer.AsStream())
        {
            stream.Write(pixels);
        }
        bitmap.Invalidate();
        image.Source = bitmap;
        image.Width = image.Height = side / scale;
    }

    private static Image Mark() => new()
    {
        Source = new BitmapImage(new Uri(Path.Combine(AppContext.BaseDirectory, "Assets", "Square150x150Logo.png"))),
        Width = 64,
        Height = 64,
        HorizontalAlignment = HorizontalAlignment.Center,
        Margin = new Thickness(0, 24, 0, 0),
    };

    private static UIElement Centered(UIElement column) => new ScrollViewer
    {
        Content = new Border { Child = column, MaxWidth = 360 * Kit.TextGrowth(0.5), Padding = new Thickness(24, 0, 24, 24), HorizontalAlignment = HorizontalAlignment.Center },
        HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
    };
}
