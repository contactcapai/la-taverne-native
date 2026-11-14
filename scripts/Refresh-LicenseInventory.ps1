Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$workspace = Split-Path $PSScriptRoot -Parent
$licenses = Join-Path $workspace 'docs\licenses'
Push-Location $workspace
try {
    $raw = & cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed.' }
    $metadata = $raw | ConvertFrom-Json
} finally { Pop-Location }
$nodes = @{}
foreach ($node in $metadata.resolve.nodes) { $nodes[$node.id] = $node }
$required = @{}
$queue = New-Object 'Collections.Generic.Queue[string]'
$queue.Enqueue($metadata.resolve.root)
while ($queue.Count) {
    $id = $queue.Dequeue()
    if ($required.ContainsKey($id)) { continue }
    $required[$id] = $true
    foreach ($dep in $nodes[$id].deps) {
        if (@($dep.dep_kinds | Where-Object { $_.kind -ne 'dev' }).Count) { $queue.Enqueue($dep.pkg) }
    }
}
$entries = @(foreach ($package in ($metadata.packages | Sort-Object name,version)) {
    $source = Split-Path $package.manifest_path -Parent
    $relative = 'rust/' + $package.name + '-' + $package.version
    $destination = Join-Path $licenses $relative
    $texts = @(Get-ChildItem -LiteralPath $source -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE)([._-]|$)' })
    if ($texts.Count) {
        New-Item -ItemType Directory -Path $destination -Force | Out-Null
        foreach ($text in $texts) { Copy-Item -LiteralPath $text.FullName -Destination (Join-Path $destination $text.Name) -Force }
    }
    [ordered]@{
        name=$package.name; version=$package.version; license=$package.license
        repository=$package.repository; source=$package.source
        requiredWithoutDev=$required.ContainsKey($package.id)
        licenseFiles=@($texts | ForEach-Object { $relative + '/' + $_.Name })
    }
})
$utf8 = New-Object Text.UTF8Encoding($false)
[IO.File]::WriteAllText((Join-Path $licenses 'RUST-DEPENDENCIES.json'),($entries | ConvertTo-Json -Depth 6),$utf8)
$inventoryPath = Join-Path $licenses 'INVENTORY.json'
$inventory = Get-Content -LiteralPath $inventoryPath -Raw -Encoding UTF8 | ConvertFrom-Json
$inventory.date = Get-Date -Format yyyy-MM-dd
$inventory.cargoLockSha256 = (Get-FileHash -LiteralPath (Join-Path $workspace 'Cargo.lock') -Algorithm SHA256).Hash.ToLowerInvariant()
$inventory.packageCount = $entries.Count
$inventory.nonDevPackageCount = @($entries | Where-Object requiredWithoutDev).Count
[IO.File]::WriteAllText($inventoryPath,($inventory | ConvertTo-Json -Depth 6),$utf8)
$readmePath = Join-Path $licenses 'README.md'
$readme = [IO.File]::ReadAllText($readmePath)
$readme = $readme -replace '\d+ paquets pour Windows, dont \d+ accessibles', ($entries.Count.ToString() + ' paquets pour Windows, dont ' + $inventory.nonDevPackageCount + ' accessibles')
[IO.File]::WriteAllText($readmePath,$readme,$utf8)
$dependencyPath = Join-Path $workspace 'docs\DEPENDENCIES.md'
$dependencyText = [IO.File]::ReadAllText($dependencyPath)
$dependencyText = $dependencyText -replace '\*\*\d+ paquets', ('**' + $entries.Count + ' paquets')
$dependencyText = $dependencyText -replace '\*\*\d+ accessibles', ('**' + $inventory.nonDevPackageCount + ' accessibles')
[IO.File]::WriteAllText($dependencyPath,$dependencyText,$utf8)
$checksums = @(Get-ChildItem -LiteralPath $licenses -Recurse -File | Where-Object Name -ne 'SHA256SUMS.txt' | Sort-Object FullName | ForEach-Object {
    (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + $_.FullName.Substring($licenses.Length+1).Replace('\','/')
})
[IO.File]::WriteAllLines((Join-Path $licenses 'SHA256SUMS.txt'),$checksums,$utf8)
Write-Output ('License inventory refreshed: ' + $entries.Count + ' packages, ' + $inventory.nonDevPackageCount + ' without dev dependencies.')
