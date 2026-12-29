param([Parameter(Mandatory=$true)][string]$Png, [int]$Pairs=6)
$Png=(Resolve-Path -LiteralPath $Png).Path
Set-Location -LiteralPath $PSScriptRoot
$ErrorActionPreference='Stop'
"pair,backend,stage,frame,private_ws,private_bytes,dxgi_local,dxgi_nonlocal" | Set-Content -LiteralPath samples.csv -Encoding ascii
"device checks" | Set-Content -LiteralPath devices.log
for ($n=1;$n -le $Pairs;$n++) {
    $order=if($n%2){'gl','d2d'}else{'d2d','gl'}
    foreach($backend in $order){
        $samples=& ./bench.exe $backend $Png 2>>devices.log
        if($LASTEXITCODE){throw "failed $backend pair $n"}
        $samples | ForEach-Object {"$n,$_"} | Add-Content -LiteralPath samples.csv -Encoding ascii
    }
}
function Get-Median($values) {
    $s=@($values | ForEach-Object {[double]$_ / 1MB} | Sort-Object)
    [Math]::Round(($s[[Math]::Floor(($s.Count-1)/2)]+$s[[Math]::Floor($s.Count/2)])/2,3)
}
$rows = Import-Csv -LiteralPath samples.csv
$stats = $rows | Group-Object backend,stage | ForEach-Object {
    [PSCustomObject]@{backend=$_.Group[0].backend;stage=$_.Group[0].stage;n=$_.Count;private_ws=Get-Median $_.Group.private_ws;private_bytes=Get-Median $_.Group.private_bytes;dxgi_local=Get-Median $_.Group.dxgi_local;dxgi_nonlocal=Get-Median $_.Group.dxgi_nonlocal}
}
$stats | Export-Csv -LiteralPath summary-mib.csv -Encoding ascii -NoTypeInformation
$stats | Format-Table
