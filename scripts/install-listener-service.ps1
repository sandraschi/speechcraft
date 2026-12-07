<#
.SYNOPSIS
    Installs the always-on SpeechCraft listener as a Windows service under nssm.

.DESCRIPTION
    Runs `speechcraft-mcp listen` permanently: wake phrase -> command -> local speech to text ->
    fleet voice bus (fleet-agent) -> spoken reply. Emergency phrases need no wake phrase.
    Logs JSON lines to <LogDir>\listener.out.log (rotated by nssm at 10 MB).

    Needs an elevated PowerShell and nssm on PATH. Run once; run again to update the settings.

    Microphone and the service account: a service under LocalSystem runs in session 0 and on some
    machines cannot open the microphone (Windows microphone privacy, per-user audio devices). If the
    log shows an audio error, rerun with -User and enter the account password at the prompt; the
    password goes to nssm and is not stored by this script.

.PARAMETER Exe
    speechcraft-mcp.exe to run. Default: the installed CLI found on PATH.
.PARAMETER Config
    Optional ListenConfig JSON (see `speechcraft-mcp listen --print-config`).
.PARAMETER User
    Run as this account (".\name" or "DOMAIN\name") instead of LocalSystem.
.PARAMETER Remove
    Stop and remove the service.
#>
param(
    [string]$Name = 'speechcraft-listener',
    [string]$Exe,
    [string]$Config,
    [string]$User,
    [string]$LogDir = (Join-Path $env:ProgramData 'speechcraft\logs'),
    [switch]$Remove
)

$ErrorActionPreference = 'Stop'
$nssm = (Get-Command nssm -ErrorAction SilentlyContinue).Source
if (-not $nssm) { throw 'nssm not found on PATH (winget install nssm)' }

if ($Remove) {
    & $nssm stop $Name confirm 2>$null | Out-Null
    & $nssm remove $Name confirm
    return
}

if (-not $Exe) { $Exe = (Get-Command speechcraft-mcp -ErrorAction SilentlyContinue).Source }
if (-not $Exe -or -not (Test-Path $Exe)) { throw 'speechcraft-mcp.exe not found; pass -Exe' }

# The service account has its own LOCALAPPDATA, so point it at the user's models explicitly.
$models = if ($env:SPEECHCRAFT_MODELS) { $env:SPEECHCRAFT_MODELS } else { Join-Path $env:LOCALAPPDATA 'speechcraft\models' }
if (-not (Test-Path (Join-Path $models 'silero_vad.onnx'))) { throw "models missing in $models; run scripts\fetch-models.ps1 first" }

New-Item -ItemType Directory -Force -Path $LogDir | Out-Null
$params = 'listen'
if ($Config) { $params += " --config `"$((Resolve-Path $Config).Path)`"" }

if (-not (Get-Service $Name -ErrorAction SilentlyContinue)) {
    & $nssm install $Name $Exe | Out-Null
}
& $nssm set $Name AppParameters $params | Out-Null
& $nssm set $Name AppDirectory (Split-Path $Exe) | Out-Null
& $nssm set $Name AppEnvironmentExtra "SPEECHCRAFT_MODELS=$models" | Out-Null
& $nssm set $Name DisplayName 'SpeechCraft listener (wake word to fleet voice bus)' | Out-Null
& $nssm set $Name Start SERVICE_AUTO_START | Out-Null
& $nssm set $Name AppStdout (Join-Path $LogDir 'listener.out.log') | Out-Null
& $nssm set $Name AppStderr (Join-Path $LogDir 'listener.err.log') | Out-Null
& $nssm set $Name AppRotateFiles 1 | Out-Null
& $nssm set $Name AppRotateBytes 10485760 | Out-Null
& $nssm set $Name AppStopMethodSkip 6 | Out-Null
& $nssm set $Name AppStopMethodConsole 3000 | Out-Null
& $nssm set $Name AppExit Default Restart | Out-Null
& $nssm set $Name AppRestartDelay 5000 | Out-Null
if ($User) {
    $cred = Get-Credential -UserName $User -Message "Account for the $Name service"
    & $nssm set $Name ObjectName $cred.UserName $cred.GetNetworkCredential().Password | Out-Null
}

& $nssm restart $Name
Start-Sleep -Seconds 5
Get-Service $Name | Format-Table Name, Status, StartType
Write-Host "Log: $(Join-Path $LogDir 'listener.out.log')"
