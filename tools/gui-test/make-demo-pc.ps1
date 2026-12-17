# Builds a fake PC for testing the PC Clean window. Only touches the folder given.
# Usage: make-demo-pc.ps1 -Root <empty or old demo folder>
param([Parameter(Mandatory)] [string]$Root)
$ErrorActionPreference = 'Stop'
if (Test-Path $Root) { Remove-Item -Recurse -Force $Root }
$MB = 1MB
function F([string]$rel, [long]$bytes) {
  $p = Join-Path $Root $rel
  New-Item -ItemType Directory -Force (Split-Path $p) | Out-Null
  $fs = [IO.File]::Create($p); $fs.SetLength($bytes); $fs.Close()
}
$C = 'C'; $D = 'D'
$prof = "$C\Users\tester"; $local = "$prof\AppData\Local"; $pd = "$C\ProgramData"

F "$prof\Downloads\Programs\SilverPalace_1.2.8_2345.exe" (118 * $MB)
F "$prof\Downloads\Programs\DiscordSetup.exe" (42 * $MB)
F "$prof\Downloads\notes.txt" 120
F "$pd\NVIDIA Corporation\NVIDIA App\UpdateFramework\ota-artifacts\grd\621.47-notebook.exe" (310 * $MB)
F "$local\Temp\tmp1.tmp" (12 * $MB)
F "$local\Temp\cache\a.bin" (9 * $MB)
F "$local\Temp\in-use.log" (3 * $MB)
F "$pd\AntiCheatExpert\CrashDumps\1\dump.df.z" (2 * $MB)
F "$pd\NVIDIA Corporation\CrashDumps\nvc.dmp" (3 * $MB)
F "$local\plexo-updater\pending\update.exe" (61 * $MB)
F "$local\bifrost-updater\installer.exe" (27 * $MB)
F "$prof\AppData\Roaming\Plexo\cache.db" (7 * $MB)
F "$prof\AppData\LocalLow\StudioBside\Game\save\slot1.dat" (5 * $MB)
F "$local\Discord\app.dat" (20 * $MB)
F "$local\Microsoft\Windows\Explorer\thumbcache_32.db" (7 * $MB)

# Steam with an uninstalled game's leftover folder.
$steam = Join-Path $Root "$C\Steam"
$vdf = "`"libraryfolders`"`n{`n`t`"0`"`n`t{`n`t`t`"path`"`t`t`"$($steam.Replace('\','\\'))`"`n`t}`n}`n"
New-Item -ItemType Directory -Force "$steam\steamapps" | Out-Null
[IO.File]::WriteAllText("$steam\steamapps\libraryfolders.vdf", $vdf)
F "$C\Steam\steamapps\common\Old Game\data.pak" (150 * $MB)
F "$C\Steam\steamapps\common\Old Game\Saved\SaveGames\slot1.sav" 4096

# Everything except the fake Temp last changed 40 days ago, so it doesn't look in use.
# (Match the fake profile's Temp only: the demo itself may live inside the real Temp.)
$old = (Get-Date).AddDays(-40)
Get-ChildItem -Recurse -Force $Root | Where-Object { $_.FullName -notlike "*\tester\AppData\Local\Temp*" } |
  ForEach-Object { $_.CreationTime = $old; $_.LastWriteTime = $old }

$r = (Resolve-Path $Root).Path
$env = [ordered]@{
  user_profile = "$r\$prof"; downloads = "$r\$prof\Downloads"; local_appdata = "$r\$local"
  roaming_appdata = "$r\$prof\AppData\Roaming"; local_low = "$r\$prof\AppData\LocalLow"
  program_data = "$r\$pd"; temp = "$r\$local\Temp"; windir = "$r\$C\Windows"
  protected = @("$r\$C\Windows"); steam_path = "$r\$C\Steam"; fixed_drives = @("$r\$C", "$r\$D")
  installed_apps = @(
    @{ name = 'Silver Palace'; publisher = 'Azure Promilia'; location = '' },
    @{ name = 'Discord'; publisher = 'Discord Inc.'; location = '' }
  )
}
New-Item -ItemType Directory -Force "$r\$C\Windows", "$r\$D" | Out-Null
# No BOM: the app's JSON reader rejects it.
[IO.File]::WriteAllText("$r\test-env.json", ($env | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))
Write-Output "demo PC ready at $r"
