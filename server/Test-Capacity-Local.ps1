$ErrorActionPreference='Stop'
$runtime=Join-Path $PSScriptRoot 'runtime'
$secrets=Get-Content -LiteralPath (Join-Path $runtime 'local-secrets.json') -Raw|ConvertFrom-Json
$apiExecutable=Join-Path (Split-Path $PSScriptRoot -Parent) 'target/release/taverne-api.exe'
$report=@{at=[DateTime]::UtcNow.ToString('o');api='http://127.0.0.1:8792';ok=$false;real_voice_sessions=0}
function Encode-UrlBase64([byte[]]$Data){[Convert]::ToBase64String($Data).TrimEnd('=').Replace('+','-').Replace('/','_')}
function Get-LocalMediaToken([string]$Room){
    $now=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $head=Encode-UrlBase64 ([Text.Encoding]::UTF8.GetBytes('{"alg":"HS256","typ":"JWT"}'))
    $claims=@{iss='native-local-test';exp=$now+60;nbf=$now-5;video=@{roomList=$true;roomAdmin=$true;room=$Room}}|ConvertTo-Json -Depth 4 -Compress
    $body=Encode-UrlBase64 ([Text.Encoding]::UTF8.GetBytes($claims))
    $signer=[Security.Cryptography.HMACSHA256]::new([Text.Encoding]::UTF8.GetBytes($secrets.secret))
    try {$signature=Encode-UrlBase64 ($signer.ComputeHash([Text.Encoding]::UTF8.GetBytes($head+'.'+$body)))}finally{$signer.Dispose()}
    $head+'.'+$body+'.'+$signature
}
# Separate reservation state shares the media. Its reconciliation must never
# run while another API's real participants are connected to the same rooms.
foreach($room in @('native-taverne','native-donjon')){
    try {
        $token=Get-LocalMediaToken $room
        $people=Invoke-RestMethod -Uri 'http://127.0.0.1:17880/twirp/livekit.RoomService/ListParticipants' -Method Post -Headers @{Authorization='Bearer '+$token} -ContentType 'application/json' -Body (@{room=$room}|ConvertTo-Json) -TimeoutSec 5
        if ($people.participants.Count -gt 0){throw 'Des clients vocaux sont connectes ; essai admission reporte pour ne pas interrompre leur session.'}
    }catch{
        if (!$_.Exception.Response -or [int]$_.Exception.Response.StatusCode -ne 404){throw}
    }
}
$names=@('LIVEKIT_API_KEY','LIVEKIT_API_SECRET','LIVEKIT_INTERNAL_URL','LIVEKIT_PUBLIC_URL','TAVERNE_GROUP_CODE','TAVERNE_API_BIND','TAVERNE_STATE_FILE')
$previous=@{};foreach($name in $names){$previous[$name]=[Environment]::GetEnvironmentVariable($name,'Process')}
$apiProcess=$null
try {
    $env:LIVEKIT_API_KEY='native-local-test';$env:LIVEKIT_API_SECRET=$secrets.secret
    $env:LIVEKIT_INTERNAL_URL='http://127.0.0.1:17880';$env:LIVEKIT_PUBLIC_URL='ws://127.0.0.1:17880'
    $env:TAVERNE_GROUP_CODE=$secrets.code;$env:TAVERNE_API_BIND='127.0.0.1:8792'
    $env:TAVERNE_STATE_FILE=Join-Path $runtime ('capacity-test-'+[Guid]::NewGuid().ToString('N')+'.json')
    $apiProcess=Start-Process -FilePath $apiExecutable -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $runtime 'capacity-api.stdout.log') -RedirectStandardError (Join-Path $runtime 'capacity-api.stderr.log')
    $ready=$false
    for($i=0;$i -lt 30;$i++){
        try {$health=Invoke-RestMethod -Uri 'http://127.0.0.1:8792/ready' -TimeoutSec 2;if($health.ok){$ready=$true;break}}catch{}
        if($apiProcess.HasExited){throw 'API de capacite arretee avant readiness'}
        Start-Sleep -Milliseconds 100
    }
    if(!$ready){throw 'API de capacite indisponible'}
    $statuses=@()
    for($i=0;$i -lt 10;$i++){
        $room=if($i%2 -eq 0){'taverne'}else{'donjon'}
        $body=@{code=$secrets.code;room=$room;name=('Admission '+$i);race='Orc';className='Guerrier';mode='normal'}|ConvertTo-Json
        $response=Invoke-WebRequest -Uri 'http://127.0.0.1:8792/v1/join' -Method Post -ContentType 'application/json' -Body $body -TimeoutSec 10
        $admission=$response.Content|ConvertFrom-Json
        if([int]$response.StatusCode -ne 200 -or !$admission.token -or $admission.room -ne $room){throw 'Reservation valide refusee'}
        $statuses += [int]$response.StatusCode
    }
    $refused=$false
    try {
        $body=@{code=$secrets.code;room='donjon';name='Onzieme';mode='normal'}|ConvertTo-Json
        $null=Invoke-WebRequest -Uri 'http://127.0.0.1:8792/v1/join' -Method Post -ContentType 'application/json' -Body $body -TimeoutSec 10
    }catch{
        if($_.Exception.Response -and [int]$_.Exception.Response.StatusCode -eq 409){$failure=$_.ErrorDetails.Message|ConvertFrom-Json;$refused=$failure.error -eq 'GROUP_FULL'}else{throw}
    }
    if(!$refused){throw 'La onzieme reservation est acceptee'}
    $report.accepted_statuses=$statuses;$report.rooms=@{taverne=5;donjon=5};$report.eleventh_status=409;$report.eleventh_code='GROUP_FULL';$report.ok=$true
}catch{$report.error=$_.Exception.Message;throw}
finally{
    if($apiProcess -and !$apiProcess.HasExited){$apiProcess.Kill();$apiProcess.WaitForExit(5000)|Out-Null}
    foreach($name in $names){[Environment]::SetEnvironmentVariable($name,$previous[$name],'Process')}
    $report|ConvertTo-Json -Depth 4|Set-Content -LiteralPath (Join-Path $runtime 'capacity-smoke-report.json')
    $report|ConvertTo-Json -Depth 4|Write-Output
}
