# Jord's Playset 2.x (on VODKA): starts the game with vodka.exe from this folder and waits for it to end.
# Started by play.cmd (the game sees an Xbox Series X) and play-series-s.cmd (passes -SeriesS). -Intro keeps the
# game's intro video. configure.cmd starts this with -Configure to pick the game's folder.
#
# Everything stays in the install folder (the one with vodka.exe): game-dir.txt (the game's folder), cache\ (the
# shader cache), data\ (the game's saves and settings), logs\play.log (written anew at each launch).
#
# Order of settings, later wins: the playset's defaults (playset\playset.env), then your user.env and user.ps1 in
# the install folder. No update replaces those two files.
param([switch]$Intro, [switch]$SeriesS, [switch]$Configure)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $here 'vodka.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "no vodka.exe in $here" }

# The game's folder: game-dir.txt, written by configure.cmd.
$gameFile = Join-Path $here 'game-dir.txt'
if ($Configure -or -not (Test-Path -LiteralPath $gameFile)) {
    Add-Type -AssemblyName System.Windows.Forms
    $dialog = New-Object System.Windows.Forms.FolderBrowserDialog
    $dialog.Description = 'The game''s unpacked folder (the one with game_scarlett_master.exe)'
    if ($dialog.ShowDialog() -ne [System.Windows.Forms.DialogResult]::OK) { throw 'no game folder picked' }
    if (-not (Test-Path -LiteralPath (Join-Path $dialog.SelectedPath 'game_scarlett_master.exe'))) {
        throw "no game_scarlett_master.exe in $($dialog.SelectedPath)"
    }
    Set-Content -LiteralPath $gameFile -Value $dialog.SelectedPath -Encoding utf8
    Write-Host "game folder: $($dialog.SelectedPath) (in game-dir.txt)"
    if ($Configure) { return }
}
$gameDir = (Get-Content -LiteralPath $gameFile -TotalCount 1).Trim()
$title = Join-Path $gameDir 'game_scarlett_master.exe'
if (-not (Test-Path -LiteralPath $title)) { throw "no game at ${title}: run configure.cmd again" }

# Runtimes beside vodka.exe: the Direct3D 12 Agility SDK (D3D12\) and AMD FidelityFX (fsr\). The playset does not
# download anything; VODKA's own scripts\get-runtimes.ps1 does, from the vendors, and checks each file's hash.
if (-not (Test-Path -LiteralPath (Join-Path $here 'D3D12\D3D12Core.dll'))) {
    Write-Warning 'no D3D12\D3D12Core.dll beside vodka.exe: run  powershell -ExecutionPolicy Bypass -File scripts\get-runtimes.ps1 -Components D3D12,FSR  in this folder first.'
}
$fsr = Join-Path $here 'fsr'
if (-not (Test-Path -LiteralPath (Join-Path $fsr 'amd_fidelityfx_loader_dx12.dll'))) {
    Write-Warning 'no fsr\amd_fidelityfx_loader_dx12.dll beside vodka.exe: FSR upscaling and frame generation are off until scripts\get-runtimes.ps1 -Components FSR is run.'
}

# Only these switches: none taken over from the shell this is started in.
Get-ChildItem env:LARP_*, env:PLAYSET_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item -LiteralPath "env:$($_.Name)" }
$env:LARP_CACHE_DIR = Join-Path $here 'cache'
$env:LARP_DATA_DIR = Join-Path $here 'data'
$env:LARP_FSR_PATH = $fsr
$logs = Join-Path $here 'logs'
New-Item -ItemType Directory -Force $env:LARP_CACHE_DIR, $env:LARP_DATA_DIR, $logs | Out-Null

# Starting settings (F10), on a new install only: an existing settings.ini is never touched.
$seed = Join-Path $PSScriptRoot 'playset-settings.ini'
$settings = Join-Path $env:LARP_DATA_DIR '7952987A\settings.ini'
if ((Test-Path -LiteralPath $seed) -and -not (Test-Path -LiteralPath $settings)) {
    New-Item -ItemType Directory -Force (Split-Path -Parent $settings) | Out-Null
    Copy-Item -LiteralPath $seed -Destination $settings
    Write-Host "playset starting settings: $settings"
}

