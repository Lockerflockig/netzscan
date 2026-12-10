# Trägt einen Ordner in den PATH des angemeldeten Benutzers ein (add) oder aus (remove).
# Liest und schreibt den Registry-Wert roh, damit Einträge wie %USERPROFILE%\bin erhalten bleiben.
param(
    [Parameter(Mandatory = $true)][ValidateSet('add', 'remove')][string]$Action,
    [Parameter(Mandatory = $true)][string]$Dir
)
$ErrorActionPreference = 'Stop'
$Dir = $Dir.TrimEnd('\')
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
try {
    $old = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $parts = @($old -split ';' | Where-Object { $_ -ne '' -and $_.TrimEnd('\') -ne $Dir })
    if ($Action -eq 'add') { $parts += $Dir }
    $new = $parts -join ';'
    if ($new -ne $old) {
        $key.SetValue('Path', $new, [Microsoft.Win32.RegistryValueKind]::ExpandString)
    }
} finally {
    $key.Close()
}
