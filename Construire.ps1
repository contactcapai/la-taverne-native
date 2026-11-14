param(
    [switch]$Offline,
    [string]$ServerUrl,
    [string]$UpdateUrl,
    [string]$UpdatePublicKeyFile,
    # Emballe seulement les exécutables déjà présents dans target/release
    # (utilisé par GitHub Actions après la signature Authenticode).
    [switch]$PackageOnly
)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
if (-not $PackageOnly) {
$arguments = @('build', '--release', '--locked', '--bin', 'taverne-update-helper', '--bin', 'taverne-release')
if ($Offline) { $arguments += '--offline' }
$names = @('TAVERNE_NATIVE_DEFAULT_SERVER', 'TAVERNE_NATIVE_UPDATE_URL', 'TAVERNE_NATIVE_UPDATE_PUBLIC_KEY')
$saved = @{}
foreach ($name in $names) { $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
try {
    if ($ServerUrl) {
        $uri = [uri]$ServerUrl
        if (-not $uri.IsAbsoluteUri -or ($uri.Scheme -ne 'https' -and -not ($uri.IsLoopback -and $uri.Scheme -in @('http', 'tcp')))) { throw 'Adresse serveur HTTPS requise, sauf pour un essai local.' }
        $env:TAVERNE_NATIVE_DEFAULT_SERVER = $ServerUrl
    }
    if ([bool]$UpdateUrl -ne [bool]$UpdatePublicKeyFile) { throw "Fournir ensemble l’adresse des mises à jour et leur clé publique." }
    if ($UpdateUrl) {
        $uri = [uri]$UpdateUrl
        if (-not $uri.IsAbsoluteUri -or $uri.Scheme -ne 'https') { throw 'Adresse de mise à jour HTTPS requise.' }
        $public = (Get-Content -LiteralPath $UpdatePublicKeyFile -Raw).Trim()
        if ([Convert]::FromBase64String($public).Length -ne 32) { throw 'La clé publique doit contenir 32 octets en base64.' }
        $env:TAVERNE_NATIVE_UPDATE_URL = $UpdateUrl
        $env:TAVERNE_NATIVE_UPDATE_PUBLIC_KEY = $public
    }
    & cargo @arguments
    if ($LASTEXITCODE -ne 0) { throw 'La compilation native a échoué.' }
    # Build the lightweight helper first, then embed these exact bytes into the
    # client and the one-time repair tool for previously incomplete installations.
    $helperSource = Join-Path $PSScriptRoot 'target/release/taverne-update-helper.exe'
    $helperEmbedded = Join-Path $PSScriptRoot 'assets/update-helper/taverne-update-helper.exe'
    Copy-Item -LiteralPath $helperSource -Destination $helperEmbedded -Force
    $clientArguments = @('build', '--release', '--locked', '--bin', 'la-taverne-native', '--bin', 'reparer-maj-taverne')
    if ($Offline) { $clientArguments += '--offline' }
    & cargo @clientArguments
    if ($LASTEXITCODE -ne 0) { throw 'La compilation du client autonome a échoué.' }
} finally {
    foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name, $saved[$name], 'Process') }
}
}
$cargoText = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'Cargo.toml'))
$version = [regex]::Match($cargoText, '(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+)"').Groups[1].Value
if (-not $version) { throw 'Version Cargo introuvable.' }
$package = Join-Path $PSScriptRoot ('dist/La-Taverne-Native-' + $version)
New-Item -ItemType Directory -Force -Path $package | Out-Null
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'target/release/la-taverne-native.exe') -Destination $package -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'target/release/taverne-update-helper.exe') -Destination $package -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'README.md') -Destination $package -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Demarrer.cmd') -Destination $package -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'docs') -Destination $package -Recurse -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'docs/licenses') -Destination $package -Recurse -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'docs/DEPENDENCIES.md') -Destination $package -Force
New-Item -ItemType Directory -Force -Path (Join-Path $package 'Addon') | Out-Null
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'addon/LaTaverne') -Destination (Join-Path $package 'Addon') -Recurse -Force
$manifest = Get-ChildItem -LiteralPath $package -Recurse -File | Where-Object Name -ne 'MANIFEST.sha256' | Sort-Object FullName | ForEach-Object { '{0}  {1}' -f (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant(), $_.FullName.Substring($package.Length + 1) }
$manifest | Set-Content -LiteralPath (Join-Path $package 'MANIFEST.sha256')
& (Join-Path $PSScriptRoot 'scripts/Zip-Package.ps1') -Source $package -Destination (Join-Path $PSScriptRoot ('dist/La-Taverne-Native-' + $version + '-windows-x64.zip'))
Write-Output ('Application prête : ' + (Join-Path $package 'la-taverne-native.exe'))
