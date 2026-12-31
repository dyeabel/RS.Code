# RS.Code (the fork): what the installer (code.iss) registers, for the portable copy this script lies in and the current
# user, only when run by hand: `bin` on PATH, and Open With, Default apps and an icon for each file type. The names are
# the portable copy's own, so an installed RS.Code keeps its entries. Run by rscode-register.cmd [/remove].
param([switch]$Remove)
$ErrorActionPreference = 'Stop'

$id = 'RS.Code.Portable'
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root 'rscode.exe'
$icons = Join-Path $root 'resources\app\resources\win32'
$user = [Microsoft.Win32.Registry]::CurrentUser
if ($PSScriptRoot.Contains(';')) { throw "PATH cannot hold a folder with a semicolon: $PSScriptRoot" }

function Set-Entry([string]$path, [string]$name, [string]$value) {
	$key = $user.CreateSubKey($path)
	$key.SetValue($name, $value)
	$key.Close()
}

# Deletes the value, then the key when that left it empty.
function Remove-Entry([string]$path, [string]$name) {
	$key = $user.OpenSubKey($path, $true)
	if (-not $key) { return }
	if ($name) { $key.DeleteValue($name, $false) }
	$empty = $key.ValueCount -eq 0 -and $key.SubKeyCount -eq 0
	$key.Close()
	if ($empty) { $user.DeleteSubKey($path) }
}

function Set-UserPath([string[]]$drop, [string]$add) {
	$key = $user.CreateSubKey('Environment')
	# Unexpanded and of the same kind: %USERPROFILE% in another entry stays as it is.
	$old = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
	$kind = if ($key.GetValueNames() -contains 'Path') { $key.GetValueKind('Path') } else { 'ExpandString' }
	$new = @($old.Split(';') | Where-Object { $_ -notin $drop }) -join ';'
	if ($add) { $new = if ($new.TrimEnd(';')) { $new.TrimEnd(';') + ';' + $add } else { $add } }
	if ($new -cne $old) { $key.SetValue('Path', $new, $kind) }
	$key.Close()
}

# An earlier registration goes first, also of a folder moved since or of a version with other file types.
$previous = $user.OpenSubKey("Software\$id")
$registered = if ($previous) { [string]$previous.GetValue('Bin'); $previous.Close() }
Set-UserPath @(@($PSScriptRoot, $registered) | Where-Object { $_ }) $(if (-not $Remove) { $PSScriptRoot })
$classes = $user.CreateSubKey('Software\Classes')
$progIds = @($classes.GetSubKeyNames() | Where-Object { $_.StartsWith("$id.") })
$classes.Close()
foreach ($progId in $progIds) {
	$extension = $progId.Substring($id.Length)
	$user.DeleteSubKeyTree("Software\Classes\$progId")
	Remove-Entry "Software\Classes\$extension\OpenWithProgids" $progId
	Remove-Entry "Software\Classes\$extension"
}
Remove-Entry 'Software\RegisteredApplications' $id
$user.DeleteSubKeyTree("Software\$id", $false)

if (-not $Remove) {
	Set-Entry "Software\$id" 'Bin' $PSScriptRoot
	Set-Entry "Software\$id\Capabilities" 'ApplicationName' 'RS.Code Portable'
	Set-Entry "Software\$id\Capabilities" 'ApplicationDescription' 'RS.Code Portable'
	Set-Entry 'Software\RegisteredApplications' $id "Software\$id\Capabilities"
	$types = Get-Content -Raw -Encoding UTF8 (Join-Path $icons 'file-associations.json') | ConvertFrom-Json
	foreach ($type in $types) {
		$progId = "$id.$($type.ext)"
		Set-Entry "Software\Classes\$progId" '' "$($type.label) Source File"
		if ($type.alwaysShowExt) { Set-Entry "Software\Classes\$progId" 'AlwaysShowExt' '' }
		Set-Entry "Software\Classes\$progId\DefaultIcon" '' "$icons\$($type.icon).ico,0"
		Set-Entry "Software\Classes\$progId\shell\open" 'Icon' "`"$exe`""
		Set-Entry "Software\Classes\$progId\shell\open\command" '' "`"$exe`" `"%1`""
		Set-Entry "Software\Classes\.$($type.ext)\OpenWithProgids" $progId ''
		Set-Entry "Software\$id\Capabilities\FileAssociations" ".$($type.ext)" $progId
	}
}

# Deleting a variable that does not exist only broadcasts WM_SETTINGCHANGE, so new terminals read the new PATH.
[Environment]::SetEnvironmentVariable('RSCODE_REGISTER', $null, 'User')
$shell = Add-Type -Namespace RSCode -Name Shell -PassThru -MemberDefinition '[System.Runtime.InteropServices.DllImport("shell32.dll")] public static extern void SHChangeNotify(int eventId, uint flags, System.IntPtr item1, System.IntPtr item2);'
$shell::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero) # SHCNE_ASSOCCHANGED

if ($Remove) {
	'RS.Code is off PATH and its file types are unregistered.'
} else {
	'RS.Code is on PATH (open a new terminal) and in Open With for its file types.'
	'Its icons show on the types you make it the default app for: Settings > Apps > Default apps > RS.Code Portable.'
	'Run this again after moving the folder, and with /remove before deleting it.'
}
