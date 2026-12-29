#requires -Version 5.1
<#
.SYNOPSIS
Проверяет один файл *.nova.lua или папку виджетов без запуска рабочего стола NOVA.
.EXAMPLE
./tools/check-widgets.ps1 -Path widgets/examples -Exe nova-rs/target/release/nova.exe
.EXAMPLE
./check-widgets.ps1 -Path ".\Мои виджеты\матч.nova.lua"
#>
[CmdletBinding()]
param(
    [Parameter(Position=0)]
    [string]$Path,
    [string]$Exe = (Join-Path $env:LOCALAPPDATA 'Programs\NOVA\NOVA.exe')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$process = $null
$exitCode = 1
try {
    if (-not $PSBoundParameters.ContainsKey('Path')) {
        $Path = Join-Path $PSScriptRoot 'examples'
        if (-not (Test-Path -LiteralPath $Path -PathType Container)) {
            $Path = Join-Path $PSScriptRoot '..\widgets\examples'
        }
    }

    $target = Get-Item -LiteralPath $Path -Force
    if ($target.PSProvider.Name -ne 'FileSystem' -or
        (-not $target.PSIsContainer -and $target.Name -notlike '*.nova.lua')) {
        throw 'Для -Path укажите папку или файл *.nova.lua.'
    }
    $binary = Get-Item -LiteralPath $Exe -Force
    if ($binary.PSProvider.Name -ne 'FileSystem' -or $binary.PSIsContainer -or
        $binary.Name -ine 'NOVA.exe' -or $binary.VersionInfo.ProductName -cne 'NOVA') {
        throw 'Для -Exe укажите установленный NOVA.exe или собственную сборку NOVA.'
    }
    $info = $binary.VersionInfo
    if ($info.ProductMajorPart -lt 9 -or
        ($info.ProductMajorPart -eq 9 -and $info.ProductMinorPart -lt 2)) {
        throw 'Проверка виджетов доступна в NOVA 9.2 и новее.'
    }

    # A GUI executable can return control before its output is ready.
    # Use separate pipes and drain both asynchronously to avoid blocking.
    $start = [System.Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $binary.FullName
    $start.WorkingDirectory = $binary.DirectoryName
    $argument = $target.FullName
    if ($argument.EndsWith('\')) { $argument += '.' }
    $start.Arguments = '--check-widgets "' + $argument + '"'
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Hidden
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $start.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    $process = [System.Diagnostics.Process]::Start($start)
    $outTask = $process.StandardOutput.ReadToEndAsync()
    $errTask = $process.StandardError.ReadToEndAsync()
    if (-not $process.WaitForExit(60000)) {
        $process.Kill()
        throw 'Проверка виджетов не завершилась за 60 секунд.'
    }
    $report = $outTask.GetAwaiter().GetResult().TrimEnd()
    $errors = $errTask.GetAwaiter().GetResult().TrimEnd()
    if ($report) { Write-Output $report }
    if ($errors) { [Console]::Error.WriteLine($errors) }
    if ($process.ExitCode -ne 0) {
        if (-not $errors) { throw "NOVA завершила проверку с кодом $($process.ExitCode)." }
    } elseif ($report -notmatch '(?m)^NOVA_WIDGETS_OK ') {
        throw 'NOVA не подтвердила результат. Проверьте путь к сборке с поддержкой виджетов.'
    } else {
        $exitCode = 0
    }
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
} finally {
    if ($null -ne $process) { $process.Dispose() }
}
exit $exitCode
