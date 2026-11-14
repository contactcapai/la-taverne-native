# Assistant embarqué

`taverne-update-helper.exe` est construit depuis `src/bin/taverne-update-helper.rs`.
`Construire.ps1` le compile d'abord, puis copie ses octets ici avant de compiler le
client et le petit réparateur des anciennes installations.

Le client embarque ce fichier avec `include_bytes!`. Sa signature de mise à jour
Ed25519 et son empreinte couvrent donc également l'assistant. Il peut recréer le
fichier adjacent avant une installation, même si seul le client a été déplacé.
Un assistant différent est remplacé par la copie embarquée, sans téléchargement
supplémentaire. Un fichier déjà identique n'est pas réécrit.

La copie présente permet aussi les compilations Cargo directes. Après modification
du code de l'assistant, utiliser `Construire.ps1` pour actualiser la copie embarquée.
Ne jamais la remplacer par un exécutable provenant d'un téléchargement non vérifié.