# Starting bindings (mouse and keyboard, vehicle camera), on a new install only: vodka.exe reads bindings.ini beside
# itself, else the one in %LOCALAPPDATA%\larp. An existing one in either place is never touched.
$bindSeed = Join-Path $PSScriptRoot 'playset-bindings.ini'
$bindings = Join-Path $here 'bindings.ini'
$bindingsShared = if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'larp\bindings.ini' } else { $null }
if ((Test-Path -LiteralPath $bindSeed) -and -not (Test-Path -LiteralPath $bindings) -and
    -not ($bindingsShared -and (Test-Path -LiteralPath $bindingsShared))) {
    Copy-Item -LiteralPath $bindSeed -Destination $bindings
    Write-Host "playset starting bindings: $bindings"
}

# Reads NAME=value lines (`#` or `;` starts a comment line, nothing in them is run). An empty value takes the
# variable away, so NAME= in user.env switches a playset default off.
function Import-EnvFile([string]$Path, [string]$Label) {
    foreach ($line in Get-Content -LiteralPath $Path) {
        $t = $line.Trim()
        if (-not $t -or $t -match '^[#;]') { continue }
        if ($t -notmatch '^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$') { Write-Warning "${Label}: skipped, not NAME=value: $line"; continue }
        $name = $Matches[1]
        $value = $Matches[2].Trim()
        if ($value -match '^"(.*)"$' -or $value -match "^'(.*)'$") { $value = $Matches[1] }
        if ($value) { Set-Item -LiteralPath "env:$name" -Value $value }
        elseif (Test-Path -LiteralPath "env:$name") { Remove-Item -LiteralPath "env:$name" }
    }
}
$playsetEnv = Join-Path $PSScriptRoot 'playset.env'
if (Test-Path -LiteralPath $playsetEnv -PathType Leaf) {
    Write-Host "playset defaults: $playsetEnv"
    Import-EnvFile $playsetEnv 'playset.env'
}
$userEnv = Join-Path $here 'user.env'
if (Test-Path -LiteralPath $userEnv -PathType Leaf) {
    Write-Host "user.env: $userEnv"
    try { Import-EnvFile $userEnv 'user.env' } catch { Write-Warning "user.env: $($_.Exception.Message) The game starts all the same." }
}
$userPs1 = Join-Path $here 'user.ps1'
if (Test-Path -LiteralPath $userPs1 -PathType Leaf) {
    Write-Host "user.ps1: $userPs1"
    try { . $userPs1 } catch {
        Write-Warning "user.ps1, line $($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message) The game starts all the same."
    }
    $ErrorActionPreference = 'Stop'
}

# The playset's own settings (PLAYSET_*), read here and not passed to the game.
$budget = $env:PLAYSET_CARD_BUDGET_MB
Remove-Item env:PLAYSET_* -ErrorAction SilentlyContinue
$args_ = @('run', "`"$title`"", '--execute', '--console', $(if ($SeriesS) { 'series-s' } else { 'series-x' }))
if ($budget) {
    if ($budget -notmatch '^[1-9][0-9]{2,5}$') { throw "PLAYSET_CARD_BUDGET_MB is a number of MB (as 13400), not $budget" }
    $args_ += @('--card-budget', $budget)
}
$args_ += '--'
if (-not $Intro) { $args_ += '-skipToIIS' }

$buildFile = Join-Path $here 'PLAYSET-BUILD.txt'
if (Test-Path -LiteralPath $buildFile) { Write-Host ((Get-Content -LiteralPath $buildFile -TotalCount 1) + ' - built on VODKA (github.com/skuza-oss/vodka)') }
Write-Host "game: $title, as an Xbox Series $(if ($SeriesS) { 'S' } else { 'X' })"
Write-Host "output size: $(if ($env:LARP_RESOLUTION) { $env:LARP_RESOLUTION } else { 'the game''s default (set LARP_RESOLUTION in user.env)' }), card budget: $(if ($budget) { "$budget MB" } else { 'the system''s' })"
$log = Join-Path $logs 'play.log'
Write-Host "log:  $log"
Set-Location -LiteralPath $here
$p = Start-Process -FilePath $exe -ArgumentList $args_ -NoNewWindow -PassThru `
    -RedirectStandardOutput $log -RedirectStandardError "$log.err"
$null = $p.Handle
$p.WaitForExit()
Get-Content -LiteralPath "$log.err" | Add-Content -LiteralPath $log
Remove-Item -LiteralPath "$log.err"
Write-Host "exit $($p.ExitCode)"
exit $p.ExitCode
