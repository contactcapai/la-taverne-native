param([string]$Query='one hour rain ambience')
$ErrorActionPreference='Stop'
$runtime=Join-Path $PSScriptRoot 'runtime'
$secrets=Get-Content -LiteralPath (Join-Path $runtime 'local-secrets.json') -Raw|ConvertFrom-Json
$report=@{at=[DateTime]::UtcNow.ToString('o');api='http://127.0.0.1:8791';ok=$false}
$http=[Net.Http.HttpClient]::new();$http.Timeout=[TimeSpan]::FromSeconds(45)
$heldResponse=$null
function Open-PcmResponse([string]$Id,[long]$Position) {
    $request=[Net.Http.HttpRequestMessage]::new([Net.Http.HttpMethod]::Post,'http://127.0.0.1:8791/v1/music/stream')
    $json=@{code=$secrets.code;id=$Id;positionMs=$Position}|ConvertTo-Json
    $request.Content=[Net.Http.StringContent]::new($json,[Text.Encoding]::UTF8,'application/json')
    try {$http.SendAsync($request,[Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()}finally{$request.Dispose()}
}
try {
    $body=@{code=$secrets.code;query=$Query}|ConvertTo-Json
    $search=Invoke-RestMethod -Uri 'http://127.0.0.1:8791/v1/music/search' -Method Post -ContentType 'application/json' -Body $body -TimeoutSec 50
    $song=$search.songs|Where-Object {$_.duration -gt 1800}|Select-Object -First 1
    if (!$song) {throw 'Aucun titre long trouve pour cet essai'}
    $report.song=@{id=$song.id;title=$song.title;duration_seconds=$song.duration}
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $response=Open-PcmResponse $song.id 1000
    try {
        if (!$response.IsSuccessStatusCode) {throw ('Flux refuse : '+[int]$response.StatusCode)}
        $format=($response.Headers.GetValues('X-Taverne-Audio-Format')|Select-Object -First 1)
        if ($format -ne 'pcm_s16le_48000_2') {throw 'Format de flux invalide'}
        $report.headers_seconds=[Math]::Round($timer.Elapsed.TotalSeconds,3)
        $report.format=$format
        $stream=$response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
        try {
            $received=0L;$buffer=New-Object byte[] 16384
            while ($received -lt 384000) {
                $cancel=[Threading.CancellationTokenSource]::new(20000)
                try {$count=$stream.ReadAsync($buffer,0,[int][Math]::Min($buffer.Length,384000-$received),$cancel.Token).GetAwaiter().GetResult()}finally{$cancel.Dispose()}
                if ($count -le 0) {throw 'Flux termine avant deux secondes de PCM'}
                $received+=$count
            }
            $report.pcm_bytes_read=$received
            $report.sample_seconds_read=[Math]::Round($received/192000.,3)
            # Occupy the other room's decoder slot while this response stays open.
            $heldResponse=Open-PcmResponse $song.id 0
            if (!$heldResponse.IsSuccessStatusCode) {throw ('Second room stream refused: '+[int]$heldResponse.StatusCode)}
            $report.two_rooms_stream_concurrently=$true
        }finally{$stream.Dispose()}
    }finally{$response.Dispose()}
    Start-Sleep -Milliseconds 500
    # The other slot stays occupied. A third accepted request therefore proves
    # cancellation released this decoder's permit after its process job cleanup.
    $probe=$null
    for ($i=0;$i -lt 6;$i++) {
        $probe=Open-PcmResponse $song.id 0
        if ([int]$probe.StatusCode -ne 429) {break}
        $probe.Dispose();$probe=$null;Start-Sleep -Milliseconds 500
    }
    if (!$probe) {throw 'Le decodeur reste occupe apres annulation'}
    try {if (!$probe.IsSuccessStatusCode) {throw ('Deuxieme flux refuse : '+[int]$probe.StatusCode)}}finally{$probe.Dispose()}
    $report.cancellation_released_decoder=$true
    $report.elapsed_seconds=[Math]::Round($timer.Elapsed.TotalSeconds,3)
    $report.ok=$true
} catch {$report.error=$_.Exception.Message;throw}
finally {if($heldResponse){$heldResponse.Dispose()};$http.Dispose();$report|ConvertTo-Json -Depth 5|Set-Content -LiteralPath (Join-Path $runtime 'stream-smoke-report.json');$report|ConvertTo-Json -Depth 5|Write-Output}
