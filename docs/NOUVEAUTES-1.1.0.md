# La Taverne 1.1.0 — décors de saison

Demande de Brice du 14 décembre 2026 : un habillage de Noël, puis des habillages à activer selon les saisons.
Un décor est un ensemble de dessins posés sur l'interface : aucun bouton ne bouge, aucune mise en page ne
change. Aucun changement côté serveur ni dans l'addon.

## Le réglage

Réglages → Ambiances → « Le décor de saison » :

- **Selon la saison** (par défaut) : Noël du 1er décembre au 6 janvier, rien le reste de l'année.
- **Aucun décor**.
- **Noël** : affiché quelle que soit la date.

La case « Décor immobile, sans animation » fige la neige et la guirlande. Le choix est propre à chaque
poste : rien n'est envoyé aux autres joueurs.

## Le décor de Noël

- Images décorées de la Taverne et du Donjon, neige qui tombe dans la scène.
- Bonnet sur chaque médaillon de compagnon.
- Guirlande lumineuse dans la marge de la barre d'onglets, liseré de neige sur la barre d'action.
- Écran d'accueil : flocons à la place des braises, « Joyeux Noël, compagnons ».

## Ajouter une saison

Tout est dans `src/ui_season.rs` : une variante de `Skin`, ses dates dans `in_season`, son nom dans
`CHOICES` et dans `option_label` (`main.rs`), puis ses dessins là où `Skin::Noel` est testé. Une image de
salon de saison s'appelle `<salon>-<saison>` dans la table des textures et remplace seule l'image habituelle.

## État

- Compile, 232 tests au vert, 35 vues capturées en 940 × 640, 1250 × 820 et 1920 × 1080 sur le banc hors
  ligne (`TAVERNE_NATIVE_RENDER_SKIN=noel` force le décor du banc, `off` le retire).
- **Pas essayé à la souris** : le banc ne clique pas. Le menu du réglage et la case sont à essayer en vrai.
- Tant que la neige tombe et que la fenêtre a le focus, l'interface se redessine environ 30 fois par
  seconde, contre 10 hors salon auparavant.

## Pas fait

- Un seul décor : Noël. Halloween, printemps et les autres restent à dessiner.
- Les couleurs de l'interface ne changent pas : la palette bois et or est écrite en dur dans le code.
- Pas d'ambiance sonore de saison.

## Sources tierces

- Les trois images du décor de Noël (`assets/fantasy-original/tavern-noel.jpg`, `dungeon-noel.jpg`,
  `bonnet-noel.png`) ont été générées par Brice avec **Gemini** (Google) le 14 décembre 2026, à partir des
  images existantes de La Taverne pour les deux salons, puis redimensionnées et détourées.
