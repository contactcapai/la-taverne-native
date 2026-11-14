param([string]$ExpectedName='',[ValidatePattern('^[a-zA-Z0-9_-]{0,40}$')][string]$Scenario='')
$ErrorActionPreference='Stop'
$runtime=Join-Path $PSScriptRoot 'runtime'
$secrets=Get-Content -LiteralPath (Join-Path $runtime 'local-secrets.json') -Raw|ConvertFrom-Json
function Encode-ProofBase64([byte[]]$Data){[Convert]::ToBase64String($Data).TrimEnd('=').Replace('+','-').Replace('/','_')}
function Get-ProofMediaToken([string]$Room){
    $now=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $head=Encode-ProofBase64 ([Text.Encoding]::UTF8.GetBytes('{"alg":"HS256","typ":"JWT"}'))
    $claims=@{iss='native-local-test';exp=$now+60;nbf=$now-5;video=@{roomAdmin=$true;room=$Room}}|ConvertTo-Json -Depth 4 -Compress
    $payload=Encode-ProofBase64 ([Text.Encoding]::UTF8.GetBytes($claims))
    $hmac=[Security.Cryptography.HMACSHA256]::new([Text.Encoding]::UTF8.GetBytes($secrets.secret))
    try{$signature=Encode-ProofBase64 ($hmac.ComputeHash([Text.Encoding]::UTF8.GetBytes($head+'.'+$payload)))}finally{$hmac.Dispose()}
    $head+'.'+$payload+'.'+$signature
}
$people=@()
foreach($room in @('native-taverne','native-donjon')){
    try{
        $token=Get-ProofMediaToken $room
        $data=Invoke-RestMethod -Uri 'http://127.0.0.1:17880/twirp/livekit.RoomService/ListParticipants' -Method Post -Headers @{Authorization='Bearer '+$token} -ContentType 'application/json' -Body (@{room=$room}|ConvertTo-Json) -TimeoutSec 5
        foreach($person in $data.participants){
            if($ExpectedName -and $person.name -ne $ExpectedName){continue}
            $tracks=@($person.tracks|ForEach-Object {@{name=$_.name;kind=$_.type;source=$_.source;muted=[bool]$_.muted;codec=$_.mimeType}})
            $people+=@{name=$person.name;identity=$person.identity;room=$room;state=$person.state;tracks=$tracks;microphone_publications=@($tracks|Where-Object {$_.source -in @('MICROPHONE',2)}).Count;music_publications=@($tracks|Where-Object {$_.source -in @('SCREEN_SHARE_AUDIO',4)}).Count}
        }
    }catch{if(!$_.Exception.Response -or [int]$_.Exception.Response.StatusCode -ne 404){throw}}
}
$proof=@{at=[DateTime]::UtcNow.ToString('o');scenario=$Scenario;media='http://127.0.0.1:17880';expected_name=$ExpectedName;participant_count=$people.Count;participants=$people;read_only=$true;created_additional_clients=$false}
$fileName=if($Scenario){'gui-media-proof-'+$Scenario+'.json'}else{'gui-media-proof.json'}
$proof|ConvertTo-Json -Depth 7|Set-Content -LiteralPath (Join-Path $runtime $fileName)
$proof|ConvertTo-Json -Depth 7|Write-Output
if($ExpectedName -and $people.Count -eq 0){throw 'Client attendu absent du serveur media local'}
