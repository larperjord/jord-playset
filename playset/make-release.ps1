# Builds Jord's Playset's release zip: the files that go over a LarpCity AMD FULL install's Larp\ folder.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File playset\make-release.ps1 -Version 1.0.0 -Base v1.3.1-amd-rc.3 [-Denoiser <path to amd_fidelityfx_denoiser_dx12.dll>]
#
# The build maps this machine's folders out of the program (--remap-path-prefix), so larp.exe names no local path.
param(
    [Parameter(Mandatory)] [string]$Version,
    [Parameter(Mandatory)] [string]$Base,
    [string]$Denoiser = ''
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
# (CARGO_ENCODED_RUSTFLAGS, flags split by 0x1f: a folder name may hold spaces)
$env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$repo=playset", "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$rustupHome=rustup") -join [char]0x1f
Remove-Item env:RUSTFLAGS -ErrorAction SilentlyContinue
$env:CARGO_TARGET_DIR = Join-Path $repo 'target-release'
cargo build --release -p larp
if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }

$exe = Join-Path $env:CARGO_TARGET_DIR 'release\larp.exe'
# build.rs writes the replacement shaders under the repository's own target folder.
$shaders = Join-Path $repo 'target\shader-replace'
if (-not (Test-Path $shaders)) { $shaders = Join-Path $env:CARGO_TARGET_DIR 'shader-replace' }
if (-not (Test-Path $shaders)) { throw 'no shader-replace folder from the build' }

# No local path may be left in the program.
$bytes = [IO.File]::ReadAllBytes($exe)
$text = [Text.Encoding]::ASCII.GetString($bytes) + [Text.Encoding]::Unicode.GetString($bytes)
foreach ($p in @($repo, $env:USERPROFILE, (Split-Path -Parent $repo)) | Where-Object { $_ -and $_.Length -gt 3 }) {
    if ($text.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "larp.exe still names $p" }
}

$out = Join-Path $repo 'dist'
$stage = Join-Path $out 'stage'
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
$larp = Join-Path $stage 'Larp'
$bin = Join-Path $larp 'bin'
New-Item -ItemType Directory -Force (Join-Path $bin 'shader-replace') | Out-Null
Copy-Item $exe $bin
Copy-Item (Join-Path $PSScriptRoot 'launch.ps1'), (Join-Path $PSScriptRoot 'playset.env'), (Join-Path $PSScriptRoot 'playset-settings.ini'), (Join-Path $PSScriptRoot 'playset-menu_style.ini') $bin
Copy-Item (Join-Path $shaders '*') (Join-Path $bin 'shader-replace') -Recurse
if ($Denoiser) {
    New-Item -ItemType Directory -Force (Join-Path $bin 'fsr') | Out-Null
    Copy-Item $Denoiser (Join-Path $bin 'fsr')
}
$commit = (git rev-parse HEAD).Trim()
$exeHash = (Get-FileHash (Join-Path $bin 'larp.exe') -Algorithm SHA256).Hash
@(
    "Jord's Playset v$Version (on LarpCity $Base)"
    'Source: this repository at tag playset-v' + $Version
    "Commit: $commit"
    "larp.exe SHA-256: $exeHash"
) | Set-Content -Encoding ascii (Join-Path $larp 'PLAYSET-BUILD.txt')
Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $larp 'PLAYSET-LICENSE.txt')

$zip = Join-Path $out "jords-playset-v$Version-windows-amd.zip"
Remove-Item -Force $zip -ErrorAction SilentlyContinue
Compress-Archive -Path $larp -DestinationPath $zip
$zipHash = (Get-FileHash $zip -Algorithm SHA256).Hash
@("$zipHash  $(Split-Path -Leaf $zip)", "$exeHash  larp.exe (inside the zip)") | Set-Content -Encoding ascii (Join-Path $out 'SHA256SUMS.txt')
Write-Host "zip: $zip"
Get-Content (Join-Path $out 'SHA256SUMS.txt')
