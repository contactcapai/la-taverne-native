param(
    [Parameter(Mandatory=$true)][int]$ClientProcessId,
    [Parameter(Mandatory=$true)][string]$Scenario,
    [int]$Seconds=20,
    [string]$OutputFile=(Join-Path $PSScriptRoot 'server/runtime/measurements.json')
)
$ErrorActionPreference='Stop'
if ($Seconds -lt 5 -or $Seconds -gt 50) { throw 'Durée admise : 5 à 50 secondes.' }
$process=Get-Process -Id $ClientProcessId
if ($process.ProcessName -ne 'la-taverne-native') { throw 'Choisir uniquement le processus du nouveau client natif.' }
$logical=[Environment]::ProcessorCount
$cpuBefore=$process.TotalProcessorTime.TotalSeconds
$timer=[Diagnostics.Stopwatch]::StartNew()
$samples=@()
for ($sample=0; $sample -lt $Seconds; $sample++) {
    $process.Refresh()
    if ($process.HasExited) { throw "Le client s’est fermé pendant la mesure." }
    $samples += [pscustomobject]@{workingSetMiB=[Math]::Round($process.WorkingSet64/1MB,2);privateMiB=[Math]::Round($process.PrivateMemorySize64/1MB,2);threads=$process.Threads.Count}
    Start-Sleep -Seconds 1
}
$process.Refresh()
$timer.Stop()
$cpuSeconds=$process.TotalProcessorTime.TotalSeconds-$cpuBefore
$children=@(Get-CimInstance Win32_Process -Filter ('ParentProcessId=' + $ClientProcessId) | Select-Object Name,ProcessId)
$report=[pscustomobject]@{
    scenario=$Scenario
    measuredAtUtc=[DateTime]::UtcNow.ToString('o')
    executable=$process.Path
    durationSeconds=[Math]::Round($timer.Elapsed.TotalSeconds,2)
    logicalProcessors=$logical
    workingSetMeanMiB=[Math]::Round(($samples.workingSetMiB|Measure-Object -Average).Average,2)
    workingSetPeakMiB=($samples.workingSetMiB|Measure-Object -Maximum).Maximum
    privateMeanMiB=[Math]::Round(($samples.privateMiB|Measure-Object -Average).Average,2)
    cpuOneCorePercent=[Math]::Round($cpuSeconds/$timer.Elapsed.TotalSeconds*100,2)
    cpuWholeMachinePercent=[Math]::Round($cpuSeconds/$timer.Elapsed.TotalSeconds/$logical*100,2)
    childProcesses=$children
    samples=$samples
}
$parent=Split-Path $OutputFile -Parent
New-Item -ItemType Directory -Force -Path $parent | Out-Null
$reports=@()
if(Test-Path -LiteralPath $OutputFile){$reports=@(Get-Content -LiteralPath $OutputFile -Raw|ConvertFrom-Json)}
@($reports)+@($report)|ConvertTo-Json -Depth 6|Set-Content -LiteralPath $OutputFile
$report|Select-Object scenario,durationSeconds,workingSetMeanMiB,workingSetPeakMiB,privateMeanMiB,cpuOneCorePercent,cpuWholeMachinePercent,childProcesses|ConvertTo-Json -Depth 4
