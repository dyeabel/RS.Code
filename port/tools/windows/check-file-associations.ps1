# CI (fork-windows-build.yml): every file type of the package in $Root is registered for the current user under the
# ProgID prefix $Id with its icon and command, or with -Gone nothing of $Id is left.
param([string]$Id, [string]$Root, [switch]$Gone)
$ErrorActionPreference = 'Stop'
$user = [Microsoft.Win32.Registry]::CurrentUser
function Read-Entry([string]$path, [string]$name) {
	$key = $user.OpenSubKey($path)
	if ($key) { $key.GetValue($name); $key.Close() }
}

$capabilities = Read-Entry 'Software\RegisteredApplications' $Id
if ($Gone) {
	$left = @($user.OpenSubKey('Software\Classes').GetSubKeyNames() | Where-Object { $_.StartsWith("$Id.") })
	$left += @($user.OpenSubKey('Software\Classes').GetSubKeyNames() | Where-Object { $_.StartsWith('.') -and @(try { $user.OpenSubKey("Software\Classes\$_\OpenWithProgids").GetValueNames() } catch {}) -like "$Id.*" })
	if ($left) { throw "$Id left $($left -join ', ')" }
	if ($capabilities -or $user.OpenSubKey("Software\$Id")) { throw "$Id left its Default apps entry" }
	"$Id is gone"
	return
}
if ($capabilities -ne "Software\$Id\Capabilities") { throw "$Id is not in Default apps: $capabilities" }
$icons = Join-Path $Root 'resources\app\resources\win32'
$types = Get-Content -Raw (Join-Path $icons 'file-associations.json') | ConvertFrom-Json
if ($types.Count -lt 142) { throw "only $($types.Count) file types" }
foreach ($type in $types) {
	$progId = "$Id.$($type.ext)"
	$icon = "$icons\$($type.icon).ico"
	if ((Read-Entry "Software\Classes\$progId\DefaultIcon") -ne "$icon,0" -or -not (Test-Path $icon)) { throw "$progId has no icon $icon" }
	if ((Read-Entry "Software\Classes\$progId\shell\open\command") -ne "`"$Root\rscode.exe`" `"%1`"") { throw "$progId opens something else" }
	if ($null -eq (Read-Entry "Software\Classes\.$($type.ext)\OpenWithProgids" $progId)) { throw "$progId is not in Open With" }
	if ((Read-Entry "$capabilities\FileAssociations" ".$($type.ext)") -ne $progId) { throw "$progId is not in Default apps" }
}
"$($types.Count) file types of $Id"
