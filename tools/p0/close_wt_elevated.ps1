$log = 'C:\flight-roguelike\validation\p0\route-a\close-elevated.log'
'[close-start] ' + (Get-Date).ToUniversalTime().ToString('o') | Set-Content -LiteralPath $log -Encoding UTF8
$games = @(Get-Process aces -ErrorAction SilentlyContinue)
foreach ($g in $games) { [void]$g.CloseMainWindow(); ('asked aces pid=' + $g.Id + ' to close') | Add-Content -LiteralPath $log -Encoding UTF8 }
Start-Sleep -Seconds 5
foreach ($g in @(Get-Process aces -ErrorAction SilentlyContinue)) { try { Stop-Process -Id $g.Id -Force -ErrorAction Stop; ('force-killed aces pid=' + $g.Id) | Add-Content -LiteralPath $log -Encoding UTF8 } catch { ('kill-failed pid=' + $g.Id + ': ' + $_.Exception.Message) | Add-Content -LiteralPath $log -Encoding UTF8 } }
foreach ($g in @(Get-Process NetworkGuard -ErrorAction SilentlyContinue)) { try { Stop-Process -Id $g.Id -Force -ErrorAction Stop; ('stopped NetworkGuard pid=' + $g.Id) | Add-Content -LiteralPath $log -Encoding UTF8 } catch { ('guard-kill-failed pid=' + $g.Id + ': ' + $_.Exception.Message) | Add-Content -LiteralPath $log -Encoding UTF8 } }
'[close-end] ' + (Get-Date).ToUniversalTime().ToString('o') | Add-Content -LiteralPath $log -Encoding UTF8
