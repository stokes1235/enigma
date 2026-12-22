param([string]$GameDir = '', [string]$OutputDir = '')
$ErrorActionPreference = 'Stop'

if (-not $GameDir) { $GameDir = $PSScriptRoot }
if (-not (Test-Path -LiteralPath (Join-Path $GameDir 'reverse1999_Data') -PathType Container)) {
    $GameDir = (Read-Host 'Paste the game folder containing reverse1999.exe').Trim('"')
}
$GameDir = (Resolve-Path -LiteralPath $GameDir).Path
$streaming = Join-Path $GameDir 'reverse1999_Data/StreamingAssets'
if (-not (Test-Path -LiteralPath $streaming -PathType Container)) {
    throw 'The game StreamingAssets directory was not found.'
}
if (-not $OutputDir) { $OutputDir = $PSScriptRoot }
[void][IO.Directory]::CreateDirectory($OutputDir)
$OutputDir = (Resolve-Path -LiteralPath $OutputDir).Path
$stamp = [DateTime]::Now.ToString('yyyyMMdd-HHmmss') + '-' + [Guid]::NewGuid().ToString('N').Substring(0, 6)
$work = Join-Path $OutputDir ('client-data-4.0-' + $stamp)
[void][IO.Directory]::CreateDirectory($work)
$inventory = [Collections.Generic.List[object]]::new()
$missing = [Collections.Generic.List[string]]::new()
$utf8 = [Text.UTF8Encoding]::new($false)

function Copy-ResourceFile([string]$Source, [string]$Relative) {
    $destination = Join-Path $work $Relative
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($destination))
    Copy-Item -LiteralPath $Source -Destination $destination
    $file = Get-Item -LiteralPath $Source
    $inventory.Add([pscustomobject]@{
        file = $Relative.Replace('\', '/')
        bytes = $file.Length
        modifiedUtc = $file.LastWriteTimeUtc.ToString('o')
    })
}

# Preserve both the installed and updated resources. They must not overwrite each other.
$resourceDirs = @(
    'reverse1999_Data/StreamingAssets/Windows/configs',
    'reverse1999_Data/StreamingAssets/PersistentRoot/configs',
    'reverse1999_Data/StreamingAssets/Windows/luabytes',
    'reverse1999_Data/StreamingAssets/PersistentRoot/luabytes'
)
foreach ($relative in $resourceDirs) {
    $source = Join-Path $GameDir $relative
    if (-not (Test-Path -LiteralPath $source -PathType Container)) {
        $missing.Add($relative)
        continue
    }
    Write-Host ('Collecting ' + $relative)
    foreach ($file in Get-ChildItem -LiteralPath $source -Recurse -File -Force) {
        # Collect resource files, excluding user-created archives such as configs.rar.
        if ($file.Extension -notin @('.dat', '.json', '.bytes', '.lua', '.luao', '.proto', '.pb')) { continue }
        $child = $file.FullName.Substring($source.Length).TrimStart([char[]]'\/')
        Copy-ResourceFile $file.FullName (Join-Path $relative $child)
    }
}

# These small manifests help identify a changed Lua resource layout.
foreach ($relative in @(
    'reverse1999_version.ini',
    'reverse1999_Data/StreamingAssets/PersistentRoot/localhash'
)) {
    $source = Join-Path $GameDir $relative
    if (Test-Path -LiteralPath $source -PathType Leaf) { Copy-ResourceFile $source $relative }
}

$report = [ordered]@{
    purpose = 'Client resources for the 4.0 server update; source files are only read'
    inputs = @($inventory)
    missingDirectories = @($missing)
}
[IO.File]::WriteAllText((Join-Path $work 'inventory.json'), ($report | ConvertTo-Json -Depth 5), $utf8)
if (-not $inventory.Count) { throw ('No resources were found. Report: ' + $work) }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = $work + '.zip'
[IO.Compression.ZipFile]::CreateFromDirectory($work, $zip)
Write-Host ('Created: ' + $zip)
if (-not ($inventory | Where-Object { $_.file -match '/luabytes/' })) {
    Write-Host 'No Lua bundles found in the known locations. Send the ZIP anyway; it includes the resource inventory.'
}
