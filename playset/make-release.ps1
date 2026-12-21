# Builds Jord's Playset 2.x's release zip: a complete portable folder (vodka.exe, its replacement shaders, the
# playset's launcher and defaults, VODKA's licences and its runtime downloader). Nothing is downloaded here.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File playset\make-release.ps1 -Version 2.0.0
#
# Build settings follow VODKA's own release script (scripts\build-release.ps1): -C target-cpu=x86-64-v3 (an AVX2
# processor, as VODKA requires), fat LTO and one codegen unit (Cargo.toml's release profile), --locked, target
# x86_64-pc-windows-msvc. Differences: its own Cargo folder (target\playset), no Tauri launcher, no installer, and
# --remap-path-prefix so vodka.exe names no folder of this machine (checked after the build).
# The replacement shaders are taken from target\shader-replace (build.rs writes them there, whatever the Cargo
# folder), leaving out the retired ones, as VODKA's script does.
param(
    [Parameter(Mandatory)] [ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$')] [string]$Version,
    [switch]$AllowDirty
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$repo = (Get-Item -LiteralPath (Split-Path -Parent $PSScriptRoot)).FullName
# larp-core's crate folder ends up inside vodka.exe (see the check after the build), so the build folder has to be
# a plain one at a drive's root (a junction there to the real folder does), and the script has to be started by that
# path: started through the real folder's path, that path is what the program would name.
if ($repo -notmatch '^[A-Za-z]:\\[A-Za-z0-9._-]+$') {
    throw "build from a plain folder at a drive root (for example a junction C:\playset-build), and start this script by that path; this run sees $repo"
}
Set-Location -LiteralPath $repo

function New-Zip([string]$From, [string]$Zip) {
    # Zips the folder $From itself (its name becomes the top folder), entries with forward slashes.
    Remove-Item -Force -LiteralPath $Zip -ErrorAction SilentlyContinue
    $root = Split-Path -Parent (Resolve-Path -LiteralPath $From).Path
    $archive = [IO.Compression.ZipFile]::Open($Zip, 'Create')
    try {
        foreach ($f in Get-ChildItem -LiteralPath $From -Recurse -File) {
            $name = $f.FullName.Substring($root.Length + 1).Replace('\', '/')
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $f.FullName, $name, 'Optimal')
        }
    } finally { $archive.Dispose() }
}

# The commit being released, from a clean checkout so the build matches it.
$commit = (git rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0 -or $commit -notmatch '^[0-9a-f]{40}$') { throw 'could not read the checkout commit' }
if (-not $AllowDirty) {
    $dirty = git status --porcelain=v1 --untracked-files=all
    if ($dirty) { throw "the checkout has uncommitted changes:`n$($dirty -join "`n")`ncommit them or pass -AllowDirty (test builds only)" }
}
$vodkaVersion = ([regex]::Match((Get-Content -Raw -LiteralPath (Join-Path $repo 'apps\larp\Cargo.toml')), '(?m)^version\s*=\s*"([^"]+)"')).Groups[1].Value
if (-not $vodkaVersion) { throw 'no version in apps\larp\Cargo.toml' }
$buildId = $commit.Substring(0, 12) + '-' + (Get-Date).ToUniversalTime().ToString('yyyyMMddHHmmss')

# --- Build vodka.exe -------------------------------------------------------------------------------------------
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
$target = Join-Path $repo 'target\playset'
$triple = 'x86_64-pc-windows-msvc'
# CARGO_ENCODED_RUSTFLAGS: flags split by 0x1f, so a folder name may hold spaces. No target-cpu=native anywhere.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-C', 'target-cpu=x86-64-v3'
    "--remap-path-prefix=$repo=playset"
    "--remap-path-prefix=$cargoHome=cargo"
    "--remap-path-prefix=$rustupHome=rustup"
) -join [char]0x1f
Remove-Item env:RUSTFLAGS -ErrorAction SilentlyContinue
$env:CARGO_TARGET_DIR = $target
$env:CARGO_PROFILE_RELEASE_LTO = 'fat'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
$env:VODKA_BUILD_ID = $buildId
cargo build --release --locked -p larp --target $triple
if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
$exe = Join-Path $target "$triple\release\vodka.exe"
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "no vodka.exe at $exe" }

# The program carries this build's ID (apps\larp\build.rs), so a stale vodka.exe can never be zipped.
$bytes = [IO.File]::ReadAllBytes($exe)
$latin = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
$ids = @([regex]::Matches($latin, 'VODKA-BUILD-ID:([0-9a-f]{12}-\d{14});') | ForEach-Object { $_.Groups[1].Value } | Select-Object -Unique)
if ($ids.Count -ne 1 -or $ids[0] -ne $buildId) { throw "vodka.exe has build ID $($ids -join ', '), expected $buildId" }

# No local path may be left in the program (both slash directions, ASCII and UTF-16).
# larp-core compiles its own folder into the program (env!("CARGO_MANIFEST_DIR"), which no remap reaches), so
# build from a neutral folder: a checkout or a junction such as C:\playset-build, not a folder under your own name.
$text = $latin + [Text.Encoding]::Unicode.GetString($bytes)
# The one path that stays is larp-core's own crate folder under the build folder, so that folder has to be neutral:
# it must not sit under the user profile, and that single string is taken out before the check below.
if ($repo.StartsWith($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase)) { throw "build from a neutral folder, not from under $env:USERPROFILE" }
$text = $text.Replace((Join-Path $repo 'crates\larp-core'), '<larp-core>')
$paths = @($repo, $env:USERPROFILE, (Split-Path -Parent $repo), $cargoHome, $rustupHome) | Where-Object { $_ -and $_.Length -gt 3 }
foreach ($p in $paths) {
    foreach ($form in @($p, $p.Replace('\', '/'))) {
        if ($text.IndexOf($form, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "vodka.exe still names $form" }
    }
}

# The embedded shader translation manifest must be valid (as VODKA's script checks), without any LARP_* switch.
$saved = @{}
Get-ChildItem env:LARP_* -ErrorAction SilentlyContinue | ForEach-Object { $saved[$_.Name] = $_.Value; Remove-Item -LiteralPath "env:$($_.Name)" }
try {
    & $exe shader-key
    if ($LASTEXITCODE -ne 0) { throw "vodka.exe shader-key failed (exit $LASTEXITCODE): the embedded translation manifest is stale or invalid" }
} finally {
    foreach ($k in $saved.Keys) { Set-Item -LiteralPath "env:$k" -Value $saved[$k] }
}

# --- Replacement shaders, as scripts\build-release.ps1 collects them -------------------------------------------
$shaderSource = Join-Path $repo 'shaders\replace'
$shaderOutput = Join-Path $repo 'target\shader-replace'
$retiredRs = Get-Content -Raw -LiteralPath (Join-Path $repo 'crates\larp-gpu\src\retired_shaders.rs')
$retiredBlocks = [regex]::Matches(($retiredRs -replace '(?m)//.*$', ''), '(?ms)^[ \t]*const RETIRED:\s*&\[&str\]\s*=\s*&\[(.*?)\];')
if ($retiredBlocks.Count -ne 1) { throw 'expected one RETIRED shader list in retired_shaders.rs' }
$retiredBlock = $retiredBlocks[0].Groups[1].Value.Trim() -replace ',$', ''
$retired = @(foreach ($entry in $retiredBlock.Split(',')) {
    if ($entry.Trim() -cnotmatch '^"([0-9a-f]{16}\.(?:compute|pixel|vertex|mesh))"$') { throw "unexpected RETIRED entry in retired_shaders.rs: '$entry'" }
    $Matches[1]
})
$latestInclude = Get-ChildItem -LiteralPath (Join-Path $repo 'shaders') -File -Recurse |
    Where-Object Extension -In '.hlsli', '.h' | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
$sources = @(Get-ChildItem -LiteralPath $shaderSource -File |
    Where-Object Extension -In '.hlsl', '.views', '.interface', '.cbvs', '.srvs', '.tsrvs', '.tuavs' |
    Where-Object { $retired -notcontains [IO.Path]::GetFileNameWithoutExtension($_.Name).ToLowerInvariant() })
if (-not ($sources | Where-Object Extension -EQ '.hlsl')) { throw 'no replacement shader sources' }
function Get-ShaderOutput([IO.FileInfo]$Source, [string]$Name) {
    $path = Join-Path $shaderOutput $Name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "missing shader output $path" }
    $output = Get-Item -LiteralPath $path
    if ($Source.Extension -eq '.hlsl') {
        if ($output.Length -lt 32 -or $output.LastWriteTimeUtc -lt $Source.LastWriteTimeUtc -or
            ($latestInclude -and $output.LastWriteTimeUtc -lt $latestInclude.LastWriteTimeUtc)) {
            throw "shader output $path is incomplete or stale: build again"
        }
    } elseif ((Get-FileHash -LiteralPath $path).Hash -ne (Get-FileHash -LiteralPath $Source.FullName).Hash) {
        throw "shader metadata $path differs from its source: build again"
    }
    $output
}
# Only this compute shader has an unoptimised Blackwell variant (nvidia-od\), as in VODKA's package.
$shadowName = '191ecaed66eea3b1.compute.dxil'
$shaderFiles = [ordered]@{}
foreach ($source in $sources) {
    $name = if ($source.Extension -eq '.hlsl') { [IO.Path]::ChangeExtension($source.Name, '.dxil') } else { $source.Name }
    $shaderFiles[$name] = Get-ShaderOutput $source $name
    if ($name -eq $shadowName) { $shaderFiles["nvidia-od/$shadowName"] = Get-ShaderOutput $source "nvidia-od/$shadowName" }
}

# --- Stage and zip --------------------------------------------------------------------------------------------
$out = Join-Path $repo 'dist\playset'
$stage = Join-Path $out 'stage'
Remove-Item -Recurse -Force -LiteralPath $stage -ErrorAction SilentlyContinue
$top = Join-Path $stage 'JordsPlayset'
foreach ($d in 'playset', 'scripts', 'licenses', 'shader-replace') { New-Item -ItemType Directory -Force (Join-Path $top $d) | Out-Null }
Copy-Item -LiteralPath $exe -Destination (Join-Path $top 'vodka.exe')
foreach ($name in $shaderFiles.Keys) {
    $to = Join-Path $top "shader-replace\$($name.Replace('/', '\'))"
    New-Item -ItemType Directory -Force (Split-Path -Parent $to) | Out-Null
    Copy-Item -LiteralPath $shaderFiles[$name].FullName -Destination $to
}
$copies = [ordered]@{
    'playset\launch.ps1'               = 'playset\launch.ps1'
    'playset\playset.env'              = 'playset\playset.env'
    'playset\playset-settings.ini'     = 'playset\playset-settings.ini'
    'playset\playset-bindings.ini'     = 'playset\playset-bindings.ini'
    'play.cmd'                         = 'playset\play.cmd'
    'play-series-s.cmd'                = 'playset\play-series-s.cmd'
    'configure.cmd'                    = 'playset\configure.cmd'
    'user.example.env'                 = 'playset\user.example.env'
    'README.md'                        = 'README.md'
    'LICENSE'                          = 'LICENSE'
    'VODKA-README.md'                  = 'docs\vodka-readme.md'
    'VODKA-CHANGELOG.md'               = 'CHANGELOG.md'
    'scripts\get-runtimes.ps1'         = 'scripts\get-runtimes.ps1'
    'licenses\Archivo-OFL.txt'         = 'crates\larp-overlay\assets\OFL.txt'
    'licenses\D3D12MA-LICENSE.txt'     = 'crates\larp-gpu\d3d12ma\LICENSE.txt'
    'licenses\D3D12MA-NOTICES.txt'     = 'crates\larp-gpu\d3d12ma\NOTICES.txt'
    'licenses\NIS-LICENSE.txt'         = 'crates\larp-gpu\src\nis\LICENSE.txt'
    'licenses\VI-Ultrawide-CREDITS.txt' = 'crates\larp-ultrawide\CREDITS.txt'
}
foreach ($name in $copies.Keys) { Copy-Item -LiteralPath (Join-Path $repo $copies[$name]) -Destination (Join-Path $top $name) }
$exeHash = (Get-FileHash -LiteralPath (Join-Path $top 'vodka.exe') -Algorithm SHA256).Hash
@(
    "Jord's Playset v$Version (on VODKA v$vodkaVersion)"
    "Source: github.com/larperjord/jord-playset at tag playset-v$Version"
    "Commit: $commit"
    "Build ID: $buildId"
    "vodka.exe SHA-256: $exeHash"
    "Replacement shaders: $($shaderFiles.Count) files"
) | Set-Content -Encoding ascii -LiteralPath (Join-Path $top 'PLAYSET-BUILD.txt')

$zip = Join-Path $out "jords-playset-v$Version-windows-amd.zip"
New-Zip $top $zip
# Check what was zipped: every staged file present, and the zipped vodka.exe is this build.
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    $staged = @(Get-ChildItem -LiteralPath $top -Recurse -File).Count
    if ($archive.Entries.Count -ne $staged) { throw "the zip has $($archive.Entries.Count) entries, $staged files were staged" }
    $entry = $archive.Entries | Where-Object FullName -EQ 'JordsPlayset/vodka.exe'
    if (-not $entry) { throw 'no JordsPlayset/vodka.exe in the zip' }
    $memory = New-Object IO.MemoryStream
    $stream = $entry.Open()
    try { $stream.CopyTo($memory) } finally { $stream.Dispose() }
    if ([Text.Encoding]::GetEncoding(28591).GetString($memory.ToArray()).IndexOf("VODKA-BUILD-ID:$buildId;") -lt 0) { throw 'the zipped vodka.exe is not this build' }
} finally { $archive.Dispose() }

$sums = Join-Path $out "SHA256SUMS-v$Version.txt"
@(
    "$((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash)  $(Split-Path -Leaf $zip)"
    "$exeHash  vodka.exe (inside the zip)"
) | Set-Content -Encoding ascii -LiteralPath $sums
Write-Host "zip: $zip ($($shaderFiles.Count) shader files, build $buildId)"
Get-Content -LiteralPath $sums
