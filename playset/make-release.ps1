# Builds Jord's Playset's release zip: the files that go over a LarpCity AMD FULL install's Larp\ folder.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File playset\make-release.ps1 -Version 1.0.1 -Base v1.3.1-amd-rc.3 -Full <LarpCity's FULL zip of that base> [-Denoiser <path to amd_fidelityfx_denoiser_dx12.dll>]
#
# With -Full it also makes the complete package: LarpCity's FULL zip with the playset laid over it.
# Zips are written with forward slashes (Compress-Archive in Windows PowerShell writes backslashes).
#
# The build maps this machine's folders out of the program (--remap-path-prefix), so larp.exe names no local path.
param(
    [Parameter(Mandatory)] [string]$Version,
    [Parameter(Mandatory)] [string]$Base,
    [string]$Denoiser = '',
    [string]$Full = ''
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
function New-Zip([string]$From, [string]$Zip) {
    # Zips the folder $From itself (its name becomes the top folder), entries with forward slashes.
    Remove-Item -Force $Zip -ErrorAction SilentlyContinue
    $root = Split-Path -Parent (Resolve-Path $From).Path
    $archive = [IO.Compression.ZipFile]::Open($Zip, 'Create')
    try {
        foreach ($f in Get-ChildItem -LiteralPath $From -Recurse -File) {
            $name = $f.FullName.Substring($root.Length + 1).Replace('\', '/')
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $f.FullName, $name, 'Optimal')
        }
    } finally { $archive.Dispose() }
}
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
New-Zip $larp $zip
$sums = @("$((Get-FileHash $zip -Algorithm SHA256).Hash)  $(Split-Path -Leaf $zip)")
if ($Full) {
    $fullDir = Join-Path $out 'full'
    Remove-Item -Recurse -Force $fullDir -ErrorAction SilentlyContinue
    Expand-Archive -LiteralPath $Full -DestinationPath $fullDir
    if (-not (Test-Path (Join-Path $fullDir 'Larp\configure.cmd'))) { throw "$Full has no Larp\configure.cmd: not a LarpCity FULL zip" }
    Copy-Item (Join-Path $larp '*') (Join-Path $fullDir 'Larp') -Recurse -Force
    (Get-Content -Raw (Join-Path $PSScriptRoot 'PLAYSET-README.txt')).Replace('{VERSION}', $Version).Replace('{BASE}', $Base) |
        Set-Content -Encoding ascii -NoNewline (Join-Path $fullDir 'Larp\PLAYSET-README.txt')
    $fullZip = Join-Path $out "jords-playset-v$Version-windows-amd-FULL.zip"
    New-Zip (Join-Path $fullDir 'Larp') $fullZip
    $sums = @("$((Get-FileHash $fullZip -Algorithm SHA256).Hash)  $(Split-Path -Leaf $fullZip)") + $sums
    Write-Host "full zip: $fullZip"
}
($sums + "$exeHash  larp.exe (inside the zips)") | Set-Content -Encoding ascii (Join-Path $out 'SHA256SUMS.txt')
Write-Host "zip: $zip"
Get-Content (Join-Path $out 'SHA256SUMS.txt')
