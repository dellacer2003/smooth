[CmdletBinding()]
param([string]$HostPath = "$PSScriptRoot\..\target\release\smooth-audio-host.exe", [switch]$Remove)
$ErrorActionPreference = 'Stop'
$folder = Join-Path $env:LOCALAPPDATA 'Smooth'
$file = Join-Path $folder 'org.smooth.audio.json'
$channel = Join-Path $folder 'audio-channel'
$keys = @('Google\Chrome', 'Microsoft\Edge') | ForEach-Object { "HKCU:\Software\$_\NativeMessagingHosts\org.smooth.audio" }
if ($Remove) {
    foreach ($key in $keys) {
        if ((Test-Path -LiteralPath $key) -and (Get-Item -LiteralPath $key).GetValue('') -eq $file) {
            Remove-Item -LiteralPath $key
        }
    }
    foreach ($path in @($file,$channel)) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    return
}
$hostExe = Get-Item -LiteralPath $HostPath
if ($hostExe.Name -ne 'smooth-audio-host.exe') { throw 'Expected smooth-audio-host.exe' }
foreach ($key in $keys) {
    if ((Test-Path -LiteralPath $key) -and (Get-Item -LiteralPath $key).GetValue('') -ne $file) {
        throw "Another installation owns $key"
    }
}
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$utf8 = [System.Text.UTF8Encoding]::new($false)
if (!(Test-Path -LiteralPath $channel)) {
    [System.IO.File]::WriteAllText($channel,[guid]::NewGuid().ToString('N'),$utf8)
}
$manifest = @{
    name = 'org.smooth.audio'
    description = 'Smooth Audio'
    path = $hostExe.FullName
    type = 'stdio'
    allowed_origins = @('chrome-extension://ndohgencokihkgbkgkojbbhbpdbkflka/')
} | ConvertTo-Json
[System.IO.File]::WriteAllText($file,$manifest,$utf8)
foreach ($key in $keys) {
    New-Item -Path $key -Force | Out-Null
    Set-Item -LiteralPath $key -Value $file
}
