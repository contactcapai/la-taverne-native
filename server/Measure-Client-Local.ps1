param([ValidateSet('idle','voice','music')][string]$Scenario='idle')
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$runtime=Join-Path $PSScriptRoot 'runtime'
$appFolder=Join-Path $runtime 'measured-app'
$profile=Join-Path $runtime ('perf-'+$Scenario)
New-Item -ItemType Directory -Force -Path $appFolder,$profile | Out-Null
$exe=Join-Path $appFolder 'la-taverne-native.exe'
Copy-Item -LiteralPath (Join-Path $root 'target/release/la-taverne-native.exe') -Destination $exe -Force
$settings=@{server='http://127.0.0.1:8791';auto_connect=($Scenario -ne 'idle');name=('Mesure native '+$Scenario);race='Orc';voice_mode='comic';intensity=0.7;denoise=$true;speech_gate=$true;master_volume=0.0;movement_enabled=$false;cheers_enabled=$false;entrance='none'}
@{settings=$settings}|ConvertTo-Json -Depth 5|Set-Content -LiteralPath (Join-Path $profile 'client.json') -Encoding utf8
$variables=@('TAVERNE_NATIVE_DATA','TAVERNE_NATIVE_DIAGNOSTIC_CODE','TAVERNE_NATIVE_DIAGNOSTIC_MUSIC','TAVERNE_NATIVE_DIAGNOSTIC_TRACK','TAVERNE_NATIVE_DIAGNOSTIC_DURATION','TAVERNE_NATIVE_RENDER_CHECK','TAVERNE_NATIVE_RENDER_SMALL')
$saved=@{}
foreach($name in $variables){$saved[$name]=[Environment]::GetEnvironmentVariable($name,'Process');Remove-Item -LiteralPath ('Env:'+$name) -ErrorAction SilentlyContinue}
$client=$null
try {
    $env:TAVERNE_NATIVE_DATA=$profile
    if($Scenario -ne 'idle'){$env:TAVERNE_NATIVE_DIAGNOSTIC_CODE=(Get-Content -LiteralPath (Join-Path $runtime 'local-secrets.json') -Raw|ConvertFrom-Json).code}
    if($Scenario -eq 'music'){$env:TAVERNE_NATIVE_DIAGNOSTIC_MUSIC='1';$env:TAVERNE_NATIVE_DIAGNOSTIC_TRACK='XhAhviQaxpQ';$env:TAVERNE_NATIVE_DIAGNOSTIC_DURATION='3601'}
    $client=Start-Process -FilePath $exe -WorkingDirectory $appFolder -WindowStyle Normal -PassThru -RedirectStandardOutput (Join-Path $runtime ('perf-'+$Scenario+'.stdout.log')) -RedirectStandardError (Join-Path $runtime ('perf-'+$Scenario+'.stderr.log'))
    $client.Id|Set-Content -LiteralPath (Join-Path $runtime 'measured-client.pid')
    Start-Sleep -Seconds $(if($Scenario -eq 'music'){20}else{8})
    & (Join-Path $root 'Mesurer.ps1') -ClientProcessId $client.Id -Scenario $Scenario -Seconds 20
} finally {
    foreach($name in $variables){if($null -eq $saved[$name]){Remove-Item -LiteralPath ('Env:'+$name) -ErrorAction SilentlyContinue}else{[Environment]::SetEnvironmentVariable($name,$saved[$name],'Process')}}
    if($client -and -not $client.HasExited){$current=Get-Process -Id $client.Id -ErrorAction SilentlyContinue;if($current -and $current.Path -eq $exe){Stop-Process -Id $client.Id}}
}
