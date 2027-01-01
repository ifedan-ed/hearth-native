# ci/windows/shots.ps1 - the Windows app's screenshots and budgets, on a
# GitHub Windows runner: the test build (HearthTestSeams) against the
# stand-in, every screen in every scene it needs, in three looks: light,
# dark, and light at the largest text (Settings, Accessibility, Text
# size: 225 %). Each look is Windows' own setting in the registry, read by
# a fresh start of the app; the app writes what Windows gave it (theme,
# text scale) and the script fails when it is not the look asked for.
# The budgets (docs/plans/desktop.md, section 6) fail the run too: the
# panel shows within 150 ms (and after an idle spell); the app idles under
# 60 MB with its windows closed, as Task Manager counts (private working set).
#
#   ci/windows/shots.ps1 -App <Hearth.exe> -Standin <hearth-sync-standin.exe> -Out <folder>
param(
    [Parameter(Mandatory)] [string] $App,
    [Parameter(Mandatory)] [string] $Standin,
    [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
$App = (Resolve-Path $App).Path
$Standin = (Resolve-Path $Standin).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$work = Join-Path $Out '..\shots-runs'
$server = 'https://hearth.example.org'
$panelBudgetMs = 150
$idleBudgetMb = 60

$personalize = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$accessibility = 'HKCU:\Software\Microsoft\Accessibility'
New-Item -Force $personalize -ErrorAction SilentlyContinue | Out-Null
New-Item -Force $accessibility -ErrorAction SilentlyContinue | Out-Null

# The runs: the stand-in's grant and scene, and the screens each shows (at
# $server where no other is named).
$runs = @(
    @{ Name = 'signin'; Grant = 'deny 1500'; Scene = 'up-to-date'; Screens = @('signin', 'signin-denied') },
    @{ Name = 'waiting'; Grant = 'allow 600000'; Scene = 'up-to-date'; Screens = @('signin-waiting') },
    @{ Name = 'up-to-date'; Grant = 'allow 200'; Scene = 'up-to-date'; Screens = @('panel', 'settings-account', 'settings-folders', 'settings-network', 'settings-general') },
    @{ Name = 'syncing'; Grant = 'allow 200'; Scene = 'syncing'; Screens = @('panel') },
    @{ Name = 'paused'; Grant = 'allow 200'; Scene = 'paused'; Screens = @('panel') },
    @{ Name = 'offline'; Grant = 'allow 200'; Scene = 'offline'; Screens = @('panel') },
    @{ Name = 'stopped'; Grant = 'allow 200'; Scene = 'stopped'; Screens = @('panel', 'attention') },
    @{ Name = 'mass-change'; Grant = 'allow 200'; Scene = 'mass-change'; Screens = @('panel', 'attention') },
    @{ Name = 'problems'; Grant = 'allow 200'; Scene = 'problems'; Screens = @('panel', 'attention') },
    @{ Name = 'conflicts'; Grant = 'allow 200'; Scene = 'conflicts'; Screens = @('panel', 'conflicts') },
    @{ Name = 'gone'; Grant = 'allow 200'; Scene = 'up-to-date'; Server = 'https://gone.example'; Screens = @('settings-sign-out-failed', 'settings-account-removed') }
)
$looks = @(
    @{ Name = 'light'; Light = 1; Scale = 100 },
    @{ Name = 'dark'; Light = 0; Scale = 100 },
    @{ Name = 'large'; Light = 1; Scale = 225 }
)

$failures = @()
$budgets = @()
function Stop-Standins {
    Get-Process -Name 'hearth-sync-standin' -ErrorAction SilentlyContinue | Stop-Process -Force
    Get-Process -Name 'Hearth' -ErrorAction SilentlyContinue | Stop-Process -Force
}

foreach ($look in $looks) {
    Set-ItemProperty $personalize AppsUseLightTheme $look.Light -Type DWord
    Set-ItemProperty $personalize SystemUsesLightTheme $look.Light -Type DWord
    Set-ItemProperty $accessibility TextScaleFactor $look.Scale -Type DWord
    Start-Sleep -Seconds 2
    $expectTheme = if ($look.Light -eq 1) { 'Light' } else { 'Dark' }
    foreach ($run in $runs) {
        Stop-Standins
        $dir = Join-Path $work "$($look.Name)-$($run.Name)"
        Remove-Item -Recurse -Force $dir, (Join-Path $env:USERPROFILE 'Hearth') -ErrorAction SilentlyContinue
        New-Item -ItemType Directory -Force $dir | Out-Null
        $shots = ($run.Screens | ForEach-Object {
            $file = if ($_ -in 'panel', 'attention') { "$_-$($run.Name)" } else { $_ }
            "$_=$(Join-Path $Out "$($look.Name)\$file.png")"
        }) -join ';'
        $log = Join-Path $dir 'run.log'
        $env:HEARTH_TEST_CONFIG = Join-Path $dir 'config'
        $env:HEARTH_SYNC_PROGRAM = $Standin
        $env:HEARTH_TEST_SHOTS = $shots
        $env:HEARTH_TEST_SIGN_IN = if ($run.Server) { $run.Server } else { $server }
        $env:HEARTH_TEST_LOG = $log
        $env:HEARTH_STANDIN_GRANT = $run.Grant
        $env:HEARTH_STANDIN_SCENE = $run.Scene
        $p = Start-Process -FilePath $App -PassThru
        if (-not $p.WaitForExit(120000)) {
            $p | Stop-Process -Force
            $failures += "$($look.Name)/$($run.Name): the app did not finish in 120 s"
        }
        $facts = if (Test-Path $log) { Get-Content $log } else { @() }
        Copy-Item $log (Join-Path $Out "$($look.Name)-$($run.Name).log") -ErrorAction SilentlyContinue
        if ($p.ExitCode -ne 0) {
            $failures += "$($look.Name)/$($run.Name): exit $($p.ExitCode): $(($facts | Select-String '^error') -join ' ')"
            continue
        }
        $scale = ($facts | Select-String '^text-scale (.+)$').Matches.Groups[1].Value
        if ([double]$scale -ne $look.Scale / 100) {
            $failures += "$($look.Name)/$($run.Name): text scale $scale, asked $($look.Scale / 100)"
        }
        foreach ($t in ($facts | Select-String '^theme (\S+) (\S+)$').Matches) {
            if ($t.Groups[2].Value -ne $expectTheme) {
                $failures += "$($look.Name)/$($t.Groups[1].Value): theme $($t.Groups[2].Value), asked $expectTheme"
            }
        }
        $panel = ($facts | Select-String '^panel-ms (.+)$').Matches
        if ($panel) {
            $ms = [double]$panel.Groups[1].Value
            $budgets += "$($look.Name)/$($run.Name): panel $ms ms"
            if ($ms -gt $panelBudgetMs) { $failures += "$($look.Name)/$($run.Name): panel took $ms ms (budget $panelBudgetMs)" }
        }
        $cold = ($facts | Select-String '^panel-cold-ms (.+)$').Matches
        if ($cold) {
            $ms = [double]$cold.Groups[1].Value
            $budgets += "$($look.Name)/$($run.Name): panel after idle $ms ms"
            if ($ms -gt $panelBudgetMs) { $failures += "$($look.Name)/$($run.Name): panel after idle took $ms ms (budget $panelBudgetMs)" }
        }
        $idle = ($facts | Select-String '^idle-mb (.+)$').Matches
        if ($idle) {
            $mb = [double]$idle.Groups[1].Value
            $private = ($facts | Select-String '^private-mb (.+)$').Matches.Groups[1].Value
            $ws = ($facts | Select-String "^working-set-mb (.+)$").Matches.Groups[1].Value
            $budgets += "$($look.Name)/$($run.Name): idle $mb MB private working set (working set $ws MB, private commit $private MB)"
            if ($mb -gt $idleBudgetMb) { $failures += "$($look.Name)/$($run.Name): idle $mb MB (budget $idleBudgetMb)" }
        }
    }
}
Stop-Standins
Set-ItemProperty $accessibility TextScaleFactor 100 -Type DWord

# The largest text must change the picture: the same screen at 225 % is
# not the 100 % one (larger, so a different size or at least other pixels).
foreach ($screen in 'panel-up-to-date', 'settings-general', 'signin') {
    $a = Join-Path $Out "light\$screen.png"
    $b = Join-Path $Out "large\$screen.png"
    if ((Test-Path $a) -and (Test-Path $b) -and (Get-FileHash $a).Hash -eq (Get-FileHash $b).Hash) {
        $failures += "large/${screen}: the same picture as at 100 %"
    }
}

$budgets | ForEach-Object { Write-Host "budget: $_" }
$budgets | Set-Content (Join-Path $Out 'budgets.txt')
Get-ChildItem -Recurse $Out -Filter *.png | ForEach-Object { Write-Host "shot: $($_.FullName.Substring($Out.Length + 1))" }
if ($failures) {
    $failures | ForEach-Object { Write-Host "::error::$_" }
    exit 1
}
