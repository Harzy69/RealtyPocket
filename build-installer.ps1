# Build the Windows x64 setup from the already-tested portable dist.
# Obtain the official NSIS 3.13 ZIP and verify its published SHA-256 first:
# https://sourceforge.net/projects/nsis/files/NSIS%203/3.13/nsis-3.13.zip/download
# BA63DFFC4410EE89193E1CB5A41989991BD77C61068DA17E3156D136B7B0B3D8
# Extract to a local folder (no system install is necessary).
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)]
    [string]$NsisDir,
    [string]$DistDir = (Join-Path $PSScriptRoot 'dist'),
    [string]$OutputPath = (Join-Path $PSScriptRoot 'RealtyPocket-10.0.0-Setup-x64.exe'),
    [string]$ExpectedExeSha256
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$source = (Resolve-Path -LiteralPath $PSScriptRoot).Path
$dist = (Resolve-Path -LiteralPath $DistDir).Path
$nsis = (Resolve-Path -LiteralPath $NsisDir).Path
$output = [IO.Path]::GetFullPath($OutputPath)
if ([IO.Path]::GetExtension($output) -ne '.exe') { throw 'OutputPath must be an .exe file.' }

$toolHashes = [ordered]@{
    'Bin\makensis.exe' = '65343C225EC88393CC4453B0963CAF63F763F42F48CB55736D51893FF2E29D4A'
    'Stubs\zlib_solid-x86-unicode' = '5C376C4B417D81CB17FCB576471B64ABB49D6D99EF75699D4968D803EA5D5F4E'
    'Plugins\x86-unicode\System.dll' = 'AFE032F942E2ED0BF7494EC08BA813F5739FB522C640BDE81D30ECAF9F894432'
    'COPYING' = '388357C1215FF403C5EBDE3A5ECD273E68F8B79A579996775245D1EE65442ABA'
}
foreach ($relative in $toolHashes.Keys) {
    $path = Join-Path $nsis $relative
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $toolHashes[$relative]) {
        throw "NSIS 3.13 verification failed for $relative. Extract the official verified ZIP."
    }
}

# This manifest deliberately mirrors the explicit NSIS File/Delete list.
# Reject unexpected dist files instead of inadvertently packaging databases or
# missing a newly introduced runtime component.
$payload = @(
    'RealtyPocket.exe', 'WebView2Loader.dll', 'README.txt', 'GUIDE.md',
    'LICENSE', 'THIRD_PARTY_NOTICES.txt',
    'browser-extension\manifest.json', 'browser-extension\capture.js',
    'browser-extension\popup.html', 'browser-extension\popup.js',
    'browser-extension\test.js', 'font-license\LICENSE.txt',
    'font-license\SOURCE.md'
)
$actual = @(
    Get-ChildItem -LiteralPath $dist -Recurse -File | ForEach-Object {
        $_.FullName.Substring($dist.TrimEnd('\').Length + 1)
    }
)
$missing = @($payload | Where-Object { $_ -notin $actual })
$extra = @($actual | Where-Object { $_ -notin $payload })
if ($missing.Count -or $extra.Count) {
    throw "Unexpected portable dist manifest. Missing: $($missing -join ', '); extra: $($extra -join ', ')."
}

function Get-PeMachine([string]$Path) {
    $stream = [IO.File]::OpenRead($Path)
    try {
        $reader = [IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "Invalid PE image: $Path" }
        $stream.Position = 0x3c
        $stream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "Invalid PE signature: $Path" }
        return $reader.ReadUInt16()
    } finally { $stream.Dispose() }
}
$program = Join-Path $dist 'RealtyPocket.exe'
$loader = Join-Path $dist 'WebView2Loader.dll'
if ((Get-PeMachine $program) -ne 0x8664 -or (Get-PeMachine $loader) -ne 0x8664) {
    throw 'Both the application and WebView2 loader must be native x64 (AMD64).'
}
$programVersion = (Get-Item -LiteralPath $program).VersionInfo.ProductVersion
if ($programVersion -notmatch '^10\.0\.0(?:\.0)?$') {
    throw "Expected RealtyPocket 10.0.0, got $programVersion."
}
$programSha = (Get-FileHash -LiteralPath $program -Algorithm SHA256).Hash
if ($ExpectedExeSha256 -and $programSha -ne $ExpectedExeSha256.ToUpperInvariant()) {
    throw "Portable application SHA-256 mismatch; installer was not built."
}

$compiler = Join-Path $nsis 'Bin\makensis.exe'
$oldNsisDir = $env:NSISDIR
$tempOutput = Join-Path ([IO.Path]::GetDirectoryName($output)) (
    '.RealtyPocket-Setup-build-' + [Guid]::NewGuid().ToString('N') + '.exe'
)
try {
    $env:NSISDIR = $nsis
    $version = ((& $compiler /VERSION) | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $version -ne 'v3.13') {
        throw "Expected official NSIS compiler v3.13, got $version."
    }
    $outputDir = [IO.Path]::GetDirectoryName($output)
    if (!(Test-Path -LiteralPath $outputDir -PathType Container)) {
        New-Item -ItemType Directory -Path $outputDir -Force | Out-Null
    }
    $compilerArgs = @(
        '/V3', "/DRP_DIST=$dist", "/DRP_OUTPUT=$tempOutput", "/DRP_SOURCE=$source",
        '/DRP_VERSION=10.0.0', '/DRP_VERSION_NUM=10.0.0.0',
        (Join-Path $source 'installer\RealtyPocket.nsi')
    )
    & $compiler @compilerArgs
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $tempOutput -PathType Leaf)) {
        throw "NSIS build failed with exit code $LASTEXITCODE."
    }
    # Standard official NSIS wrapper is x86; its script enforces AMD64 Windows
    # and the payload validation above enforces native AMD64 application/loader.
    if ((Get-PeMachine $tempOutput) -ne 0x014c) {
        throw 'Unexpected installer wrapper architecture.'
    }
    Move-Item -LiteralPath $tempOutput -Destination $output -Force
    [pscustomobject]@{
        Installer = $output
        Bytes = (Get-Item -LiteralPath $output).Length
        Sha256 = (Get-FileHash -LiteralPath $output -Algorithm SHA256).Hash
        ApplicationSha256 = $programSha
        NSIS = $version
    }
} finally {
    $env:NSISDIR = $oldNsisDir
    # This is the single known temporary artifact generated by this invocation.
    if (Test-Path -LiteralPath $tempOutput -PathType Leaf) {
        Remove-Item -LiteralPath $tempOutput -Force
    }
}
