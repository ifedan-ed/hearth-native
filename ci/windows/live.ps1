# ci/windows/live.ps1 - the Windows app as a person gets it, on the real
# sync service and a real, throwaway Hearth (ci/windows/hearth.sh in WSL),
# on a GitHub Windows runner. Three parts, in this order:
#
#  journey  Hearth-Setup.exe installed, the app driven through its own
#           windows (UI Automation) and the browser's page allowed
#           (ci/desktop-e2e/web.py): sign in, both ways with a second
#           computer, a pause, a conflict settled with Keep this copy, a
#           folder's with Keep both, a large removal kept and then
#           allowed, an update over the running app,
#           a start as at sign-in to Windows, sign out, sign in again, an
#           uninstall while it syncs.
#  msix     the unsigned MSIX installed (Add-AppxPackage -AllowUnsigned):
#           sign in, a file each way, removal while it syncs.
#  shared   core/crates/desktop/tests/live.rs: two computers through the
#           shared code, with the line cut.
#
# Every step says itself and fails the run. Pictures of the whole screen
# and each service's log go to -Out.
#
#   ci/windows/live.ps1 -Setup <Hearth-Setup.exe> -Msix <Hearth.msix> -Sync <hearth-sync.exe>
#     -LiveTest <live.exe> -Server <hearth, for Linux> -Out <folder> [-Parts journey,msix,shared]
#     [-Before <Hearth-Setup.exe>]
#
# With -Before, an earlier version's installer, the journey starts on that
# version and its update is the one from it to -Setup.
param(
    [Parameter(Mandatory)] [string] $Setup,
    [Parameter(Mandatory)] [string] $Msix,
    [Parameter(Mandatory)] [string] $Sync,
    [Parameter(Mandatory)] [string] $LiveTest,
    [Parameter(Mandatory)] [string] $Server,
    [Parameter(Mandatory)] [string] $Out,
    [string[]] $Parts = @('journey', 'msix', 'shared'),
    [string] $Before
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
$Setup, $Msix, $Sync, $LiveTest, $Server = $Setup, $Msix, $Sync, $LiveTest, $Server | ForEach-Object { (Resolve-Path $_).Path }
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$web = (Resolve-Path (Join-Path $PSScriptRoot '..\desktop-e2e\web.py')).Path
$python = (Get-Command python).Source
$first = if ($Before) { (Resolve-Path $Before).Path } else { $Setup }
$url = 'http://localhost:8411'
$user = 'deske2e'
$folder = Join-Path $env:USERPROFILE 'Hearth'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$work = Join-Path $env:RUNNER_TEMP 'hearth-live'
New-Item -ItemType Directory -Force $work | Out-Null

function Step([string] $what) { Write-Host "== $(Get-Date -Format HH:mm:ss) $what" }

# Waits until $test gives something, and returns it.
function Until([string] $what, [scriptblock] $test, [int] $seconds = 120) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) {
        $got = & $test
        if ($got) { return $got }
        Start-Sleep -Milliseconds 300
    }
    throw "waited $seconds s: $what"
}

function Shot([string] $name) {
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $image = [System.Drawing.Bitmap]::new($b.Width, $b.Height)
    $g = [System.Drawing.Graphics]::FromImage($image)
    $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $b.Size)
    $image.Save((Join-Path $Out "$name.png"))
    $g.Dispose(); $image.Dispose()
}

# --- The app's windows, through UI Automation ------------------------------

$UIA = [System.Windows.Automation.AutomationElement]
$Scope = [System.Windows.Automation.TreeScope]
function Condition($property, $value) { [System.Windows.Automation.PropertyCondition]::new($property, $value) }

