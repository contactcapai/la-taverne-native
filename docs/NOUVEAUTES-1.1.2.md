# La Taverne 1.1.2 — les 42 portraits dans le profil

Demande de Brice du 15 décembre 2026. Aucun changement côté serveur ni dans l'addon.

- Réglages → Mon profil → « Votre portrait » propose les 42 portraits (race, classe, sexe au survol) au
  lieu des six premiers.
- **Compatibilité** : les six premiers voyagent toujours par leur nom. Les 36 suivants sont envoyés comme
  une petite image JPEG (128 pixels, moins de 15 000 caractères), exactement comme un portrait importé :
  le serveur en place et les clients plus anciens l'acceptent déjà. `ui_avatar::shared_portrait`, avec un
  test qui passe chacun des 42 dans `Profile::validate`.
- La limite du nombre de textures de portraits partagés passe de 80 à 160 (les 36 portraits en occupent
  déjà une partie).

## État

- Compile, 235 tests au vert, page du profil capturée en 940 × 640, 1250 × 820 et 1920 × 1080.
- **Pas essayé à la souris ni entre deux postes** : l'affichage d'un nouveau portrait chez un ami resté en
  1.1.0 ou 1.1.1 repose sur le chemin des portraits importés, non rejoué ici.
- Portraits générés avec ChatGPT (OpenAI), comme en 1.1.1.
