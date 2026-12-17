# Starts the PC Clean window against a fake PC, with WebView2's debug port open for cdp.mjs.
# Usage: launch.ps1 -Demo <demo folder> [-Exe <path to PCClean.exe>]
# The app's own scan and log go to <demo folder>-home, never to the real data folder.
param([Parameter(Mandatory)] [string]$Demo, [string]$Exe)
$pidFile = "$Demo-app.pid"
if (Test-Path $pidFile) {
  Get-Process -Id ([int](Get-Content $pidFile)) -ErrorAction SilentlyContinue | Stop-Process -Force
}
if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\PCClean.exe' }
$env:GIE_CLEAN_TEST_ENV = "$Demo\test-env.json"
$env:GIE_CLEAN_HOME = "$Demo-home"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9222'
$p = Start-Process -FilePath $Exe -PassThru
Set-Content $pidFile $p.Id
for ($i = 0; $i -lt 40; $i++) {
  try { Invoke-RestMethod http://127.0.0.1:9222/json/version -TimeoutSec 1 | Out-Null; break } catch { Start-Sleep -Milliseconds 250 }
}
"started pid $($p.Id) (stop it with: Stop-Process -Id $($p.Id))"
