# Fiches des statistiques

Version des formules : `ANALYSIS_VERSION = 1`. Code : `crates/ps-analytics/src/stats.rs`. Tests : `crates/ps-analytics/tests/formulas.rs` (valeurs calculées à la main) et `tests/golden.rs` (matchs réels de bots).

## Règles communes

- **Rounds comptés** : rounds passés en phase `Live` ; un événement compte s'il a lieu entre le début du live et la fin du round (`RoundEnded`) inclus. Le warmup n'est jamais collecté (la simulation remet ses compteurs à zéro à sa fin).
- **Round joué** (`rounds`) : le joueur était vivant dans une équipe au passage en live (`rounds[].roster`).
- **Team kill** : tueur et victime du même côté, hors deathmatch. Jamais compté comme kill, ni comme ouverture ; compté dans `team_kills`.
- **Ratio sans dénominateur** : `null`, jamais 0 ni l'infini.
- **Matchs de bots** (`meta.bots_only`) : données de développement, à exclure de tout agrégat public.

## Fiches

| Nom | Définition et formule | Source | Exclusions / limites |
|---|---|---|---|
| `kills` | kills d'adversaires | `Kill` | team kills, suicides |
| `deaths` | morts, quelle qu'en soit la cause | `Kill.victim` | |
| `assists` | kills d'adversaires dont le joueur est l'assistant désigné par la simulation (≥ 41 dégâts sur la victime dans le round, plus gros contributeur hors tueur) | `Kill.assister` | pas d'assist sur un team kill |
| `kd` | `kills / deaths` | | `null` si 0 mort |
| `damage` | somme des `Damage.amount` infligés à des adversaires ; `amount` est plafonné à la vie restante de la victime | `Damage` | team damage (`team_damage`) et auto-dégâts exclus |
| `adr` | `damage / rounds` | | |
| `kast` | part des rounds joués où le joueur a fait un **K**ill, un **A**ssist, a **S**urvécu, ou a été **T**radé | | |
| `hs_pct` | `headshot_kills / kills` | `Kill.headshot` | |
| `kpr`, `dpr` | `kills / rounds`, `deaths / rounds` | | |
| `survival` | `(rounds − deaths) / rounds` | | |
| `opening_kills`, `opening_deaths` | auteur et victime du premier kill du round | | un team kill n'ouvre pas le round |
| `trade_kills` | kill de l'adversaire E par A, au plus `TRADE_WINDOW_S` = 5 s après que E a tué un coéquipier T de A (T ≠ A) ; chaque mort n'est vengée qu'une fois (la plus ancienne non vengée) | | |
| `traded_deaths` | morts de T vengées comme ci-dessus | | |
| `multi[k]` | rounds avec exactement k kills (k = 2…5, 5 = 5 ou plus) | | |
| `clutches` | 1vN : au moment où un kill laisse un camp avec un seul joueur vivant et N ≥ 1 adversaires vivants ; une entrée par camp et par round ; gagné si le camp gagne le round | roster vivant au début du live, kills | les déconnexions en cours de round ne retirent pas le joueur des vivants (limite connue) |
| `mvps` | MVP désigné par la simulation | `RoundEnded.mvp` | |
| `shots`, `hits` | tirs ; tirs ayant touché un adversaire | `ShotReport` | une touche sur un coéquipier n'est pas une touche |
| `accuracy` | `hits / shots` | | |
| `head_hit_pct` | touches à la tête / touches | `ShotHit.group` | |
| `first_bullet_accuracy` | touches / tirs parmi les premières balles d'un spray (`recoil_index < 1`) | | |
| `accurate_speed_pct` | part des tirs effectués à une vitesse ≤ `accurate_fraction × max_speed` de l'arme (règle exacte de dispersion de la simulation) | `ShotReport.speed`, `WeaponDef` | mesure la discipline d'arrêt avant tir ; pas une mesure du counter-strafe en lui-même |
| `mean_speed_at_shot` | vitesse horizontale moyenne au tir (u/s) | | |
| `enemies_flashed`, `teammates_flashed`, `enemy_flash_seconds` | joueurs aveuglés par une flash du joueur, et durée cumulée sur les adversaires | `Flashed` | attribution au lanceur de la dernière flash explosée au même tick (voir événements manquants) ; auto-flash exclu |
| `money_spent` | somme, par round, de l'argent au début du freeze moins l'argent au passage en live | état `Player.money` | les gains pendant le freeze n'existent pas dans les règles actuelles |
| `equipment_value` (roster) | prix catalogue des armes, grenades, armure (avec ou sans casque) et kit portés au passage en live | `Inventory`, `Catalog` | |

## Validation croisée

À chaque analyse, `validate` recalcule kills, morts, assists, headshots et dégâts avec les règles exactes de la simulation (un team kill retire un kill sans descendre sous 0 ; les dégâts comptent team damage et auto-dégâts) et les compare à `Player::stats` lu dans la simulation à la fin du match. Un écart = bug de collecte : le match est marqué en échec (`validation.checks`).
