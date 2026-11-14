Distribution portable Windows x64 : préparer hors ligne avec `cargo build --release --bin taverne-release` ; aucun certificat Windows ni installateur n’est créé.
Créer d’abord les dossiers privés et de publication, puis : `target\release\taverne-release.exe keygen "C:\ClesPrivees\taverne.seed" "C:\DistributionNative\public-key.txt"` ; aucun fichier existant n’est remplacé.
Conserver la graine privée hors du serveur HTTPS et du paquet distribué ; seule la clé publique Base64 est configurée dans le client natif.
Préparer le manifeste : `target\release\taverne-release.exe manifest "C:\ClesPrivees\taverne.seed" "target\release\la-taverne-native.exe" "https://distribution.example.invalid/native.exe" "0.2.1" "notes.txt" "C:\DistributionNative\native.json"`.
Plus tard, avec le second serveur : héberger statiquement le manifeste et l’exécutable sur la même origine HTTPS et configurer ce canal dans le client ; signature Ed25519 et SHA-256, aucun déploiement effectué par l’outil.
