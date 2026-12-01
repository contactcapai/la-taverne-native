# Télécharge les outils tiers du Jukebox depuis leurs sources officielles,
# vérifie taille et SHA-256 (assets/music-tools/manifest.json, identiques aux
# constantes de src/local_youtube.rs), puis les compresse en .gz.
# Depuis la 0.8, ces .gz ne sont plus dans l’exécutable : ils se déposent une fois
# sur le serveur de mises à jour (updates/music-tools/<version>/), et l’application
# les télécharge au premier usage du Jukebox. Inutile pour compiler.
# Ces binaires ne sont pas versionnés dans le dépôt.
param([switch]$Force)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path -Parent $PSScriptRoot
$toolsDir = Join-Path $root 'assets/music-tools'
$manifest = Get-Content -LiteralPath (Join-Path $toolsDir 'manifest.json') -Raw | ConvertFrom-Json

$sources = @{
    'yt-dlp.exe' = @{ Url = 'https://github.com/yt-dlp/yt-dlp/releases/download/2026.10.26/yt-dlp.exe' }
    'node.exe'   = @{ Url = 'https://nodejs.org/dist/v22.16.0/win-x64/node.exe' }
    'ffmpeg.exe' = @{ Url = 'https://github.com/GyanD/codexffmpeg/releases/download/8.1.1/ffmpeg-8.1.1-full_build.zip'; ZipEntry = 'bin/ffmpeg.exe' }
}

$work = Join-Path ([IO.Path]::GetTempPath()) ('taverne-music-tools-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    foreach ($tool in $manifest) {
        $gz = Join-Path $toolsDir ($tool.name + '.gz')
        if ((Test-Path -LiteralPath $gz) -and -not $Force) {
            Write-Output "$($tool.name) : déjà présent, ignoré (-Force pour refaire)."
            continue
        }
        $source = $sources[$tool.name]
        if (-not $source) { throw "Aucune source officielle connue pour $($tool.name)." }
        $download = Join-Path $work ([IO.Path]::GetFileName(([uri]$source.Url).AbsolutePath))
        Write-Output "Téléchargement de $($source.Url)"
        Invoke-WebRequest -UseBasicParsing -Uri $source.Url -OutFile $download
        $exe = $download
        if ($source.ZipEntry) {
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            $zip = [IO.Compression.ZipFile]::OpenRead($download)
            try {
                $entry = $zip.Entries | Where-Object { $_.FullName -like ('*/' + $source.ZipEntry) } | Select-Object -First 1
                if (-not $entry) { throw "$($source.ZipEntry) introuvable dans l'archive." }
                $exe = Join-Path $work $tool.name
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $exe, $true)
            } finally { $zip.Dispose() }
        }
        $size = (Get-Item -LiteralPath $exe).Length
        $hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($size -ne $tool.size -or $hash -ne $tool.sha256) {
            throw "$($tool.name) : empreinte inattendue ($size o, $hash). Rien n'est écrit."
        }
        $temporary = $gz + '.tmp'
        $in = [IO.File]::OpenRead($exe)
        try {
            $out = [IO.File]::Create($temporary)
            try {
                $gzip = [IO.Compression.GZipStream]::new($out, [IO.Compression.CompressionLevel]::Optimal)
                try { $in.CopyTo($gzip) } finally { $gzip.Dispose() }
            } finally { $out.Dispose() }
        } finally { $in.Dispose() }
        Move-Item -LiteralPath $temporary -Destination $gz -Force
        Write-Output "$($tool.name) : vérifié et compressé."
    }
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
