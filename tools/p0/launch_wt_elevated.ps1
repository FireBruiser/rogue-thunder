$ErrorActionPreference = 'Continue'
$log = 'C:\flight-roguelike\validation\p0\route-a\launch-elevated.console.log'
('[wrapper-start] ' + (Get-Date).ToUniversalTime().ToString('o')) | Set-Content -LiteralPath $log -Encoding UTF8
& 'D:\WarThunderOffline\0.9.5+\tools\Start-IsolatedProbe.ps1' -Independent -DataDir 'D:\WarThunderOffline\0.9.5+\work\fullunlock-test' *>> $log
('[wrapper-exit] code=' + $LASTEXITCODE + ' ' + (Get-Date).ToUniversalTime().ToString('o')) | Add-Content -LiteralPath $log -Encoding UTF8
