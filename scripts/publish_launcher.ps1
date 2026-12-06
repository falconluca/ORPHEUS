[CmdletBinding()]
param(
    [string]$Dotnet = 'dotnet',
    [string]$OutputDirectory = 'target/launcher-publish',
    [switch]$NoRestore
)

$ErrorActionPreference = 'Stop'
$workspace = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$output = if ([System.IO.Path]::IsPathRooted($OutputDirectory)) {
    [System.IO.Path]::GetFullPath($OutputDirectory)
} else {
    [System.IO.Path]::GetFullPath((Join-Path $workspace $OutputDirectory))
}
if (-not $output.StartsWith($workspace + [System.IO.Path]::DirectorySeparatorChar,
        [System.StringComparison]::OrdinalIgnoreCase)) {
    throw 'Publish output must be a directory inside the workspace.'
}
$dotnetExe = (Get-Command $Dotnet -CommandType Application -ErrorAction Stop).Source
$dotnetRoot = Split-Path -Parent $dotnetExe
$version = & $dotnetExe --version
if ($LASTEXITCODE -ne 0 -or $version -notmatch '^10\.') {
    throw 'The launcher requires the .NET 10 SDK.'
}
$notices = @('LICENSE.txt', 'ThirdPartyNotices.txt')
foreach ($name in $notices) {
    if (-not (Test-Path -LiteralPath (Join-Path $dotnetRoot $name) -PathType Leaf)) {
        throw "The .NET SDK distribution notice is missing: $name"
    }
}
$publishArgs = @('publish', (Join-Path $workspace 'launcher/Orpheus.Launcher.csproj'),
    '-c', 'Release', '-r', 'win-x64', '--self-contained', 'true',
    '-p:PublishSingleFile=true', '-p:IncludeNativeLibrariesForSelfExtract=true',
    '-p:EnableCompressionInSingleFile=true', '-p:DebugType=none', '-o', $output)
if ($NoRestore) { $publishArgs += '--no-restore' }
& $dotnetExe @publishArgs
if ($LASTEXITCODE -ne 0) { throw 'Launcher publication failed.' }

foreach ($name in @('LICENSE', 'CREDITS.md')) {
    $source = Join-Path $workspace $name
    $target = Join-Path $output $name
    if (-not (Test-Path -LiteralPath $target -PathType Leaf) -or
        (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $target).Hash) {
        throw "Project notice was not preserved in the published package: $name"
    }
}
$noticeDirectory = Join-Path $output 'licenses/dotnet'
New-Item -ItemType Directory -Path $noticeDirectory -Force | Out-Null
foreach ($name in $notices) {
    $source = Join-Path $dotnetRoot $name
    $target = Join-Path $noticeDirectory $name
    Copy-Item -LiteralPath $source -Destination $target -Force
    if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $target).Hash) {
        throw "The .NET notice copy differs from its source: $name"
    }
}
Write-Output "Published ORPHEUS Launcher.exe with project and .NET notices: $output"
