$ErrorActionPreference="Stop"
Set-Location -LiteralPath $PSScriptRoot
$vs=& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) {throw "Visual Studio C++ tools required"}
& "$vs\Common7\Tools\Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
cl.exe /O2 /W4 /EHsc /std:c++17 /nologo /MD dx-test.cpp user32.lib ole32.lib *> dx-test.log
$rc=$LASTEXITCODE
Get-Content -LiteralPath dx-test.log -Tail 16
exit $rc
