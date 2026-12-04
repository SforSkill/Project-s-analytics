# S-Rating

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
