using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;
using Hearth.Desktop.Logic;

namespace Hearth.Desktop.Tests;

public class SignInTests
{
    private readonly FakeHearth hearth = new();
    private readonly FakeShell shell = new();
    private readonly SignInViewModel vm;

    public SignInTests() => vm = new SignInViewModel(hearth, shell, @"C:\Users\ada\Hearth", "ADA-PC");

    [Fact]
    public async Task The_server_starts_empty_and_is_shaped_into_an_origin()
    {
        Assert.Equal("", vm.Server);
        Assert.False(vm.CanContinue);
        vm.Server = " Hearth.Example.org/files ";
        hearth.Events.Enqueue(new ConnectEvent.Connected("ada", "d_1"));
        await vm.ContinueAsync();
        Assert.Equal("hearth.example.org", vm.Server);
        Assert.Equal(@"sign_in https://hearth.example.org C:\Users\ada\Hearth ADA-PC", hearth.Calls[0]);
    }

    [Fact]
    public async Task The_grant_opens_the_page_shows_its_qr_code_then_signs_in()
    {
        var signedIn = false;
        vm.SignedIn += () => signedIn = true;
        vm.Server = "hearth.example.org";
        var seenWaiting = false;
        vm.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(vm.Stage) && vm.IsWaiting)
            {
                seenWaiting = vm.QrCode is { Size: > 20 } && vm.VerifyUrl.EndsWith("g_1", StringComparison.Ordinal);
            }
        };
        hearth.Events.Enqueue(new ConnectEvent.Grant("https://hearth.example.org/connect?grant=g_1", "KXTR-4492", 600));
        hearth.Events.Enqueue(new ConnectEvent.Connected("ada", "d_1"));
        await vm.ContinueAsync();
        Assert.True(seenWaiting);
        Assert.True(signedIn);
        Assert.Equal("uri https://hearth.example.org/connect?grant=g_1", shell.Did.Single());
        Assert.True(vm.IsForm);
    }

    [Theory]
    [InlineData("denied", "Sign-in denied", "")]
    [InlineData("expired", "Sign-in expired", "")]
    [InlineData("failed", "Couldn't sign in", "Not a Hearth server")]
    public async Task An_ending_other_than_allowed_comes_back_with_its_reason(string how, string title, string detail)
    {
        vm.Server = "hearth.example.org";
        hearth.Events.Enqueue(new ConnectEvent.Grant("https://hearth.example.org/connect?grant=g_1", "KXTR-4492", 600));
        hearth.Events.Enqueue(how switch
        {
            "denied" => new ConnectEvent.Denied(),
            "expired" => new ConnectEvent.Expired(),
            _ => new ConnectEvent.Failed(detail),
        });
        await vm.ContinueAsync();
        Assert.True(vm.IsForm);
        Assert.Equal(title, vm.Problem);
        Assert.Equal(detail, vm.ProblemDetail);
        Assert.Null(vm.QrCode);
    }

    /// <summary>The third reading of 1 January 2027: a folder of another account was refused without a word.</summary>
    [Fact]
    public async Task A_refusal_before_the_grant_is_shown()
    {
        vm.Server = "hearth.example.org";
        hearth.Throw = new DesktopException.Refused("The folder must not be another account's.");
        await vm.ContinueAsync();
        Assert.True(vm.IsForm);
        Assert.Equal("Couldn't sign in", vm.Problem);
        Assert.Equal("The folder must not be another account's.", vm.ProblemDetail);
        Assert.True(vm.CanContinue);
    }

    [Fact]
    public async Task What_is_no_web_address_never_starts_a_grant()
    {
        vm.Server = "not an address";
        await vm.ContinueAsync();
        Assert.Equal("Not a web address", vm.Problem);
        Assert.Empty(hearth.Calls);
    }

    [Fact]
    public async Task Cancel_goes_back_to_the_form_and_ends_the_grant()
    {
        var blocking = new BlockingSignIn();
        var vm2 = new SignInViewModel(blocking, shell, "F", "PC") { Server = "hearth.example.org" };
        var run = vm2.ContinueAsync();
        await blocking.GrantSeen.Task.WaitAsync(TimeSpan.FromSeconds(10), TestContext.Current.CancellationToken);
        while (!vm2.IsWaiting)
        {
            await Task.Delay(10, TestContext.Current.CancellationToken);
        }
        vm2.Cancel();
        blocking.Release.SetResult();
        await run.WaitAsync(TimeSpan.FromSeconds(10), TestContext.Current.CancellationToken);
        Assert.True(vm2.IsForm);
        Assert.Null(vm2.Problem);
        await blocking.Cancelled.Task.WaitAsync(TimeSpan.FromSeconds(10), TestContext.Current.CancellationToken);
    }

    [Fact]
    public async Task A_new_form_offers_the_last_server_and_a_folder_no_account_has()
    {
        hearth.Last = "https://hearth.example.org";
        hearth.Status.Add(Reports.Status(null));
        hearth.Status[0] = hearth.Status[0] with { Account = hearth.Status[0].Account with { Folder = @"c:\users\ada\hearth" } };
        await vm.LoadAsync();
        Assert.Equal("hearth.example.org", vm.Server);
        Assert.Equal(@"C:\Users\ada\Hearth 2", vm.Folder);

        var again = new SignInViewModel(hearth, shell, @"C:\Users\ada\Hearth", "ADA-PC", new Account("a1", "https://other.example", "ada", "d_1", @"D:\Hearth"));
        await again.LoadAsync();
        Assert.Equal("other.example", again.Server);
        Assert.Equal(@"D:\Hearth", again.Folder);
    }

    /// <summary>A grant that waits after its page until the test releases it.</summary>
    private sealed class BlockingSignIn : IHearth, ISigningIn
    {
        private int asked;
        public TaskCompletionSource GrantSeen { get; } = new();
        public TaskCompletionSource Release { get; } = new();
        public TaskCompletionSource Cancelled { get; } = new();

        public ConnectEvent NextEvent()
        {
            if (Interlocked.Increment(ref asked) == 1)
            {
                GrantSeen.SetResult();
                return new ConnectEvent.Grant("https://hearth.example.org/connect?grant=g_2", "", 600);
            }
            Release.Task.Wait();
            return new ConnectEvent.Failed("the sign-in has ended");
        }

        public void Cancel() => Cancelled.TrySetResult();
        public ISigningIn SignIn(string server, string folder, string deviceName) => this;
        public IReadOnlyList<Account> Accounts() => [];
        public IReadOnlyList<Core.AccountStatus> Statuses() => [];
        public TrayView Overall(IReadOnlyList<Core.AccountStatus> statuses) => new(TrayState.SignedOut, "Signed out");
        public IReadOnlyList<FolderLine> Folders(string id) => [];
        public string Pause(string id) => "";
        public string Resume(string id) => "";
        public string Exclude(string id, string path) => "";
        public string Include(string id, string path) => "";
        public string Approve(string id, ulong? token) => "";
        public string KeepFiles(string id, ulong? token) => "";
        public string ConfirmInstance(string id) => "";
        public string ConfirmRoot(string id) => "";
        public void SetLimits(Limit upload, Limit download) { }
        public Settings Settings() => new(true, true, new Limit.None(), new Limit.None());
        public void SaveSettings(Settings settings) { }
        public void SignOut(string id) { }
        public void RemoveAccount(string id) { }
        public void StartService(string id) { }
        public void StopService(string id) { }
        public string? LastServer() => null;
    }
}