# The element named $name (of control type $type when given) in the app's windows; none when it is not there.
function Find([string] $name, [string] $type) {
    foreach ($p in Get-Process -Name Hearth -ErrorAction SilentlyContinue) {
        foreach ($w in $UIA::RootElement.FindAll($Scope::Children, (Condition $UIA::ProcessIdProperty $p.Id))) {
            $c = Condition $UIA::NameProperty $name
            if ($type) {
                $c = [System.Windows.Automation.AndCondition]::new($c, (Condition $UIA::ControlTypeProperty ([System.Windows.Automation.ControlType]::$type)))
            }
            $e = $w.FindFirst($Scope::Descendants, $c)
            if ($e) { return $e }
        }
    }
}
function Press([string] $name, [int] $seconds = 30) {
    $e = Until "a button $name" { Find $name 'Button' | Where-Object { $_.Current.IsEnabled } } $seconds
    $e.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function See([string] $name, [int] $seconds = 60) { Until "'$name' on the screen" { Find $name } $seconds | Out-Null }

# The address the app asked the browser to open: on the browser's command line.
function BrowserPage {
    Until "the browser's page" {
        Get-CimInstance Win32_Process -Filter "Name='msedge.exe' OR Name='chrome.exe' OR Name='firefox.exe' OR Name='iexplore.exe'" |
            ForEach-Object { if ($_.CommandLine -match "$url/\S*connect/[\w-]+") { $Matches[0] } } | Select-Object -First 1
    }
}
function CloseBrowser { Get-Process msedge, chrome, firefox, iexplore -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue }

function Allow([string] $page) {
    & $python -I $web $url $user (Join-Path $work 'password') allow $page
    if ($LASTEXITCODE) { throw "the browser's Allow failed" }
}

# The sign-in page, as a person fills it.
function SignIn([string] $shots) {
    $server = Until 'the Server field' { Find 'Server' }
    $edit = if ($server.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit) { $server }
        else { $server.FindFirst($Scope::Subtree, (Condition $UIA::ControlTypeProperty ([System.Windows.Automation.ControlType]::Edit))) }
    $edit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($url)
    # The mark is read from its file after the window shows.
    Start-Sleep -Seconds 1
    Shot "$shots-signin"
    Press 'Continue'
    $page = BrowserPage
    # The browser's own window covers the app's on the runner's small screen.
    CloseBrowser
    Start-Sleep -Seconds 1
    Shot "$shots-waiting"
    Allow $page
    See 'Up to date' 120
    Shot "$shots-panel"
}

# --- The second computer: the sync service alone, with a home of its own ---

$other = @{ Home = (Join-Path $work 'other\a1'); Folder = (Join-Path $work 'other-Hearth') }
function StartOther {
    New-Item -ItemType Directory -Force (Split-Path $other.Home), $other.Folder | Out-Null
    $log = Join-Path $work 'other-connect.txt'
    $p = Start-Process $Sync -ArgumentList '--home', $other.Home, 'connect', $url, $other.Folder, '--name', 'other', '--token-store', 'file', '--events' -RedirectStandardOutput $log -NoNewWindow -PassThru
    $grant = Until "the second computer's grant" { Get-Content $log -TotalCount 1 -ErrorAction SilentlyContinue } | ConvertFrom-Json
    Allow $grant.verify_url
    if (-not $p.WaitForExit(60000)) { throw 'the second computer did not connect' }
    Get-Content $log | Select-Object -Skip 1 | Write-Host
    Start-Process $Sync -ArgumentList '--home', $other.Home, 'run' -RedirectStandardError (Join-Path $Out 'other-service.log') -NoNewWindow | Out-Null
}
function OtherAsks([string[]] $words) {
    & $Sync --home $other.Home @words
    if ($LASTEXITCODE) { throw "the second computer: $words" }
}

function Holds([string] $path, [string] $text, [int] $seconds = 120) {
    Until "$path to hold '$text'" { (Test-Path -LiteralPath $path) -and ((Get-Content -Raw -LiteralPath $path -ErrorAction SilentlyContinue) -eq $text) } $seconds | Out-Null
}
function Put([string] $path, [string] $text) {
    New-Item -ItemType Directory -Force (Split-Path $path) | Out-Null
    [IO.File]::WriteAllText($path, $text)
}

# The app's service processes (the second computer's runs from another file).
function Services { @(Get-Process -Name hearth-sync -ErrorAction SilentlyContinue | Where-Object { $_.Path -ne $Sync }) }
function Apps { @(Get-Process -Name Hearth -ErrorAction SilentlyContinue) }
function NothingRuns([string] $when) {
    if (Apps) { throw "${when}: the app still runs" }
    if (Services) { throw "${when}: a service still runs" }
}

function Sum([string] $file) { (Get-FileHash $file).Hash }
function RunSetup([string] $program, [string[]] $arguments) {
    $p = Start-Process $program -ArgumentList $arguments -PassThru
    if (-not $p.WaitForExit(180000)) { throw "$program did not end" }
    if ($p.ExitCode) { throw "$program ended with $($p.ExitCode)" }
}

# --- The installed app -----------------------------------------------------

$installed = Join-Path $env:LOCALAPPDATA 'Programs\Hearth'
$app = Join-Path $installed 'Hearth.exe'
$accounts = Join-Path $env:LOCALAPPDATA 'Hearth\accounts.json'

function Journey {
    Step 'the installer as a person sees it'
    $p = Start-Process $Setup -PassThru
    Start-Sleep -Seconds 6
    Shot 'installer'
    Get-Process | Where-Object { $_.ProcessName -like 'Hearth-Setup*' } | Stop-Process -Force
    Start-Sleep -Seconds 1

    Step 'install: no administrator, the app starts'
    RunSetup $first '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$(Join-Path $Out 'install.log')"
    Write-Host "the service installed: $(Sum (Join-Path $installed 'hearth-sync.exe'))"
    if (-not (Test-Path (Join-Path $installed 'hearth-sync.exe'))) { throw 'the service is not installed' }

    Step 'sign in through the browser'
    SignIn 'journey'
    if (-not (Test-Path $folder)) { throw "$folder was not made" }
    if ((Services).Count -ne 1) { throw 'not one service runs' }
    $value = (Get-ItemProperty $runKey).Hearth
    if ($value -ne "`"$app`" --background") { throw "the Run key says $value" }

    Step 'both ways with a second computer'
    StartOther
    Put (Join-Path $folder 'Docs\from-the-app.txt') 'from the app'
    Holds (Join-Path $other.Folder 'Docs\from-the-app.txt') 'from the app'
    Put (Join-Path $other.Folder 'from-the-other.txt') 'from the other'
    Holds (Join-Path $folder 'from-the-other.txt') 'from the other'
    Put (Join-Path $folder 'shared.txt') 'first'
    Holds (Join-Path $other.Folder 'shared.txt') 'first'

    Step 'pause: a change stays here; resumed, a change on both sides is a conflict'
    Start-Process $app
    See 'Up to date'
    Press 'Pause syncing'
    See 'Resume syncing'
    Shot 'journey-paused'
    Put (Join-Path $folder 'shared.txt') 'changed here'
    Put (Join-Path $other.Folder 'shared.txt') 'changed there'
    Put (Join-Path $other.Folder 'while-paused.txt') 'later'
    Start-Sleep -Seconds 8
    if (Test-Path (Join-Path $folder 'while-paused.txt')) { throw 'a paused app fetched a file' }
    Press 'Resume syncing'
    Holds (Join-Path $folder 'while-paused.txt') 'later'
    Until 'both versions here' { (Get-ChildItem $folder -Filter 'shared*').Count -eq 2 } | Out-Null
    $texts = (Get-ChildItem $folder -Filter 'shared*' | ForEach-Object { Get-Content -Raw -LiteralPath $_.FullName } | Sort-Object) -join '|'
    if ($texts -ne 'changed here|changed there') { throw "the two versions: $texts" }
    Until 'both versions there' { (Get-ChildItem $other.Folder -Filter 'shared*').Count -eq 2 } | Out-Null
    See '1 conflict'
    Shot 'journey-conflict'
    Press '1 conflict'
    See 'Keep both'
    Start-Sleep -Seconds 1
    Shot 'journey-conflicts'
    Press 'Keep this copy'
    foreach ($side in $folder, $other.Folder) {
        Until "one version in $side" { (Get-ChildItem $side -Filter 'shared*').Count -eq 1 } | Out-Null
        Holds (Join-Path $side 'shared.txt') 'changed here'
    }
    # 10 is the Recycle Bin.
    $bin = (New-Object -ComObject Shell.Application).Namespace(10)
    Until 'the original in the Recycle Bin' { $bin.Items() | Where-Object { $_.Name -like 'shared (replaced)*' } } | Out-Null

    Step 'a folder on each side takes one name: Keep both'
    Put (Join-Path $folder 'Left\l.txt') 'from the left'
    Put (Join-Path $other.Folder 'Right\r.txt') 'from the right'
    Holds (Join-Path $other.Folder 'Left\l.txt') 'from the left'
    Holds (Join-Path $folder 'Right\r.txt') 'from the right'
    Start-Process $app
    See 'Up to date'
    Press 'Pause syncing'
    See 'Resume syncing'
    OtherAsks 'pause'
    Start-Sleep -Seconds 2
    [IO.Directory]::Move((Join-Path $folder 'Left'), (Join-Path $folder 'Trip'))
    [IO.Directory]::Move((Join-Path $other.Folder 'Right'), (Join-Path $other.Folder 'Trip'))
    OtherAsks 'resume'
    Start-Sleep -Seconds 10
    Press 'Resume syncing'
    Press '1 conflict' 120
    See 'Keep both'
    Start-Sleep -Seconds 1
    Shot 'journey-conflict-folder'
    Press 'Keep both'
    foreach ($side in $folder, $other.Folder) {
        Until "both folders in $side under names of their own" {
            $trips = @(Get-ChildItem $side -Directory -Filter 'Trip*')
            $files = ($trips | Get-ChildItem | ForEach-Object Name | Sort-Object) -join '|'
            $trips.Count -eq 2 -and -not ($trips.Name -like '*(conflict *') -and $files -eq 'l.txt|r.txt'
        } | Out-Null
    }

    Step 'a large removal: Keep files puts them back, Allow lets them go'
    # Over the service's line of 100 files.
    1..120 | ForEach-Object { Put (Join-Path $folder "Many\$_.txt") "file $_" }
    $many = { param($side) @(Get-ChildItem (Join-Path $side 'Many') -ErrorAction SilentlyContinue).Count }
    Until 'the many files there' { (& $many $other.Folder) -eq 120 } | Out-Null
    foreach ($answer in @{ Press = 'Keep files'; Left = 120 }, @{ Press = 'Allow'; Left = 0 }) {
        Start-Process $app
        See 'Up to date'
        # Out of the folder in one step, on the same disk.
        [IO.Directory]::Move((Join-Path $folder 'Many'), (Join-Path $env:USERPROFILE "gone-$($answer.Left)"))
        Press 'Large removal on Hearth' 120
        See $answer.Press
        Start-Sleep -Seconds 1
        Shot "journey-removal-$($answer.Left)"
        if ((& $many $other.Folder) -ne 120) { throw 'the removal did not wait' }
        Press $answer.Press
        Until "$($answer.Left) files here" { (& $many $folder) -eq $answer.Left } | Out-Null
        if ($answer.Left -eq 0) {
            # The second computer asks before it removes them from its disk.
            Until 'the second computer to ask' { (& $Sync --home $other.Home status) -match 'large number of files' } | Out-Null
            if ((& $many $other.Folder) -ne 120) { throw 'the removal there did not wait' }
            OtherAsks 'approve'
        }
        Until "$($answer.Left) files there" { (& $many $other.Folder) -eq $answer.Left } | Out-Null
    }
    Start-Process $app
    See 'Up to date'

    Step 'an update over the running app'
    $old = (Services).Id
    RunSetup $Setup '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$(Join-Path $Out 'update.log')"
    $after = Until 'the service after the update' { Services }
    if ($after.Id -eq $old) { throw 'the service was not replaced' }
    Write-Host "the service installed: $(Sum (Join-Path $installed 'hearth-sync.exe'))"
    if ((Sum (Join-Path $installed 'hearth-sync.exe')) -ne (Sum $Sync)) { throw 'the service installed is not the new one' }
    See 'Up to date'
    Put (Join-Path $folder 'after-update.txt') 'updated'
    Holds (Join-Path $other.Folder 'after-update.txt') 'updated'

    Step 'sign-in to Windows: the Run key starts the app in the tray and its service'
    RunSetup $app '--stop'
    NothingRuns 'after --stop'
    cmd /c "start `"`" $value"
    Until 'the service' { Services } | Out-Null
    Put (Join-Path $folder 'after-sign-in.txt') 'signed in'
    Holds (Join-Path $other.Folder 'after-sign-in.txt') 'signed in'
    if (Find 'Up to date') { throw 'the panel opened at sign-in to Windows' }
    Shot 'journey-background'

    Step 'sign out: the service ends, the device goes, the folder stays'
    Start-Process $app
    Press 'Settings'
    See 'Device name'
    Start-Sleep -Seconds 1
    Shot 'journey-settings'
    Press 'Sign out'
    Until 'the service to end' { -not (Services) } | Out-Null
    Until 'no account' { -not (Get-Content -Raw $accounts | ConvertFrom-Json) } | Out-Null
    Holds (Join-Path $folder 'shared.txt') (Get-Content -Raw (Join-Path $folder 'shared.txt'))
    Start-Sleep -Seconds 1
    Shot 'journey-signed-out'

    Step 'sign in again to the same folder'
    Press 'Add'
    SignIn 'journey-again'
    Put (Join-Path $folder 'again.txt') 'again'
    Holds (Join-Path $other.Folder 'again.txt') 'again'

    Step 'uninstall while it syncs'
    RunSetup (Join-Path $installed 'unins000.exe') '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$(Join-Path $Out 'uninstall.log')"
    # The uninstaller goes on from a copy of itself for a moment.
    Until 'the program folder to go' { -not (Test-Path $app) } 60 | Out-Null
    NothingRuns 'after the uninstall'
    # Asked to stop, not cut off: its last line says so.
    $last = Get-Content (Join-Path $env:LOCALAPPDATA 'Hearth\accounts\a1\service.log') -Tail 1
    if ($last -notmatch 'stopped$') { throw "the service's last line: $last" }
    if ((Get-ItemProperty $runKey).Hearth) { throw 'the Run key stayed' }
    Holds (Join-Path $folder 'again.txt') 'again'
}

# --- The MSIX --------------------------------------------------------------

function Package {
    Step 'the MSIX: installed unsigned, as an administrator'
    Get-ChildItem $folder -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force
    if (-not (Test-Path $other.Home)) { StartOther }
    Remove-Item -Recurse -Force (Join-Path $env:LOCALAPPDATA 'Hearth') -ErrorAction SilentlyContinue
    Add-AppxPackage -Path $Msix -AllowUnsigned
    $package = Get-AppxPackage -Name com.danvics.hearth.desktop
    Write-Host "installed $($package.PackageFullName)"
    Start-Process 'explorer.exe' "shell:AppsFolder\$($package.PackageFamilyName)!App"
    SignIn 'msix'
    Put (Join-Path $folder 'from-the-package.txt') 'packaged'
    Holds (Join-Path $other.Folder 'from-the-package.txt') 'packaged'
    Put (Join-Path $other.Folder 'to-the-package.txt') 'hello'
    Holds (Join-Path $folder 'to-the-package.txt') 'hello'

    Step 'the MSIX: removed while it syncs'
    Remove-AppxPackage $package.PackageFullName
    Until 'the package to end' { -not (Apps) -and -not (Services) } 30 | Out-Null
    if (Get-AppxPackage -Name com.danvics.hearth.desktop) { throw 'the package stayed' }
    Holds (Join-Path $folder 'from-the-package.txt') 'packaged'
}

# --- The shared code's own run ---------------------------------------------

function Shared {
    Step "the shared code's run: two computers, a conflict, a pause, the line cut"
    $env:HEARTH_DESKTOP_E2E_URL = 'http://localhost:8412'
    $env:HEARTH_DESKTOP_E2E_BACKEND = 'localhost:8413'
    $env:HEARTH_DESKTOP_E2E_USER = $user
    $env:HEARTH_DESKTOP_E2E_PASSWORD_FILE = Join-Path $work 'password'
    $env:HEARTH_DESKTOP_E2E_WEB = $web
    $env:HEARTH_DESKTOP_E2E_PYTHON = $python
    $env:HEARTH_SYNC_PROGRAM = $Sync
    $env:HEARTH_DESKTOP_E2E_WORK = Join-Path $work 'devices'
    $env:HEARTH_DESKTOP_E2E_OUT = $Out
    $env:HEARTH_DESKTOP_E2E_SHOTS = ''
    $env:HEARTH_DESKTOP_E2E_MOVE = ''
    New-Item -ItemType Directory -Force $env:HEARTH_DESKTOP_E2E_WORK | Out-Null
    & $LiveTest --ignored --nocapture --test-threads 1
    if ($LASTEXITCODE) { throw "the shared code's run failed" }
}

# --- The run ---------------------------------------------------------------

Step 'a throwaway Hearth in WSL'
function Linux([string] $path) { (wsl.exe -d Ubuntu-24.04 -- wslpath -a ($path -replace '\\', '/')).Trim() }
$script = Join-Path $work 'hearth.sh'
# A checkout on Windows may have given the script Windows' line ends.
[IO.File]::WriteAllText($script, ([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'hearth.sh')) -replace "`r", ''))
$hearth = Start-Process wsl.exe -ArgumentList '-d', 'Ubuntu-24.04', '-u', 'root', '--', 'bash', (Linux $script), (Linux $Server), (Linux $work) -NoNewWindow -PassThru
try {
    Until 'Hearth to answer' {
        if ($hearth.HasExited) { throw 'the throwaway Hearth ended' }
        Test-Path (Join-Path $work 'ready')
    } 600 | Out-Null
    # WSL's own welcome window would stand behind every picture.
    Get-Process wslsettings -ErrorAction SilentlyContinue | Stop-Process -Force
    if ('journey' -in $Parts) { Journey }
    if ('msix' -in $Parts) { Package }
    if ('shared' -in $Parts) { Shared }
    Step 'done'
}
catch {
    Shot 'failed'
    Write-Host "::error::$($_.Exception.Message) ($($_.InvocationInfo.ScriptLineNumber))"
    foreach ($p in Get-Process -Name Hearth -ErrorAction SilentlyContinue) {
        foreach ($w in $UIA::RootElement.FindAll($Scope::Children, (Condition $UIA::ProcessIdProperty $p.Id))) {
            Write-Host "window '$($w.Current.Name)':"
            foreach ($e in $w.FindAll($Scope::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) {
                Write-Host "  $($e.Current.ControlType.ProgrammaticName) '$($e.Current.Name)' enabled $($e.Current.IsEnabled)"
            }
        }
    }
    exit 1
}
finally {
    $logs = @{
        app    = Join-Path $env:LOCALAPPDATA 'Hearth\accounts\*\service.log'
        msix   = Join-Path $env:LOCALAPPDATA 'Packages\com.danvics.hearth.desktop*\LocalCache\Local\Hearth\accounts\*\service.log'
        shared = Join-Path $work 'devices\*\hearth-desktop\accounts\*\service.log'
    }
    foreach ($kind in $logs.Keys) {
        $n = 0
        Get-ChildItem $logs[$kind] -ErrorAction SilentlyContinue | ForEach-Object { Copy-Item $_.FullName (Join-Path $Out "$kind-service-$((++$n)).log") }
    }
    Copy-Item (Join-Path $work 'server-*.log') $Out -ErrorAction SilentlyContinue
    Get-Process -Name Hearth, hearth-sync -ErrorAction SilentlyContinue | Stop-Process -Force
    $hearth | Stop-Process -Force -ErrorAction SilentlyContinue
}
