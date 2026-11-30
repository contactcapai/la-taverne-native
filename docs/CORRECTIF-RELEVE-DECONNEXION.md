# Correctif — le relevé de déconnexion écrase équipement, sacs et métiers

## Constat (30/11/2026, Groki-Schlingue, addon 0.5.3)
`WTF/Account/SPAWN51/93/Groki-Schlingue/SavedVariables/LaTaverne.lua`, `LaTaverneExport` :

| Relevé | equipment | bags | professions | recipes | prices |
|---|---|---|---|---|---|
| 09:39 (en jeu) | 17 | 46 | 5 | 96 | 339 |
| 09:44 (déconnexion) | **0** | **0** | **0** | **0** | 30 |
| 15:25 (déconnexion) | **0** | **0** | **0** | 96 | 149 |

Aucun `warnings`. Le relevé en jeu est bon ; c'est celui de `PLAYER_LOGOUT` qui écrase tout.

## Cause probable
- `LaTaverne.lua` : `PLAYER_LOGOUT` → `safeCapture()` reconstruit l'export **de zéro**.
- Pendant la déconnexion, `GetInventoryItemID`, `C_Container.*` et `GetProfessions` renvoient vide → tableaux vides qui remplacent le relevé précédent.
- Même logique pour les recettes (relevées seulement fenêtre de métier ouverte) et les prix (seulement à l'HV) : une session sans ces fenêtres les perd.

## Correctif attendu
1. **Fusion par champ** avec le `LaTaverneExport` précédent : un champ vide ou absent ne remplace jamais un champ non vide. Ajouter un horodatage par champ (`fieldCapturedAt = { equipment = …, bags = …, professions = …, recipes = …, prices = … }`).
2. **Prix** : fusionner par `id` (garder le plus récent), ne pas remplacer la liste.
3. **Recettes** : conserver tant qu'une nouvelle lecture de la fenêtre de métier ne les remplace pas.
4. Sur `PLAYER_LOGOUT` : ne relever que ce qui est fiable (niveau, argent, position), ou ignorer toute section qui revient vide.
5. Professions : prévoir le repli `GetNumSkillLines` / `GetSkillLineInfo` (client Classic 1.15) si `GetProfessions` ne renvoie rien.
6. Ajouter un `warnings` quand une section revient vide et que l'ancienne valeur est conservée.

## Tests
- Étendre `addon/tests/smoke.lua` : relevé complet puis relevé « déconnexion » (API inventaire/sacs/métiers mockées à vide) → l'export final garde 17 / 46 / 5.
- Prix : deux relevés partiels → union, le plus récent gagne.
- Incrémenter `addonVersion`, note dans `docs/NOUVEAUTES-x.y.z.md`.

## Pourquoi c'est important
Le générateur de guides Polestar (`D:\COWORK\wow\generateur\generer_guide.py`) lit cet export ; il contourne aujourd'hui le problème avec `memoire_perso.json`. Une fois corrigé, ce contournement devient inutile.
