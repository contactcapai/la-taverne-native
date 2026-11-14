param([string]$Query='https://www.youtube.com/watch?v=jNQXAC9IVRw')
$ErrorActionPreference='Stop'
$runtime=Join-Path $PSScriptRoot 'runtime'
$secrets=Get-Content -LiteralPath (Join-Path $runtime 'local-secrets.json') -Raw | ConvertFrom-Json
$report=@{at=[DateTime]::UtcNow.ToString('o');api='http://127.0.0.1:8791';query=$Query;ok=$false}
try {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $body=@{code=$secrets.code;query=$Query}|ConvertTo-Json
    $search=Invoke-RestMethod -Uri 'http://127.0.0.1:8791/v1/music/search' -Method Post -ContentType 'application/json' -Body $body -TimeoutSec 50
    $report.search_seconds=[Math]::Round($timer.Elapsed.TotalSeconds,3)
    if (!$search.songs -or !$search.songs[0].id) {throw 'Recherche sans resultat'}
    $song=$search.songs[0]
    $report.song=@{id=$song.id;title=$song.title}
    $audioPath=Join-Path $runtime 'music-smoke.wav'
    $timer.Restart()
    $body=@{code=$secrets.code;id=$song.id}|ConvertTo-Json
    $response=Invoke-WebRequest -Uri 'http://127.0.0.1:8791/v1/music/audio' -Method Post -ContentType 'application/json' -Body $body -TimeoutSec 200 -OutFile $audioPath -PassThru
    $report.audio_seconds=[Math]::Round($timer.Elapsed.TotalSeconds,3)
    $report.content_type=[string]$response.Headers['Content-Type']
    $stream=[IO.File]::OpenRead($audioPath)
    $reader=[IO.BinaryReader]::new($stream)
    try {
        if ([Text.Encoding]::ASCII.GetString($reader.ReadBytes(4)) -ne 'RIFF') {throw 'Reponse non RIFF'}
        $null=$reader.ReadUInt32()
        if ([Text.Encoding]::ASCII.GetString($reader.ReadBytes(4)) -ne 'WAVE') {throw 'Reponse non WAVE'}
        $channels=0;$rate=0;$byteRate=0;$bits=0;$dataBytes=0
        while ($stream.Position+8 -le $stream.Length) {
            $chunk=[Text.Encoding]::ASCII.GetString($reader.ReadBytes(4));$length=[long]$reader.ReadUInt32();$start=$stream.Position
            if ($chunk -eq 'fmt ') {$null=$reader.ReadUInt16();$channels=$reader.ReadUInt16();$rate=$reader.ReadUInt32();$byteRate=$reader.ReadUInt32();$null=$reader.ReadUInt16();$bits=$reader.ReadUInt16()}
            if ($chunk -eq 'data') {$dataBytes=[Math]::Min($length,$stream.Length-$start);break}
            $stream.Position=[Math]::Min($start+$length+($length%2),$stream.Length)
        }
        if ($channels -ne 2 -or $rate -ne 48000 -or $bits -ne 16 -or $dataBytes -le 0 -or $byteRate -le 0) {throw 'Format WAV inattendu'}
        $report.wav=@{channels=$channels;sample_rate=$rate;bits=$bits;duration_seconds=[Math]::Round($dataBytes/$byteRate,3);file_bytes=$stream.Length}
    } finally {$reader.Dispose();$stream.Dispose()}
    $report.ok=$true
} catch {
    $report.error=$_.Exception.Message
    throw
} finally {
    $report|ConvertTo-Json -Depth 5|Set-Content -LiteralPath (Join-Path $runtime 'music-smoke-report.json')
    $report|ConvertTo-Json -Depth 5|Write-Output
}
