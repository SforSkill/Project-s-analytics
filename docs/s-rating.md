# S-Rating

> **Version 0.2-uncalibrated** (analyse v4) publiée à côté de 0.1 : `players[].rating_v2` et la métrique `rating.s_rating_v2`. Elle corrige les défauts relevés par l'audit (composantes non bornées, double comptage, aucune incertitude, `MIN_ROUNDS` faible) — voir la section en fin de page.

Rating de **performance** d'un joueur sur un match. Il ne modifie aucun classement : l'Elo/MMR (futur Project-s-core) reste distinct, et le S-Rating ne doit pas l'alimenter sans une validation dédiée.

## Version 0.1-uncalibrated

`S = Σ wᵢ · cᵢ`, chaque composante valant 1,00 au niveau de référence :

| i | Composante | Formule | Poids |
|---|---|---|---|
| 1 | Kills | `kpr / 0.68` | 0,25 |
| 2 | Survie | `survival / 0.32` | 0,15 |
| 3 | Dégâts | `adr / 75` | 0,20 |
| 4 | KAST | `kast / 0.70` | 0,15 |
| 5 | Duels d'ouverture | `clamp(1 + 4 · (opening_kills − opening_deaths) / rounds, 0, 2)` | 0,15 |
| 6 | Soutien | `clamp(1 + 4 · (trade_kills + Σ clutchs gagnés × N) / rounds − 2 · team_kills / rounds, 0, 2)` | 0,10 |

- Non calculé sous `MIN_ROUNDS` = 5 rounds joués.
- Les composantes sont publiées avec la valeur (`players[].rating.components`) : le rating est explicable.
- Un joueur avec moins de kills mais plus de dégâts, de KAST, d'ouvertures et de trades obtient un meilleur rating (test `rating_rewards_contribution_over_kills`).

## Limites, à lever avant tout affichage comparatif

- **Valeurs de référence non calibrées** : ce sont des ordres de grandeur de jeux tactiques 5v5, pas des moyennes de Project S. Elles seront recalculées comme moyennes par round sur les matchs réels (hors bots), par mode et par carte.
- Pas encore de composante « variation de probabilité de victoire du round » : elle demande un modèle (situation N contre M, bombe, temps, économie) estimé sur des données réelles.
- Pas de composante utilitaire (dégâts des grenades non attribuables, voir [data-matrix.md](data-matrix.md#événements-manquants)).
- Toute modification change `rating::VERSION` ; les anciens matchs gardent la version avec laquelle ils ont été calculés.

## Version 0.2-uncalibrated

`S = Σ wᵢ · c(xᵢ, refᵢ)` avec `c(x, ref) = 2x / (x + ref)` : 1 à la référence, 0 à 0, **toujours < 2** (monotone, sans coupure).

| i | Composante | x (par round) | ref | Poids |
|---|---|---|---|---|
| 1 | Frags | kills pondérés (kill de farm = 0,5) | 0,68 | 0,25 |
| 2 | Dégâts non létaux | dégâts sur des adversaires que le joueur n'a pas tués lui-même | 40 | 0,15 |
| 3 | Survie | rounds survécus | 0,32 | 0,15 |
| 4 | Soutien | rounds avec assistance, flash décisive ou mort échangée, **sans kill ni survie** | 0,12 | 0,15 |
| 5 | Ouvertures | `1 + n / (|n| + 0,10)`, n = (ouvertures gagnées − perdues) / rounds | — | 0,15 |
| 6 | Utilitaires | secondes d'aveuglement adverse + dégâts de grenade / 25 | 1,5 | 0,15 |

- **Pas de double comptage** : un kill n'est compté qu'une fois (les dégâts létaux sont exclus de la composante 2) ; KAST est remplacé par la composante 4, disjointe des kills et de la survie.
- **Anti-farm** : un kill sur une victime équipée de moins de 1000 alors que l'équipe du tueur porte au moins 3000 compte 0,5.
- **Joueurs de soutien** : composantes 2, 4 et 6 = 45 % du poids (test `support_player_can_beat_a_farmer_and_shrinkage_pulls_to_one`).
- **Incertitude** : valeur affichée rétrécie vers 1,00 avec un a priori de 10 rounds, `(n·S + 10) / (n + 10)` ; la valeur brute est publiée (`raw`). Non calculé sous 10 rounds.
- Les poids et références sont une **définition documentée, non ajustée** : une fois un modèle de victoire validé sur des matchs humains, le rating d'impact les remplacera par la WPA.
