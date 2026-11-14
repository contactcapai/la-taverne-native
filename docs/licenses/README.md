# Licences et provenance

Ce dossier accompagne le nouveau client natif. Les textes amont sont conservés tels quels ; l'index `RUST-DEPENDENCIES.json` associe versions, licences déclarées et copies disponibles : 419 paquets pour Windows, dont 393 accessibles sans dépendances de test. `INVENTORY.json` fixe la cible et les empreintes du Cargo.lock et du correctif SDK local.

- `rust/` : textes `LICENSE`, `COPYING` et `NOTICE` présents à la racine des archives Cargo des dépendances résolues pour Windows.
- `egui/` : licences egui/eframe MIT et Apache-2.0, récupérées à la révision `44cdd653e2317d300fb8a6c9c36b03f23991e803`.
- `livekit/` : licence de l’interface Rust, révision amont `88705b15086ecbe2c26ee91ede6203f974a0fc62`, et provenance/diff de la copie locale modifiée 0.10.1 (déclaration stéréo et `TF_STEREO`).
- `symphonia/` : licence MPL-2.0 du décodeur, révision `6d533f26150953a882a6a111ebd13f0abf7129d5`.
- `fonts/` : licences OFL et MIT des polices embarquées par `epaint_default_fonts 0.33.3`.
- `native/` : licences Signalsmith et notice agrégée/options de construction du bundle WebRTC officiel effectivement téléchargé.
- `server/` : licence LiveKit Server du binaire local 1.13.11. Les exécutables d'extraction musicale optionnels ne sont pas livrés avec le client ; conserver leurs propres licences avec l'installation serveur choisie.

Certaines archives Cargo ne contiennent pas de texte de licence autonome à leur racine : l'expression déclarée et le dépôt source restent indiqués dans l'index ; pour les familles egui, LiveKit et Symphonia, les textes de projet officiels ont été ajoutés. Les dépendances de test du workspace sont conservées ; `requiredWithoutDev` permet de les distinguer des dépendances normales et de construction. Les licences des composants internes WebRTC sont celles de sa notice agrégée, pas seulement celles du wrapper Rust. L'index n'est pas une analyse juridique ni un inventaire des symboles réellement retenus après édition de liens.

Consulter `../DEPENDENCIES.md` pour la séparation Rust/C/C++, client/serveur et les options CRT Windows.
