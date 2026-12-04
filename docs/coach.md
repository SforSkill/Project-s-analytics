# Coach

Version `0.1`. Code : `crates/ps-analytics/src/coach.rs`. Tests : `crates/ps-analytics/tests/coach.rs` (valeurs calculées à la main) et `tests/golden.rs` (codes, échantillon et nombre d'exemples pour chaque joueur des matchs de référence).

## Principe

- Le coach ne contient ni modèle ni génération de texte : chaque conseil est une règle documentée ci-dessous, appliquée aux statistiques de [statistics.md](statistics.md) ou aux tirs enregistrés.
- Un conseil donne la **taille de son échantillon** (`sample`), les **valeurs** qui l'ont déclenché (`params`, ratios entre 0 et 1) et jusqu'à **3 moments** à ouvrir dans le replay (`examples` : un par round, les premiers rounds d'abord).
- Les seuils reposent soit sur une **règle de la simulation** (vitesse de tir précise de l'arme), soit sur une **comparaison du joueur avec lui-même** (première balle contre spray, duels gagnés contre perdus). Aucun seuil ne compare le joueur à une population : il n'existe pas encore de matchs réels pour en calibrer une.
- Le texte est écrit par le site à partir de `code` et `params`, en français et en anglais.
- Aucun conseil sous 5 rounds joués (`coach: null`).
- Les règles d'exclusion de [statistics.md](statistics.md#règles-communes) s'appliquent : rounds live uniquement, une touche sur un coéquipier compte comme un raté.
- Matchs de bots : le coach est calculé, mais il décrit le comportement de l'IA, pas celui d'un joueur.

## Règles

| `code` | Type | Déclenchement | `params` | `sample` | Exemples |
|---|---|---|---|---|---|
| `shooting_while_moving` | à travailler | ≥ 30 tirs et part des tirs à vitesse précise < 0,70 | `accurate_pct`, `moving_accuracy`, `still_accuracy` | tirs | tirs ratés au-dessus de la vitesse précise |
| `spray_control` | à travailler | ≥ 20 premières balles, ≥ 40 balles de spray (`recoil_index ≥ 1`), et précision de la première balle − précision du spray ≥ 0,15 | `first_accuracy`, `spray_accuracy`, `spray_share` | tirs | balles de spray ratées |
| `opening_duels_lost` | à travailler | duels d'ouverture perdus ≥ 3 et ≥ 2 × gagnés | `won`, `lost` | duels d'ouverture | morts en ouverture |
| `opening_duels_won` | point fort | duels d'ouverture gagnés ≥ 3 et ≥ 2 × perdus | `won`, `lost` | duels d'ouverture | kills d'ouverture |
| `team_flashes` | à travailler | coéquipiers aveuglés ≥ 3 et plus nombreux que les adversaires aveuglés | `teammates`, `enemies` | joueurs aveuglés | flashs sur un coéquipier |
| `team_damage` | à travailler | dégâts aux coéquipiers ≥ 100, ou au moins un team kill | `damage`, `team_kills` | rounds | dégâts aux coéquipiers |

Le seuil de `shooting_while_moving` porte sur une règle exacte de la simulation : au-dessus de `accurate_fraction × max_speed`, la dispersion de l'arme augmente. Le conseil ne dit pas que le joueur aurait touché à l'arrêt. Il donne sa précision à l'arrêt et en mouvement, mesurées sur ce match.

## Résultats sur les matchs de référence (bots)

- `de_foundry-s7` : 8 conseils pour 6 bots sur 10 :
  - `team_flashes` ×4 ;
  - `opening_duels_lost` ×2 ;
  - `opening_duels_won` ×2.
- `aim_redline_ps-s7` : 4 conseils pour 4 bots :
  - `opening_duels_lost` ×2 ;
  - `opening_duels_won` ×1 ;
  - `spray_control` ×1 (première balle 0,53, spray 0,37).
- Aucun `shooting_while_moving` : l'IA s'arrête avant de tirer.

## Limites et suite

- Les seuils sont des choix de départ. Ils seront revus sur des matchs réels, en mesurant la fréquence de chaque conseil et la variation de la statistique d'un match à l'autre.
- Pas de conseil sur le placement, l'utilitaire offensif ou l'économie : il faut d'abord une vue « informations accessibles au joueur » (voir [architecture.md](architecture.md#5-ce-que-lanalyse-ne-fait-pas-encore)).
- Toute modification d'une règle change `coach::VERSION`.
