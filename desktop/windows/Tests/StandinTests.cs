using Hearth.Desktop.Core.Types;
using Hearth.Desktop.Logic;

namespace Hearth.Desktop.Tests;

/// <summary>
/// The view models against the stand-in service itself, through the real
/// bindings and the real endpoint (the named pipe on Windows): sign in,
/// the panel, pause, the folders, sign out. HEARTH_TEST_STANDIN names the
/// stand-in's program, and the stand-in's own two settings come from the
/// test run's environment (HEARTH_STANDIN_GRANT "allow 50",
/// HEARTH_STANDIN_SCENE "up-to-date"), which the service it starts
/// inherits: .NET cannot hand a native child a variable it set itself on
/// Linux. The run fails without them.
/// </summary>
public class StandinTests
{
    [Fact]
    public async Task Sign_in_the_panel_pause_folders_and_sign_out()
    {
        var program = Environment.GetEnvironmentVariable("HEARTH_TEST_STANDIN");
        Assert.False(string.IsNullOrEmpty(program), "HEARTH_TEST_STANDIN is not set: the stand-in's program");
        Assert.Equal("allow 50", Environment.GetEnvironmentVariable("HEARTH_STANDIN_GRANT"));
        Assert.Equal("up-to-date", Environment.GetEnvironmentVariable("HEARTH_STANDIN_SCENE"));
        var config = Directory.CreateTempSubdirectory("hearth-desktop-test-");
        try
        {
            var hearth = CoreHearth.Open(config.FullName, program!);
            var shell = new FakeShell();
            var signIn = new SignInViewModel(hearth, shell, Path.Combine(config.FullName, "Hearth"), "test-pc") { Server = "hearth.example" };
            var signedIn = false;
            signIn.SignedIn += () => signedIn = true;
            await signIn.ContinueAsync().WaitAsync(TimeSpan.FromSeconds(30), TestContext.Current.CancellationToken);
            Assert.True(signedIn, signIn.Problem + " " + signIn.ProblemDetail);
            Assert.StartsWith("uri https://hearth.example/connect", shell.Did.Single(), StringComparison.Ordinal);

            var hub = new Hub(hearth);
            var panel = new PanelViewModel(hub, shell, () => DateTimeOffset.UtcNow.ToUnixTimeSeconds());
            for (var i = 0; i < 200 && panel.State != TrayState.UpToDate; i++)
            {
                await hub.RefreshAsync();
                await Task.Delay(50, TestContext.Current.CancellationToken);
            }
            Assert.Equal("Up to date", panel.StateLabel);
            Assert.Equal("ada · hearth.example", panel.Where);
            Assert.NotEmpty(panel.Activity);

            await panel.TogglePauseAsync();
            Assert.Equal(TrayState.Paused, panel.State);
            Assert.Equal("Resume syncing", panel.PauseLabel);

            var folders = new FoldersViewModel(hearth);
            await folders.LoadAsync(hub.Current!.Account.Id);
            Assert.Contains(folders.Roots, r => r.Name == "Documents" && r.IsChecked);

            var accounts = new AccountsViewModel(hub);
            accounts.Apply();
            await accounts.SignOutAsync(accounts.Items.Single());
            Assert.Null(accounts.Error);
            Assert.Equal(TrayState.SignedOut, panel.State);
        }
        finally
        {
            config.Delete(true);
        }
    }
}
