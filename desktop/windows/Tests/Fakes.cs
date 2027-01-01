using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;
using Hearth.Desktop.Logic;

namespace Hearth.Desktop.Tests;

/// <summary>The shared code as the tests want it: statuses set by the test, calls recorded.</summary>
internal sealed class FakeHearth : IHearth
{
    public List<AccountStatus> Status { get; } = [];
    public List<string> Calls { get; } = [];
    public List<FolderLine> FolderLines { get; } = [];
    public Settings Kept { get; set; } = new(true, true, new Limit.None(), new Limit.None());
    public Queue<ConnectEvent> Events { get; } = new();
    public Exception? Throw { get; set; }

    public IReadOnlyList<Account> Accounts() => Status.Select(s => s.Account).ToList();
    public IReadOnlyList<AccountStatus> Statuses() => Status.ToList();
    public TrayView Overall(IReadOnlyList<AccountStatus> statuses) => statuses.FirstOrDefault()?.Tray ?? new TrayView(TrayState.SignedOut, "Signed out");
    public IReadOnlyList<FolderLine> Folders(string id) => FolderLines.ToList();
    public string Pause(string id) => Call($"pause {id}");
    public string Resume(string id) => Call($"resume {id}");
    public string Exclude(string id, string path) => Call($"exclude {id} {path}");
    public string Include(string id, string path) => Call($"include {id} {path}");
    public string Approve(string id, ulong? token) => Call($"approve {id} {token}");
    public string KeepFiles(string id, ulong? token) => Call($"keep_files {id} {token}");
    public string ConfirmInstance(string id) => Call($"confirm_instance {id}");
    public string ConfirmRoot(string id) => Call($"confirm_root {id}");
    public void SetLimits(Limit upload, Limit download) => Call($"limits {upload} {download}");
    public Settings Settings() => Kept;
    public void SaveSettings(Settings settings) { Call("save"); Kept = settings; }
    public ISigningIn SignIn(string server, string folder, string deviceName) { Call($"sign_in {server} {folder} {deviceName}"); return new Signing(this); }
    public void SignOut(string id) => Call($"sign_out {id}");
    public void StartService(string id) => Call($"start {id}");
    public string? Last { get; set; }
    public string? LastServer() => Last;
    public void StopService(string id) => Call($"stop {id}");

    private string Call(string what)
    {
        lock (Calls)
        {
            Calls.Add(what);
        }
        if (Throw is { } e)
        {
            throw e;
        }
        return "done";
    }

    private sealed class Signing(FakeHearth owner) : ISigningIn
    {
        public ConnectEvent NextEvent()
        {
            lock (owner.Events)
            {
                return owner.Events.Count > 0 ? owner.Events.Dequeue() : new ConnectEvent.Failed("no more events");
            }
        }

        public void Cancel() => owner.Call("cancel");
    }
}

/// <summary>The OS's pieces, recorded; files exist when the test says.</summary>
internal sealed class FakeShell : IShell
{
    public List<string> Did { get; } = [];
    public HashSet<string> Files { get; } = [];

    public void OpenUri(string uri) => Did.Add($"uri {uri}");
    public void Open(string path) => Did.Add($"open {path}");
    public void ShowInFolder(string path) => Did.Add($"show {path}");
    public void Trash(string path) { Did.Add($"trash {path}"); Files.Remove(path); }
    public void Move(string from, string to) { Did.Add($"move {from} -> {to}"); Files.Remove(from); Files.Add(to); }
    public bool Exists(string path) => Files.Contains(path);
}

/// <summary>Statuses in the service's form, with only what a test sets.</summary>
internal static class Reports
{
    public const string Root = "/home/ada/Hearth";

    public static StatusReport Make(
        State state = State.UpToDate,
        string? stopped = null,
        StopKind? stopKind = null,
        ProblemLine[]? problems = null,
        string[]? conflicts = null,
        MassChangeLine[]? massChange = null,
        ActivityLine[]? activity = null,
        TransferLine[]? transfers = null,
        ulong inFlight = 0,
        OriginalLine[]? originals = null,
        ulong recovered = 0,
        string root = Root) =>
        new(state, stopped, stopKind, true, "https://hearth.example", root, "laptop", "ada", 4812, 236, inFlight, [],
            problems ?? [], conflicts ?? [], originals ?? [], recovered, 12, massChange ?? [], massChange is null ? null : 7, 0, [], activity ?? [], transfers ?? [], null, null);

    public static AccountStatus Status(StatusReport? report, TrayState tray = TrayState.UpToDate, string label = "Up to date") =>
        new(new Account("a1", "https://hearth.example", "ada", "d_1", Root), new TrayView(tray, label), report);

    public static string Local(string path) => Paths.Local(Root, path);
}
