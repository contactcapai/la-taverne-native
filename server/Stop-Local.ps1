$ErrorActionPreference='Stop'
$pidFile=Join-Path $PSScriptRoot 'runtime/processes.json'
if (!(Test-Path -LiteralPath $pidFile)) { Write-Host 'Aucune session locale enregistrée.'; return }
foreach ($entry in (Get-Content -LiteralPath $pidFile -Raw | ConvertFrom-Json)) {
    $process=Get-Process -Id $entry.id -ErrorAction SilentlyContinue
    if ($process -and $process.Path -eq $entry.path -and $process.ProcessName -in @('taverne-api','livekit-server')) { Stop-Process -Id $entry.id }
}
Write-Host 'Serveurs locaux arrêtés ; réservations et secrets de test conservés.'
