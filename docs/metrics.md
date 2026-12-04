# Registre des métriques

Fichier généré par `tests/registry.rs` depuis `crates/ps-analytics/src/registry.rs` : ne pas modifier à la main (`UPDATE_DOCS=1 cargo test --release --test registry`).

Catalogue v1, analyse v3. **170** métriques déclarées : **82** testées, **11** expérimentales, **0** en attente de données, **77** prévues (non calculées).

## Lire ce registre

- **Classe** : `direct` (A, observé), `derived` (B, calcul déterministe), `contextual` (C, règles d'interprétation documentées), `probabilistic` (D, modèle calibré), `counterfactual` (E, alternative non observée). Les classes C à E ne sont jamais présentées comme des certitudes.
- **État** : `tested` (calculée, vérifiée contre un calcul à la main), `experimental` (calculée, seuils non validés sur des matchs humains), `needs_data` (infrastructure prête, population humaine nécessaire), `planned` (déclarée, non calculée : jamais affichée comme une valeur, encore moins 0).
- **Agrégation** : `sum` (Σn), `ratio` (Σn / Σd sur les matchs, jamais une moyenne de ratios), `median` (médiane des observations mises en commun).
- **Intervalle** (site, sur plusieurs matchs) : `proportion` et `rate` → ratio groupé par match (linéarisation), Wilson à l'intérieur d'un seul match pour une proportion ; `median` → statistiques d'ordre. Voir [inference.md](inference.md).
- **Échantillon minimal** : sous ce nombre d'observations, la valeur est affichée mais n'est ni comparée ni classée.

## Règles communes

| Règle | Sens |
|---|---|
| `live_rounds_only` | Seuls les événements entre le passage en live et la fin du round comptent (ni warmup, ni freeze time) |
| `no_team_credit` | Un team kill n'est jamais un kill, des dégâts alliés jamais des dégâts |
| `teammate_hit_is_miss` | Une touche sur un coéquipier est un raté |
| `bots_are_test_data` | Les matchs de bots sont des données de développement, jamais classées |
| `sightings_in_front` | Seules les apparitions d'un adversaire devant le joueur (erreur < 90°) |

## Général

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `general.rounds` | Rounds joués | direct | tested | count | sum | `Σ rounds` | — | — |
| `general.matches` | Matchs | direct | tested | count | sum | `Σ 1` | — | — |
| `general.win_rate` | Taux de victoire | direct | tested | proportion | ratio | `matches won / matches decided` | matches (10) | — |
| `general.round_win_rate` | Rounds gagnés | direct | tested | proportion | ratio | `rounds won / rounds` | rounds (50) | — |
| `general.kills` | Kills | direct | tested | count | sum | `Σ kills` | — | — |
| `general.deaths` | Morts | direct | tested | count | sum | `Σ deaths` | — | — |
| `general.assists` | Assistances | direct | tested | count | sum | `Σ assists` | — | — |
| `general.kd` | K/D | derived | tested | ratio | ratio | `Σ kills / Σ deaths` | deaths (20) | — |
| `general.kda` | KDA | derived | tested | ratio | ratio | `(Σ kills + Σ assists) / Σ deaths` | deaths (20) | — |
| `general.kpr` | Kills par round | derived | tested | per_round | ratio | `Σ kills / Σ rounds` | rounds (50) | — |
| `general.dpr` | Morts par round | derived | tested | per_round | ratio | `Σ deaths / Σ rounds` | rounds (50) | — |
| `general.apr` | Assistances par round | derived | tested | per_round | ratio | `Σ assists / Σ rounds` | rounds (50) | — |
| `general.damage` | Dégâts | direct | tested | count | sum | `Σ damage` | — | — |
| `general.adr` | ADR | derived | tested | per_round | ratio | `Σ damage / Σ rounds` | rounds (50) | — |
| `general.damage_taken_per_round` | Dégâts subis par round | derived | tested | per_round | ratio | `Σ damage taken / Σ rounds` | rounds (50) | — |
| `general.damage_diff_per_round` | Différentiel de dégâts | derived | tested | per_round | ratio | `(Σ damage − Σ damage taken) / Σ rounds` | rounds (50) | — |
| `general.kast` | KAST | contextual | tested | proportion | ratio | `rounds with K ∨ A ∨ S ∨ T / Σ rounds` | rounds (50) | trade_window = 5 s |
| `general.survival` | Survie | direct | tested | proportion | ratio | `rounds survived / Σ rounds` | rounds (50) | — |
| `general.hs_kill_rate` | Kills à la tête | direct | tested | proportion | ratio | `Σ headshot kills / Σ kills` | kills (30) | — |
| `general.multikill_rate` | Rounds à multi-kills | direct | tested | proportion | ratio | `rounds with ≥ 2 kills / Σ rounds` | rounds (50) | — |
| `general.mvp_rate` | MVP par round | direct | tested | proportion | ratio | `Σ MVPs / Σ rounds` | rounds (50) | — |
| `general.team_kills` | Team kills | direct | tested | count | sum | `Σ team kills` | — | — |
| `general.team_damage_per_round` | Dégâts alliés par round | direct | tested | per_round | ratio | `Σ team damage / Σ rounds` | rounds (50) | — |
| `general.suicides` | Suicides | direct | tested | count | sum | `Σ suicides` | — | — |

## Ratings

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `rating.s_rating` | S-Rating 0.1 | derived | experimental | score | ratio | `Σ(rating × rounds) / Σ rounds (see docs/s-rating.md)` | rounds (100) | — |
| `rating.s_aim` | S-Aim | derived | planned | score | — | — | — | human_data |
| `rating.s_position` | S-Position | contextual | planned | score | — | — | — | navmesh, human_data |
| `rating.s_impact` | S-Impact | probabilistic | planned | score | — | — | — | round_model |

## Visée

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `aim.shots` | Tirs | direct | tested | count | sum | `Σ shots` | — | — |
| `aim.accuracy` | Précision | derived | tested | proportion | ratio | `Σ enemy hits / Σ shots` | shots (200) | — |
| `aim.head_hit_rate` | Touches à la tête | derived | tested | proportion | ratio | `Σ head hits / Σ enemy hits` | hits (100) | — |
| `aim.hit_groups` | Zones touchées | direct | tested | count | sum | `Σ enemy hits, by group` | — | — |
| `aim.first_bullet_accuracy` | Précision de la première balle | derived | tested | proportion | ratio | `first-bullet enemy hits / first bullets` | first bullets (100) | — |
| `aim.damage_per_hit` | Dégâts par touche | derived | tested | ratio | ratio | `Σ weapon damage / Σ enemy hits` | hits (100) | — |
| `aim.time_to_shot` | Délai avant le premier tir | contextual | experimental | milliseconds | median | `median(t_first_shot − t_sighting)` | sightings with a shot (30) | sighting_gap = 0.5 s ; reaction_window = 1.5 s |
| `aim.shot_response_rate` | Apparitions suivies d'un tir | contextual | experimental | proportion | ratio | `sightings with a shot / sightings in front` | sightings (30) | reaction_window = 1.5 s |
| `aim.time_to_damage` | Délai avant les premiers dégâts | contextual | experimental | milliseconds | median | `median(t_first_damage − t_sighting)` | sightings with damage (30) | sighting_gap = 0.5 s ; reaction_window = 1.5 s |
| `aim.damage_response_rate` | Apparitions converties en dégâts | contextual | experimental | proportion | ratio | `sightings with damage / sightings in front` | sightings (30) | — |
| `aim.time_to_kill` | Temps pour tuer | derived | planned | milliseconds | — | — | — | visibility_engine |
| `aim.acquisition_time` | Temps d'acquisition | contextual | planned | milliseconds | — | — | — | aim_trajectory, visibility_engine |
| `aim.target_switch_time` | Changement de cible | contextual | planned | milliseconds | — | — | — | aim_trajectory, duel_engine |
| `aim.min_hitbox_error` | Erreur vers la hitbox visible | derived | planned | degrees | — | — | — | visibility_engine |
| `aim.angular_size` | Taille angulaire de la cible | derived | planned | degrees | — | — | — | visibility_engine |
| `aim.flick_speed` | Vitesse de flick | derived | planned | degrees | — | — | — | aim_trajectory |
| `aim.flick_accuracy` | Précision des flicks | derived | planned | proportion | — | — | — | aim_trajectory |
| `aim.overshoot` | Dépassement | derived | planned | degrees | — | — | — | aim_trajectory |
| `aim.undershoot` | Sous-visée | derived | planned | degrees | — | — | — | aim_trajectory |
| `aim.correction_count` | Corrections | derived | planned | count | — | — | — | aim_trajectory |
| `aim.path_efficiency` | Efficacité de trajectoire de visée | derived | planned | proportion | — | — | — | aim_trajectory |
| `aim.tracking_rms_error` | Erreur RMS de tracking | derived | planned | degrees | — | — | — | aim_trajectory, visibility_engine |
| `aim.tracking_lag` | Retard de tracking | derived | planned | milliseconds | — | — | — | aim_trajectory |
| `aim.time_on_target` | Temps sur la cible | derived | planned | proportion | — | — | — | aim_trajectory, visibility_engine |

## Placement du viseur

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `crosshair.sightings` | Apparitions d'adversaires | derived | tested | count | sum | `Σ sightings` | — | sighting_gap = 0.5 s |
| `crosshair.error` | Erreur de placement | derived | tested | degrees | median | `median(angle(view, eye_enemy − eye_self))` | sightings (30) | — |
| `crosshair.preaim_rate` | Pré-visée | contextual | experimental | proportion | ratio | `sightings with error ≤ 5° / sightings in front` | sightings (30) | preaim = 5° |
| `crosshair.pitch_error` | Erreur verticale | derived | tested | degrees | median | `median(pitch_view − pitch_target)` | sightings (30) | — |
| `crosshair.yaw_error` | Erreur horizontale | derived | tested | degrees | median | `median(\|wrap(yaw_target − yaw_view)\|)` | sightings (30) | — |
| `crosshair.too_high_rate` | Viseur trop haut | contextual | experimental | proportion | ratio | `sightings with pitch error > 2° / sightings in front` | sightings (30) | height_tolerance = 2° |
| `crosshair.too_low_rate` | Viseur trop bas | contextual | experimental | proportion | ratio | `sightings with pitch error < −2° / sightings in front` | sightings (30) | height_tolerance = 2° |
| `crosshair.angle_readiness` | Préparation des angles | contextual | planned | proportion | — | — | — | navmesh, information_state |
| `crosshair.relevant_angle_coverage` | Couverture des angles pertinents | contextual | planned | proportion | — | — | — | navmesh, information_state |
| `crosshair.unnecessary_movement` | Mouvements de visée inutiles | contextual | planned | degrees | — | — | — | aim_trajectory, information_state |

## Recul et spray

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `recoil.spray_accuracy` | Précision en spray | derived | tested | proportion | ratio | `enemy hits of rank ≥ 2 / shots of rank ≥ 2` | shots (200) | — |
| `recoil.spray_share` | Part des tirs en spray | derived | tested | proportion | ratio | `shots of rank ≥ 2 / Σ shots` | shots (200) | — |
| `recoil.residual_error` | Erreur résiduelle de recul | derived | planned | degrees | — | — | — | recoil_decomposition |
| `recoil.vertical_control` | Contrôle vertical | derived | planned | degrees | — | — | — | recoil_decomposition |
| `recoil.horizontal_control` | Contrôle horizontal | derived | planned | degrees | — | — | — | recoil_decomposition |
| `recoil.overcompensation_rate` | Surcompensation | derived | planned | proportion | — | — | — | recoil_decomposition |
| `recoil.spray_transfer_time` | Transfert de spray | derived | planned | milliseconds | — | — | — | recoil_decomposition, duel_engine |
| `recoil.unnecessary_bullets` | Balles inutiles | contextual | planned | per_round | — | — | — | duel_engine |

## Déplacement

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `movement.counter_strafe_rate` | Contre-strafe | contextual | experimental | proportion | ratio | `counter-strafed shots / (counter-strafed + stopped shots)` | shots after a stop (50) | stop_window = 0.3 s ; accurate_speed = accurate_fraction × max_speed (weapon) |
| `movement.moving_shot_rate` | Tirs en mouvement | derived | tested | proportion | ratio | `(moving + air shots) / Σ shots` | shots (200) | — |
| `movement.accurate_speed_rate` | Tirs à vitesse précise | derived | tested | proportion | ratio | `shots at accurate speed / Σ shots` | shots (200) | — |
| `movement.speed_at_shot` | Vitesse au tir | direct | tested | speed | ratio | `Σ speed at shot / Σ shots` | shots (200) | — |
| `movement.stop_to_shot` | Délai arrêt → tir | derived | tested | milliseconds | ratio | `Σ stop time / shots after a stop` | shots after a stop (50) | stop_window = 0.3 s |
| `movement.distance_per_round` | Distance par round | direct | tested | distance | ratio | `Σ distance / Σ rounds` | rounds (50) | — |
| `movement.still_share` | Temps immobile | derived | tested | proportion | ratio | `seconds in state / seconds alive` | seconds alive (60) | still_speed = 10 u/s |
| `movement.walk_share` | Temps en marche | derived | tested | proportion | ratio | `seconds in state / seconds alive` | seconds alive (60) | still_speed = 10 u/s |
| `movement.run_share` | Temps en course | derived | tested | proportion | ratio | `seconds in state / seconds alive` | seconds alive (60) | still_speed = 10 u/s |
| `movement.crouch_share` | Temps accroupi | derived | tested | proportion | ratio | `seconds in state / seconds alive` | seconds alive (60) | still_speed = 10 u/s |
| `movement.air_share` | Temps en l'air | derived | tested | proportion | ratio | `seconds in state / seconds alive` | seconds alive (60) | still_speed = 10 u/s |
| `movement.blind_share` | Temps aveuglé | derived | tested | proportion | ratio | `seconds in state / seconds alive` | seconds alive (60) | blind_alpha = 0.5 |
| `movement.white_share` | Temps écran blanc | derived | tested | proportion | ratio | `seconds in state / seconds alive` | seconds alive (60) | white_alpha = 0.95 |
| `movement.counter_strafe_timing` | Timing du contre-strafe | derived | planned | milliseconds | — | — | — | aim_trajectory |
| `movement.peek_exposure` | Exposition au peek | derived | planned | milliseconds | — | — | — | visibility_engine |
| `movement.path_efficiency` | Efficacité des trajets | contextual | planned | proportion | — | — | — | navmesh |
| `movement.predictability` | Prévisibilité des déplacements | contextual | planned | proportion | — | — | — | navmesh, human_data |

## Duels

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `duels.win_rate` | Duels gagnés | contextual | experimental | proportion | ratio | `won / (won + lost)` | decided duels (30) | duel_window = 3 s |
| `duels.seen_first_conversion` | Avantage de vue converti | contextual | experimental | proportion | ratio | `seen-first won / seen-first decided` | decided duels (20) | — |
| `duels.expected_wins` | Duels attendus (xD) | probabilistic | planned | count | — | — | — | duel_engine, duel_model |
| `duels.wins_above_expected` | Duels au-dessus de l'attendu | probabilistic | planned | count | — | — | — | duel_engine, duel_model |
| `duels.favorable_conversion` | Conversion des duels favorables | probabilistic | planned | proportion | — | — | — | duel_model |
| `duels.unfavorable_conversion` | Conversion des duels défavorables | probabilistic | planned | proportion | — | — | — | duel_model |
| `duels.selection_quality` | Choix des duels | probabilistic | planned | score | — | — | — | duel_model |

## Ouvertures

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `opening.attempt_rate` | Ouvertures tentées | direct | tested | proportion | ratio | `(opening kills + opening deaths) / Σ rounds` | rounds (50) | — |
| `opening.success_rate` | Ouvertures gagnées | direct | tested | proportion | ratio | `opening kills / (opening kills + opening deaths)` | openings (20) | — |
| `opening.kills` | Kills d'ouverture | direct | tested | count | sum | `Σ opening kills` | — | — |
| `opening.deaths` | Morts d'ouverture | direct | tested | count | sum | `Σ opening deaths` | — | — |

## Trades

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `trading.trade_kills_per_round` | Trades par round | contextual | tested | per_round | ratio | `Σ trade kills / Σ rounds` | rounds (50) | trade_window = 5 s |
| `trading.traded_death_rate` | Morts vengées | contextual | tested | proportion | ratio | `Σ traded deaths / Σ deaths` | deaths (30) | trade_window = 5 s |
| `trading.opportunities` | Occasions de trade | contextual | planned | count | — | — | — | navmesh, visibility_engine |
| `trading.attempt_rate` | Tentatives de trade | contextual | planned | proportion | — | — | — | navmesh, visibility_engine |
| `trading.reaction_time` | Réaction au trade | contextual | planned | milliseconds | — | — | — | navmesh |
| `trading.tradeable_death_rate` | Morts tradables | contextual | planned | proportion | — | — | — | navmesh, visibility_engine |

## Clutchs

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `clutch.attempts` | Clutchs joués | direct | tested | count | sum | `Σ clutch episodes` | — | — |
| `clutch.win_rate` | Clutchs gagnés | direct | tested | proportion | ratio | `Σ clutches won / Σ clutch episodes` | clutches (20) | — |
| `clutch.expected_winrate` | Clutch attendu (xC) | probabilistic | planned | proportion | — | — | — | round_model |
| `clutch.above_expected` | Clutchs au-dessus de l'attendu | probabilistic | planned | count | — | — | — | round_model |

## Contexte des kills

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `kills.through_smoke_share` | Kills à travers une smoke | derived | tested | proportion | ratio | `kills through smoke / Σ kills` | kills (20) | — |
| `kills.while_blind_share` | Kills en étant aveuglé | derived | tested | proportion | ratio | `kills while blind / Σ kills` | kills (20) | blind_alpha = 0.5 |
| `kills.blind_victim_share` | Kills sur victime aveuglée | derived | tested | proportion | ratio | `kills on blind victims / Σ kills` | kills (20) | blind_alpha = 0.5 |
| `kills.airborne_share` | Kills en l'air | derived | tested | proportion | ratio | `airborne kills / Σ kills` | kills (20) | — |
| `kills.crouched_share` | Kills accroupi | derived | tested | proportion | ratio | `crouched kills / Σ kills` | kills (20) | — |
| `kills.moving_share` | Kills en mouvement | derived | tested | proportion | ratio | `moving kills / Σ kills` | kills (20) | — |
| `kills.wallbang_share` | Kills à travers un mur | derived | tested | proportion | ratio | `wallbang kills / Σ kills` | kills (20) | — |
| `kills.close_share` | Kills à courte distance | derived | tested | proportion | ratio | `kills < 500 u / Σ kills` | kills (20) | close < 500 u |
| `kills.mid_share` | Kills à moyenne distance | derived | tested | proportion | ratio | `kills in [500, 1500) u / Σ kills` | kills (20) | close < 500 u ; long ≥ 1500 u |
| `kills.long_share` | Kills à longue distance | derived | tested | proportion | ratio | `kills ≥ 1500 u / Σ kills` | kills (20) | long ≥ 1500 u |

## Armes

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `weapons.kill_share` | Répartition des kills par arme | direct | tested | proportion | ratio | `kills with weapon / Σ kills` | kills (20) | — |
| `weapons.shot_share` | Répartition des tirs par arme | direct | tested | proportion | ratio | `shots with weapon / Σ shots` | shots (200) | — |

## Positionnement

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `positioning.exposure` | Exposition | contextual | planned | score | — | — | — | navmesh, visibility_engine |
| `positioning.cover_availability` | Couverture disponible | contextual | planned | proportion | — | — | — | navmesh |
| `positioning.isolation_time` | Temps isolé | contextual | planned | seconds | — | — | — | navmesh |
| `positioning.tradeability` | Tradabilité | contextual | planned | proportion | — | — | — | navmesh, visibility_engine |
| `positioning.crossfire_quality` | Qualité des crossfires | contextual | planned | score | — | — | — | navmesh, visibility_engine |
| `positioning.overextension` | Surextension | contextual | planned | proportion | — | — | — | navmesh, information_state |

## Création d'espace

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `space.created` | Espace créé | contextual | planned | score | — | — | — | navmesh, information_state |
| `space.secured` | Espace sécurisé | contextual | planned | score | — | — | — | navmesh |
| `space.territory_progression` | Progression territoriale | contextual | planned | score | — | — | — | navmesh |

## Utilitaires

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `utility.thrown_per_round` | Grenades lancées par round | direct | tested | per_round | ratio | `Σ grenades thrown / Σ rounds` | rounds (50) | — |
| `utility.damage_per_round` | Dégâts d'utilitaires par round | direct | tested | per_round | ratio | `Σ utility damage / Σ rounds` | rounds (50) | — |
| `utility.enemies_flashed_per_round` | Adversaires aveuglés par round | direct | tested | per_round | ratio | `Σ enemies flashed / Σ rounds` | rounds (50) | — |
| `utility.blind_time_per_flash` | Aveuglement par flash | derived | tested | seconds | ratio | `Σ enemy blind seconds / flashes thrown` | flashes (20) | — |
| `utility.flash_assists` | Assistances flash | contextual | tested | count | sum | `Σ flash assists` | — | blind_alpha = 0.5 (victim's flash opacity at the kill) |
| `utility.teammates_flashed_per_round` | Coéquipiers aveuglés par round | direct | tested | per_round | ratio | `Σ teammates flashed / Σ rounds` | rounds (50) | — |
| `utility.unused_value_per_death` | Utilitaires perdus à la mort | derived | tested | credits | ratio | `Σ grenade value at death / Σ deaths` | deaths (30) | — |
| `utility.smoke_coverage` | Lignes bloquées par smoke | contextual | planned | seconds | — | — | — | visibility_engine, navmesh |
| `utility.flash_conversion` | Conversion des flashs | contextual | planned | proportion | — | — | — | duel_engine |
| `utility.overlap` | Utilitaires redondants | contextual | planned | proportion | — | — | — | visibility_engine |

## Économie

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `economy.spent_per_round` | Dépenses par round | direct | tested | credits | ratio | `Σ spent / Σ rounds` | rounds (50) | — |
| `economy.equipment_per_round` | Équipement engagé par round | direct | tested | credits | ratio | `Σ equipment value / Σ rounds` | rounds (50) | — |
| `economy.damage_per_1000` | Dégâts pour 1 000 crédits | derived | tested | ratio | ratio | `Σ damage / (Σ equipment value / 1000)` | rounds (50) | — |
| `economy.value_ratio` | Valeur tuée / perdue | derived | tested | ratio | ratio | `Σ value killed / Σ value lost` | deaths (30) | — |
| `economy.buy_share` | Types d'achat | contextual | tested | proportion | ratio | `rounds of buy type / Σ rounds` | rounds (50) | eco < helmet + armor ; full ≥ rifle + helmet + armor |
| `economy.kpr_by_buy` | Kills par round selon l'achat | derived | tested | per_round | ratio | `Σ kills in buy type / rounds of buy type` | rounds (50) | — |
| `economy.adr_by_buy` | ADR par type d'achat | derived | tested | per_round | ratio | `Σ damage in buy type / rounds of buy type` | rounds (50) | — |
| `economy.purchase_decision_quality` | Qualité des achats | counterfactual | planned | score | — | — | — | round_model, human_data |
| `economy.upset_rate` | Victoires à désavantage économique | probabilistic | planned | proportion | — | — | — | round_model |

## Jeu collectif

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `teamplay.interference_score` | Interférence entre alliés (TIS) | contextual | planned | score | — | — | — | navmesh, visibility_engine |
| `teamplay.synergy` | Synergie | probabilistic | planned | score | — | — | — | human_data |
| `teamplay.ping_accuracy` | Précision des pings | contextual | planned | proportion | — | — | — | comms_events |

## Vigilance

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `awareness.unaddressed_threats` | Menaces visibles non traitées | contextual | planned | per_round | — | — | — | visibility_engine, information_state |
| `awareness.audio_cue_response` | Réaction aux sons | contextual | planned | milliseconds | — | — | — | information_state |

## Décisions

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `decision.rotation_timing` | Timing des rotations | contextual | planned | seconds | — | — | — | navmesh, information_state |
| `decision.regret` | Regret décisionnel | counterfactual | planned | score | — | — | — | round_model, information_state, human_data |

## Impact sur la victoire

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `impact.wpa` | Probabilité de victoire ajoutée (WPA) | probabilistic | planned | score | — | — | — | round_model |
| `impact.kill_value` | Valeur des kills | probabilistic | planned | score | — | — | — | round_model |
| `impact.death_cost` | Coût des morts | probabilistic | planned | score | — | — | — | round_model |
| `impact.high_leverage` | Impact dans les moments décisifs | probabilistic | planned | score | — | — | — | round_model |

## Objectif

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `objective.plant_rate` | Poses de bombe | direct | planned | proportion | — | — | — | history |
| `objective.defuse_rate` | Désamorçages | direct | planned | proportion | — | — | — | history |

## Analyse des morts

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `death.primary_cause` | Causes de mort | contextual | planned | proportion | — | — | — | duel_engine, annotated_data |

## Adaptabilité

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `adapt.position_diversity` | Diversité des positions | derived | planned | proportion | — | — | — | navmesh |
| `adapt.predictability` | Prévisibilité tactique | probabilistic | planned | proportion | — | — | — | navmesh, human_data |

## Progression

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `progression.skill_growth` | Vitesse de progression | derived | planned | score | — | — | — | history, human_data |
| `progression.training_transfer` | Transfert de l'entraînement | derived | planned | score | — | — | — | history, human_data |

## Technique

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `technical.fps_p1_low` | FPS 1 % low | direct | planned | count | — | — | — | client_telemetry |
| `technical.frametime_p99` | Frametime P99 | direct | planned | milliseconds | — | — | — | client_telemetry |
| `technical.ping` | Ping | direct | planned | milliseconds | — | — | — | client_telemetry |
| `technical.packet_loss` | Perte de paquets | direct | planned | proportion | — | — | — | client_telemetry |

