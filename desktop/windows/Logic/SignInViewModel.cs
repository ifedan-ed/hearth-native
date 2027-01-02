using Hearth.Desktop.Core;
using Hearth.Desktop.Core.Types;

namespace Hearth.Desktop.Logic;

/// <summary>Where the sign-in is: the form, or waiting for Hearth's page.</summary>
public enum SignInStage
{
    /// <summary>Server, folder, Continue.</summary>
    Form,
    /// <summary>The grant's page is open; its QR code and Cancel show.</summary>
    Waiting,
}

/// <summary>
/// Signing in (docs/plans/desktop.md, section 3.1): the Server field
/// (empty at first, the servers of the accounts already here offered),
/// the synced folder, Continue; then the service's device grant: Hearth's
/// page opens in the browser (passwords, second factors and passkeys stay
/// there), the window shows the page's QR code for a phone that is signed
/// in, and Cancel. Denied, expired or failed come back to the form with
/// the reason in an InfoBar.
/// </summary>
public sealed class SignInViewModel : Observable
{
    private readonly IHearth hearth;
    private readonly IShell shell;
    private string server = "";
    private string folder;
    private readonly string defaultFolder;
    private SignInStage stage = SignInStage.Form;
    private bool busy;
    private Qr? qr;
    private string verifyUrl = "";
    private string code = "";
    private string? problem;
    private string problemDetail = "";
    private ISigningIn? signing;

    /// <summary>
    /// A sign-in whose folder starts at <paramref name="defaultFolder"/>
    /// (Hearth in the person's home folder) under the device name
    /// <paramref name="deviceName"/> (the computer's name); or
    /// <paramref name="again"/>'s, to the same server and folder.
    /// </summary>
    public SignInViewModel(IHearth hearth, IShell shell, string defaultFolder, string deviceName, Account? again = null)
    {
        this.hearth = hearth;
        this.shell = shell;
        this.defaultFolder = defaultFolder;
        folder = again?.Folder ?? defaultFolder;
        server = again is null ? "" : HearthDesktopMethods.ServerShown(again.Server);
        DeviceName = deviceName;
    }

    /// <summary>After the device is connected (the account is kept and its service started).</summary>
    public event Action? SignedIn;

    /// <summary>What the person typed in Server.</summary>
    public string Server { get => server; set { if (Set(ref server, value)) { Raise(nameof(CanContinue)); } } }

    /// <summary>The synced folder.</summary>
    public string Folder { get => folder; set { if (Set(ref folder, value)) { Raise(nameof(CanContinue)); } } }

    /// <summary>The device's name on Hearth.</summary>
    public string DeviceName { get; }

    /// <summary>The servers already used here, offered under the field.</summary>
    public IReadOnlyList<string> KnownServers { get; private set; } = [];

    /// <summary>The form or the wait.</summary>
    public SignInStage Stage
    {
        get => stage;
        private set
        {
            if (Set(ref stage, value))
            {
                Raise(nameof(IsForm));
                Raise(nameof(IsWaiting));
            }
        }
    }

    /// <summary>Whether the form shows.</summary>
    public bool IsForm => stage == SignInStage.Form;

    /// <summary>Whether the wait shows.</summary>
    public bool IsWaiting => stage == SignInStage.Waiting;

    /// <summary>Whether Continue is under way (the button waits).</summary>
    public bool Busy { get => busy; private set { if (Set(ref busy, value)) { Raise(nameof(CanContinue)); } } }

    /// <summary>Whether Continue can be pressed.</summary>
    public bool CanContinue => !busy && server.Trim().Length > 0 && folder.Trim().Length > 0;

    /// <summary>The QR code of Hearth's page, for a phone.</summary>
    public Qr? QrCode { get => qr; private set => Set(ref qr, value); }

    /// <summary>Hearth's page for this grant.</summary>
    public string VerifyUrl { get => verifyUrl; private set => Set(ref verifyUrl, value); }

    /// <summary>The code to type on the page, when the server gives one.</summary>
    public string Code { get => code; private set { if (Set(ref code, value)) { Raise(nameof(HasCode)); } } }

    /// <summary>Whether there is a code to show.</summary>
    public bool HasCode => code.Length > 0;

    /// <summary>The InfoBar's title ("Sign-in denied"); null when there is none.</summary>
    public string? Problem { get => problem; private set { if (Set(ref problem, value)) { Raise(nameof(HasProblem)); } } }

    /// <summary>The InfoBar's words after the title (the service's reason).</summary>
    public string ProblemDetail { get => problemDetail; private set => Set(ref problemDetail, value); }

