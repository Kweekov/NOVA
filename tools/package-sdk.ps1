#requires -Version 5.1
# Package the public API, LuaLS metadata and examples only. Never copy a user profile.
[CmdletBinding()]
param([string]$OutFile)
if (!$OutFile) { $OutFile = Join-Path $PSScriptRoot '..\installer\build\NOVA-Mod-SDK.zip' }
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
$sdk = Join-Path $root 'widgets'
$dest = [IO.Path]::GetFullPath($OutFile)
[void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))
$files = [ordered]@{
    'check-widgets.ps1' = Join-Path $PSScriptRoot 'check-widgets.ps1'
    'docs/widget-kit.png' = Join-Path $root 'docs/widget-kit.png'
    'library.png' = Join-Path $root 'docs/widgets/library.png'
    'docs/preview.png' = Join-Path $root 'docs/widgets/preview.png'
}
foreach ($name in @('.luarc.json','library/nova.lua','AGENTS.md','CLAUDE.md','AUTHORING.md','FORMAT.md','starter/my-mod.nova.lua')) {
    $files[$name] = Join-Path $sdk $name
}
foreach ($item in (Get-ChildItem -LiteralPath (Join-Path $sdk 'examples') -File -Filter '*.nova.lua' | Sort-Object Name)) {
    $files['examples/' + $item.Name] = $item.FullName
}
$readme = [IO.File]::ReadAllText((Join-Path $root 'docs/widgets/README.md')).Replace('../../widgets/','').Replace('../widget-kit.png','docs/widget-kit.png').Replace('](preview.png)','](docs/preview.png)')
$archive = [IO.Compression.ZipFile]::Open($dest, 'Create')
try {
    foreach ($pair in $files.GetEnumerator()) {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $pair.Value, $pair.Key)
    }
    $writer = [IO.StreamWriter]::new($archive.CreateEntry('README.md').Open(), [Text.UTF8Encoding]::new($false))
    try { $writer.Write($readme) } finally { $writer.Dispose() }
} finally { $archive.Dispose() }
Get-Item -LiteralPath $dest