    /// <summary>Whether the InfoBar shows.</summary>
    public bool HasProblem => problem is not null;

    /// <summary>
    /// Whether the InfoBar is an error (the address, or a failure) rather
    /// than a warning (denied or expired on Hearth: nothing is broken).
    /// </summary>
    public bool ProblemIsError { get; private set; }

    /// <summary>
    /// Reads the servers of the accounts already here, for the field's
    /// suggestions, offers the last server signed in to, and a folder no
    /// account has (Hearth, Hearth 2...), where nothing was typed yet.
    /// </summary>
    public async Task LoadAsync()
    {
        var (accounts, last) = await Task.Run(() => (hearth.Accounts(), hearth.LastServer()));
        if (server.Length == 0 && last is not null)
        {
            Server = HearthDesktopMethods.ServerShown(last);
        }
        if (folder == defaultFolder)
        {
            Folder = Enumerable.Range(1, int.MaxValue).Select(n => n == 1 ? defaultFolder : $"{defaultFolder} {n}")
                .First(f => !accounts.Any(a => string.Equals(a.Folder, f, StringComparison.OrdinalIgnoreCase)));
        }
        KnownServers = accounts.Select(a => HearthDesktopMethods.ServerShown(a.Server)).Distinct().ToList();
        Raise(nameof(KnownServers));
    }

    /// <summary>
    /// Continue: shapes the server's address, starts the grant and follows
    /// it to its end. Returns when the sign-in ended (connected, denied,
    /// expired, failed or cancelled).
    /// </summary>
    public async Task ContinueAsync()
    {
        if (!CanContinue)
        {
            return;
        }
        var origin = HearthDesktopMethods.ServerOrigin(server);
        if (origin is null)
        {
            Show("Not a web address", "", error: true);
            return;
        }
        Server = HearthDesktopMethods.ServerShown(origin);
        Busy = true;
        Problem = null;
        ISigningIn? current = null;
        try
        {
            current = await Task.Run(() => hearth.SignIn(origin, folder.Trim(), DeviceName));
            signing = current;
            while (true)
            {
                var ev = await Task.Run(current.NextEvent);
                if (!ReferenceEquals(signing, current))
                {
                    return; // Cancelled meanwhile.
                }
                if (Handle(ev))
                {
                    return;
                }
            }
        }
        catch (DesktopException e)
        {
            // One that never began is shown too; a cancelled one is not.
            if (ReferenceEquals(signing, current))
            {
                Back("Couldn't sign in", Errors.Text(e), error: true);
            }
        }
        finally
        {
            Busy = false;
        }
    }

    /// <summary>Opens Hearth's page again (the browser's tab was closed).</summary>
    public void OpenAgain()
    {
        if (verifyUrl.Length > 0)
        {
            shell.OpenUri(verifyUrl);
        }
    }

    /// <summary>Cancel: ends the grant and goes back to the form.</summary>
    public void Cancel()
    {
        var current = signing;
        signing = null;
        Stage = SignInStage.Form;
        QrCode = null;
        if (current is not null)
        {
            _ = Task.Run(current.Cancel);
        }
    }

    /// <summary>Takes one event; true when the sign-in has ended.</summary>
    private bool Handle(ConnectEvent ev)
    {
        switch (ev)
        {
            case ConnectEvent.Grant g:
                VerifyUrl = g.VerifyUrl;
                Code = g.Code;
                // A code grant's page is for another device, so it is shown
                // as a QR code; a browser grant's page is opened on this
                // computer only, never handed on (sync-api.md 3.1).
                QrCode = g.Code.Length > 0 ? HearthDesktopMethods.QrCode(g.VerifyUrl) : null;
                Stage = SignInStage.Waiting;
                shell.OpenUri(g.VerifyUrl);
                return false;
            case ConnectEvent.Connected:
                signing = null;
                Stage = SignInStage.Form;
                SignedIn?.Invoke();
                return true;
            case ConnectEvent.Denied:
                Back("Sign-in denied", "");
                return true;
            case ConnectEvent.Expired:
                Back("Sign-in expired", "");
                return true;
            case ConnectEvent.Failed f:
                Back("Couldn't sign in", f.Text, error: true);
                return true;
            default:
                Back("Couldn't sign in", ev.ToString(), error: true);
                return true;
        }
    }

    private void Back(string title, string detail, bool error = false)
    {
        signing = null;
        Stage = SignInStage.Form;
        QrCode = null;
        Show(title, detail, error);
    }

    private void Show(string title, string detail, bool error)
    {
        ProblemIsError = error;
        ProblemDetail = detail;
        Problem = title;
        Raise(nameof(ProblemIsError));
    }
}
