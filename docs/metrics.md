# Registre des métriques

Fichier généré par `tests/registry.rs` depuis `crates/ps-analytics/src/registry.rs` : ne pas modifier à la main (`UPDATE_DOCS=1 cargo test --release --test registry`).

Catalogue v1, analyse v4. **314** métriques déclarées : **82** testées, **173** expérimentales, **28** en attente de données, **31** prévues (non calculées).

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
| `general.alive_share` | Temps en vie | direct | experimental | proportion | ratio | `Σ time alive / Σ live round time` | rounds (20) | — |
| `general.first_contact_time` | Premier contact | direct | experimental | seconds | median | `median(first engagement − t_live)` | rounds (10) | — |

## Ratings

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `rating.s_rating` | S-Rating 0.1 | derived | experimental | score | ratio | `Σ(rating × rounds) / Σ rounds (see docs/s-rating.md)` | rounds (100) | — |
| `rating.s_aim` | S-Aim | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_position` | S-Position | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_impact` | S-Impact | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_movement` | S-Movement | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_decision` | S-Decision | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_space` | S-Space | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_team` | S-Team | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_awareness` | S-Awareness | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_utility` | S-Utility | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_economy` | S-Economy | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_adapt` | S-Adapt | derived | experimental | score | ratio | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` | rounds (10) | docs/s-scores.md ; min_components = 2 ; min_sample = 5 |
| `rating.s_rating_v2` | S-Rating 0.2 | derived | experimental | score | ratio | `Σ wᵢ · 2xᵢ/(xᵢ + refᵢ), shrunk (n·S + 10)/(n + 10)` | rounds (10) | docs/s-rating.md |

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
| `aim.time_to_kill` | Temps jusqu'au kill | derived | experimental | milliseconds | survival_median | `KM median(kill tick − exposure start)` | engagements (30) | — |
| `aim.acquisition_time` | Temps d'acquisition | derived | experimental | milliseconds | survival_median | `KM median(first on-hitbox tick − exposure start)` | engagements (30) | — |
| `aim.target_switch_time` | Changement de cible | derived | experimental | milliseconds | survival_median | `KM median(next on-hitbox tick − kill tick)` | kills with another enemy in sight (10) | — |
| `aim.min_hitbox_error` | Erreur vers la hitbox visible | derived | planned | degrees | — | — | — | visibility_engine |
| `aim.angular_size` | Taille angulaire de la cible | derived | planned | degrees | — | — | — | visibility_engine |
| `aim.flick_speed` | Vitesse des flicks | derived | experimental | degrees | median | `median(peak ω)` | flicks (20) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.flick_accuracy` | Précision des flicks | derived | experimental | proportion | ratio | `flicks ending on a hitbox / flicks` | flicks (20) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.overshoot` | Dépassement | derived | experimental | degrees | median | `median((r − 1) · amplitude), r > 1` | overshooting flicks (10) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.undershoot` | Arrêt court | derived | experimental | degrees | median | `median((1 − r) · amplitude), r < 1` | undershooting flicks (10) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.correction_count` | Micro-ajustements | derived | experimental | ratio | ratio | `direction changes / seconds on target` | seconds on target (10) | micro_speed = 5–120 °/s |
| `aim.path_efficiency` | Efficacité du trajet | derived | experimental | proportion | median | `median(initial error / Σ\|Δview\| until acquisition)` | acquisitions (20) | — |
| `aim.tracking_rms_error` | Erreur de suivi (RMS) | derived | experimental | degrees | median | `median over segments(√mean(error²))` | tracking segments (10) | track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks |
| `aim.tracking_lag` | Retard de suivi | derived | experimental | milliseconds | median | `median(argmin_lag mean \|view(t+lag) − target(t)\|²)` | tracking segments (10) | track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks |
| `aim.time_on_target` | Temps sur la cible | derived | experimental | proportion | ratio | `ticks on a hitbox / visible ticks` | visible seconds (30) | — |
| `aim.engagements` | Engagements | direct | experimental | count | sum | `Σ exposures` | engagements (0) | — |
| `aim.engagement_kill_rate` | Engagements gagnés | derived | experimental | proportion | ratio | `engagements with kill / engagements` | engagements (30) | — |
| `aim.engagement_hit_rate` | Engagements avec touche | derived | experimental | proportion | ratio | `engagements with a hit / engagements` | engagements (30) | — |
| `aim.engagement_silent_rate` | Engagements sans tir | derived | experimental | proportion | ratio | `engagements without shot / engagements` | engagements (30) | — |
| `aim.first_shot_hit_rate` | Premier tir au but | derived | experimental | proportion | ratio | `first shot hits / engagements with a shot` | engagements with a shot (30) | — |
| `aim.flick_head_rate` | Flicks à la tête | derived | experimental | proportion | ratio | `flicks ending on the head / flicks` | flicks (20) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.flick_rate` | Flicks par engagement | derived | experimental | ratio | ratio | `flicks / engagements` | engagements (30) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.flick_amplitude` | Amplitude des flicks | derived | experimental | degrees | median | `median(error at flick start)` | flicks (20) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.flick_duration` | Durée des flicks | derived | experimental | milliseconds | median | `median(flick ticks × 1000 / tick rate)` | flicks (20) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.flick_end_error` | Erreur en fin de flick | derived | experimental | degrees | median | `median(error at flick end)` | flicks (20) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.flick_overshoot_rate` | Flicks qui dépassent | derived | experimental | proportion | ratio | `overshooting flicks / flicks` | flicks (20) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.flick_undershoot_rate` | Flicks trop courts | derived | experimental | proportion | ratio | `undershooting flicks / flicks` | flicks (20) | flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % |
| `aim.tracking_time` | Temps de suivi | derived | experimental | seconds | sum | `Σ segment ticks / tick rate` | — | track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks |
| `aim.tracking_on_target` | Suivi sur la cible | derived | experimental | proportion | ratio | `Σ on-hitbox ticks / Σ segment ticks` | tracking seconds (10) | track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks |
| `aim.tracked_target_speed` | Vitesse des cibles suivies | derived | experimental | degrees | median | `median(mean target ω)` | tracking segments (10) | track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks |
| `aim.reacquisition_rate` | Réacquisitions | derived | experimental | ratio | ratio | `reacquisitions / engagements` | engagements (30) | reacquire_gap = 4 ticks |
| `aim.reacquisition_time` | Temps de réacquisition | derived | experimental | milliseconds | median | `median(off-target ticks)` | reacquisitions (10) | reacquire_gap = 4 ticks |
| `aim.shot_aim_error` | Erreur de visée au tir | derived | experimental | degrees | median | `median(atan2(\|v×t\|, v·t))` | shots at a visible enemy (30) | — |
| `aim.shot_total_error` | Erreur totale au tir | derived | experimental | degrees | median | `median(angle(bullet, head))` | shots at a visible enemy (30) | — |
| `aim.spread_offset` | Dispersion subie | derived | experimental | degrees | median | `median(\|spread offset\|)` | shots at a visible enemy (30) | — |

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
| `crosshair.head_level_time` | Viseur sur la tête | derived | experimental | proportion | ratio | `ticks on the head hitbox / visible ticks` | visible seconds (30) | — |

## Recul et spray

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `recoil.spray_accuracy` | Précision en spray | derived | tested | proportion | ratio | `enemy hits of rank ≥ 2 / shots of rank ≥ 2` | shots (200) | — |
| `recoil.spray_share` | Part des tirs en spray | derived | tested | proportion | ratio | `shots of rank ≥ 2 / Σ shots` | shots (200) | — |
| `recoil.residual_error` | Erreur résiduelle de rafale | derived | experimental | degrees | median | `median(angle(view + recoil, head) \| bullet ≥ 2)` | spray bullets at a visible enemy (30) | — |
| `recoil.vertical_control` | Contrôle vertical | derived | experimental | degrees | median | `median(\|Δpitch + recoil pitch\|)` | spray bullets (30) | recoil_min = 0.5° |
| `recoil.horizontal_control` | Contrôle horizontal | derived | experimental | degrees | median | `median(\|Δyaw + recoil yaw\|)` | spray bullets (30) | recoil_min = 0.5° |
| `recoil.overcompensation_rate` | Surcompensation | derived | experimental | proportion | ratio | `bullets with −Δpitch > 1.25 · recoil / bullets` | spray bullets (30) | overcompensation = 125 % |
| `recoil.spray_transfer_time` | Temps de transfert | derived | experimental | milliseconds | median | `median(t(hit B) − t(hit A))` | spray transfers (5) | — |
| `recoil.unnecessary_bullets` | Balles inutiles | derived | experimental | ratio | ratio | `misses after the kill / kills in sprays` | kills (20) | — |
| `recoil.first_bullet_aim_error` | Visée de la première balle | derived | experimental | degrees | median | `median(aim error \| bullet 1)` | first bullets at a visible enemy (20) | — |
| `recoil.uncompensated_error` | Erreur sans compensation | derived | experimental | degrees | median | `median(angle(view₁ + recoil, head))` | spray bullets at a visible enemy (30) | — |
| `recoil.compensation` | Compensation du recul | derived | experimental | score | ratio | `Σ clip(1 − residual / uncompensated) / bullets` | spray bullets (30) | recoil_min = 0.5° |
| `recoil.spray_transfer_rate` | Transferts de rafale | derived | experimental | proportion | ratio | `sprays hitting ≥ 2 enemies / sprays with a hit` | sprays with a hit (20) | — |
| `recoil.spray_length` | Longueur des rafales | derived | experimental | count | median | `median(bullets per spray)` | sprays (30) | — |
| `recoil.spray_kill_rate` | Rafales décisives | derived | experimental | proportion | ratio | `sprays ≥ 3 with a kill / sprays ≥ 3` | sprays ≥ 3 bullets (20) | — |
| `recoil.burst_rate` | Tirs en burst | derived | experimental | proportion | ratio | `sprays of 2–4 / sprays` | sprays (30) | — |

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
| `movement.counter_strafe_timing` | Timing du contre-strafe | derived | experimental | milliseconds | median | `median(stop_ms \| counter-strafe)` | counter-strafed shots (20) | stop_window = 0.3 s |
| `movement.peek_exposure` | Exposition au peek | derived | planned | milliseconds | — | — | — | visibility_engine |
| `movement.path_efficiency` | Efficacité des trajets | contextual | planned | proportion | — | — | — | navmesh |
| `movement.predictability` | Prévisibilité des déplacements | contextual | planned | proportion | — | — | — | navmesh, human_data |
| `movement.speed_at_death` | Vitesse à la mort | derived | experimental | speed | median | `median(\|Δpos\| / Δt)` | deaths (20) | — |
| `movement.jumps_per_round` | Sauts par round | direct | experimental | per_round | ratio | `ground → air transitions / rounds` | rounds (20) | — |

## Duels

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `duels.win_rate` | Duels gagnés | contextual | experimental | proportion | ratio | `won / (won + lost)` | decided duels (30) | duel_window = 3 s |
| `duels.seen_first_conversion` | Avantage de vue converti | contextual | experimental | proportion | ratio | `seen-first won / seen-first decided` | decided duels (20) | — |
| `duels.expected_wins` | Duels attendus (xD) | probabilistic | needs_data | count | sum | `Σ xD` | — | model = duel ; duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.wins_above_expected` | Duels au-dessus de l'attendu (DAE) | probabilistic | needs_data | count | sum | `Σ won − Σ xD` | — | model = duel ; duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.favorable_conversion` | Conversion des duels favorables | probabilistic | needs_data | proportion | ratio | `won / decided \| xD ≥ 0.6` | favorable duels (10) | model = duel |
| `duels.unfavorable_conversion` | Duels défavorables gagnés | probabilistic | needs_data | proportion | ratio | `won / decided \| xD ≤ 0.4` | unfavorable duels (10) | model = duel |
| `duels.selection_quality` | Choix des duels | probabilistic | needs_data | proportion | ratio | `Σ xD(peeked) / peeked` | peeked duels (10) | model = duel |
| `duels.count` | Duels | contextual | experimental | count | sum | `Σ duels` | — | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.decided_rate` | Duels décidés | contextual | experimental | proportion | ratio | `decided / duels` | duels (20) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.mutual_rate` | Duels mutuels | contextual | experimental | proportion | ratio | `mutual / duels` | duels (20) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.peek_rate` | Duels pris en peek | contextual | experimental | proportion | ratio | `peeked / duels` | duels (20) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.peek_win_rate` | Victoire en peek | contextual | experimental | proportion | ratio | `peeked won / peeked decided` | peeked duels (10) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.hold_win_rate` | Victoire en tenue d'angle | contextual | experimental | proportion | ratio | `held won / held decided` | held duels (10) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.distance` | Distance des duels | derived | experimental | distance | median | `median(distance at start)` | duels (20) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.underdog_weapon_win_rate` | Victoire avec arme inférieure | contextual | experimental | proportion | ratio | `won / decided \| Δweapon ≤ −1000` | duels (10) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.health_disadvantage_win_rate` | Victoire avec moins de vie | contextual | experimental | proportion | ratio | `won / decided \| Δhealth ≤ −30` | duels (10) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.first_sight_rate` | Vu en premier | contextual | experimental | proportion | ratio | `duels seen first / duels` | duels (20) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.reaction_advantage` | Avance de vue | contextual | experimental | milliseconds | median | `median(t(enemy sees) − t(player sees)) > 0` | duels seen first (10) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.first_damage_conversion` | Conversion du premier dégât | contextual | experimental | proportion | ratio | `duels won after own first damage / decided duels with own first damage` | duels (15) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.decision_time` | Durée des duels | direct | experimental | milliseconds | median | `median(t_decided − t_start)` | duels (15) | duel_window = 3 s ; peek_speed = 135 u/s |
| `duels.difficulty` | Difficulté des duels | probabilistic | needs_data | proportion | ratio | `Σ (1 − xD) / decided` | decided duels (10) | model = duel |
| `duels.execution_quality` | Exécution des duels | probabilistic | needs_data | score | ratio | `(wins − Σ xD) / decided` | decided duels (10) | model = duel |
| `duels.lost_advantage_rate` | Avantages perdus | probabilistic | needs_data | proportion | ratio | `lost with xD ≥ 0.6 / duels with xD ≥ 0.6` | favourable duels (10) | model = duel ; favorable = 0.6 |

## Ouvertures

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `opening.attempt_rate` | Ouvertures tentées | direct | tested | proportion | ratio | `(opening kills + opening deaths) / Σ rounds` | rounds (50) | — |
| `opening.success_rate` | Ouvertures gagnées | direct | tested | proportion | ratio | `opening kills / (opening kills + opening deaths)` | openings (20) | — |
| `opening.kills` | Kills d'ouverture | direct | tested | count | sum | `Σ opening kills` | — | — |
| `opening.deaths` | Morts d'ouverture | direct | tested | count | sum | `Σ opening deaths` | — | — |
| `opening.traded_rate` | Morts d'ouverture vengées | direct | experimental | proportion | ratio | `traded opening deaths / opening deaths` | rounds (10) | trade_window = 5 s |
| `opening.timing` | Moment des ouvertures | direct | experimental | seconds | median | `median(t_first_kill − t_live)` | rounds (10) | — |

## Trades

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `trading.trade_kills_per_round` | Trades par round | contextual | tested | per_round | ratio | `Σ trade kills / Σ rounds` | rounds (50) | trade_window = 5 s |
| `trading.traded_death_rate` | Morts vengées | contextual | tested | proportion | ratio | `Σ traded deaths / Σ deaths` | deaths (30) | trade_window = 5 s |
| `trading.opportunities` | Occasions d'échange | contextual | experimental | count | sum | `Σ opportunities` | — | window = −1 s … +2 s |
| `trading.attempt_rate` | Tentatives d'échange | contextual | experimental | proportion | ratio | `attempts / opportunities` | opportunities (10) | window = 2 s |
| `trading.reaction_time` | Réaction à l'échange | contextual | experimental | milliseconds | survival_median | `KM median(first shot at killer − death)` | opportunities (10) | window = 2 s |
| `trading.tradeable_death_rate` | Morts échangeables | contextual | experimental | proportion | ratio | `deaths with a teammate seeing the killer ≤ 2 s / deaths` | deaths (20) | trade_sight = 2 s |
| `trading.trader_distance` | Distance d'échange | direct | experimental | distance | median | `median(\|trader − traded death\|)` | trades (10) | trade_window = 5 s |

## Clutchs

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `clutch.attempts` | Clutchs joués | direct | tested | count | sum | `Σ clutch episodes` | — | — |
| `clutch.win_rate` | Clutchs gagnés | direct | tested | proportion | ratio | `Σ clutches won / Σ clutch episodes` | clutches (20) | — |
| `clutch.expected_winrate` | Clutchs attendus (xC) | probabilistic | needs_data | proportion | ratio | `Σ xC / clutches` | clutches (5) | model = win |
| `clutch.above_expected` | Clutchs au-dessus de l'attendu | probabilistic | needs_data | count | sum | `Σ won − Σ xC` | — | model = win |
| `clutch.pressure_aim_delta` | Visée sous pression | contextual | experimental | score | ratio | `Σ (hit − own accuracy outside) / pressure shots` | pressure shots (30) | — |
| `clutch.pressure_movement_delta` | Mouvement sous pression | contextual | experimental | score | ratio | `Σ (accurate − own share outside) / pressure shots` | pressure shots (30) | — |
| `clutch.pressure_decision_delta` | Décisions sous pression | contextual | experimental | score | ratio | `Σ (multi-exposed − own share outside) / pressure deaths` | pressure deaths (5) | — |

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
| `kills.time_in_round` | Moment des kills | direct | experimental | seconds | median | `median(t_kill − t_live)` | kills (15) | — |
| `kills.first_bullet_share` | Kills à la première balle | direct | experimental | proportion | ratio | `kills with recoil index 0 / kills with a shot at the kill tick` | kills (15) | — |
| `kills.one_hit_share` | Kills en un impact | direct | experimental | proportion | ratio | `kills with 1 damage event / kills with damage` | kills (15) | — |
| `kills.height_advantage_share` | Kills depuis une hauteur | contextual | experimental | proportion | ratio | `kills ≥ 64 u above / kills with both positions` | kills (15) | height_delta = 64 u |

## Armes

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `weapons.kill_share` | Répartition des kills par arme | direct | tested | proportion | ratio | `kills with weapon / Σ kills` | kills (20) | — |
| `weapons.shot_share` | Répartition des tirs par arme | direct | tested | proportion | ratio | `shots with weapon / Σ shots` | shots (200) | — |

## Positionnement

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `positioning.exposure` | Temps exposé | contextual | experimental | proportion | ratio | `seconds seen / seconds alive` | seconds alive (60) | — |
| `positioning.cover_availability` | Couverture disponible | contextual | planned | proportion | — | — | — | navmesh |
| `positioning.isolation_time` | Temps isolé | contextual | experimental | proportion | ratio | `seconds isolated / seconds alive` | seconds alive (60) | support_range = 800 u |
| `positioning.tradeability` | Tradabilité | contextual | planned | proportion | — | — | — | navmesh, visibility_engine |
| `positioning.crossfire_quality` | Morts couvertes | contextual | experimental | proportion | ratio | `deaths with cover ≤ 1 s / deaths` | deaths (20) | cover = 1 s |
| `positioning.overextension` | Surextension | contextual | planned | proportion | — | — | — | navmesh, information_state |
| `positioning.isolated_death_rate` | Morts isolées | contextual | experimental | proportion | ratio | `deaths isolated / deaths` | deaths (20) | support_range = 800 u |
| `positioning.multi_exposure_death_rate` | Morts face à plusieurs | contextual | experimental | proportion | ratio | `deaths seen by ≥ 2 / deaths` | deaths (20) | — |
| `positioning.teammate_distance_at_death` | Distance au coéquipier à la mort | derived | experimental | distance | median | `median(min distance)` | deaths (20) | — |
| `positioning.multi_exposure_time` | Temps exposé à plusieurs | contextual | experimental | proportion | ratio | `seconds seen by ≥ 2 / seconds alive` | seconds alive (60) | — |
| `positioning.lead_distance` | Avance sur l'équipe | derived | experimental | distance | ratio | `mean(d_self − mean_team d)` | matches (1) | — |
| `positioning.nearest_teammate_distance` | Distance au coéquipier le plus proche | direct | experimental | distance | median | `median(min \|p − teammate\|), 1 s` | rounds (10) | every = 1 s |

## Création d'espace

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `space.created` | Espace créé | contextual | planned | score | — | — | — | navmesh, information_state |
| `space.secured` | Espace sécurisé | contextual | planned | score | — | — | — | navmesh |
| `space.territory_progression` | Progression territoriale | contextual | planned | score | — | — | — | navmesh |
| `space.attention_time` | Attention attirée | contextual | experimental | seconds | ratio | `seconds seen by ≥ 2 / rounds` | rounds (30) | — |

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
| `utility.flash_conversion` | Flashs converties | contextual | experimental | proportion | ratio | `flashed enemies killed ≤ 2 s / enemies flashed` | enemies flashed (10) | window = 2 s |
| `utility.lineup_training_success` | Réussite des lineups à l'entraînement | direct | planned | proportion | — | — | — | training_attempts |
| `utility.lineups_mastered` | Lineups maîtrisés | derived | planned | count | — | — | — | training_attempts |
| `utility.overlap` | Fumées redondantes | contextual | experimental | proportion | ratio | `smokes inside an active teammate smoke / smokes` | smokes (10) | — |
| `utility.enemies_per_flash` | Ennemis par flash | direct | experimental | ratio | ratio | `enemies blinded / flashes thrown` | flashes (10) | — |
| `utility.self_flash_rate` | Auto-flashs | direct | experimental | proportion | ratio | `flashes blinding the thrower / flashes thrown` | flashes (10) | — |
| `utility.wasted_flash_rate` | Flashs sans effet | direct | experimental | proportion | ratio | `flashes with no enemy blinded / flashes thrown` | flashes (10) | — |
| `utility.smoke_time_per_round` | Fumée par round | direct | experimental | seconds | ratio | `Σ smoke duration / rounds` | rounds (20) | — |
| `utility.first_throw_time` | Premier utilitaire | direct | experimental | seconds | median | `median(first throw − t_live)` | rounds (10) | — |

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
| `economy.upset_rate` | Rounds gagnés en infériorité | direct | experimental | proportion | ratio | `won / rounds with Δequipment ≤ −1000` | disadvantaged rounds (10) | — |
| `economy.enemy_value_destroyed` | Valeur adverse détruite | direct | experimental | credits | ratio | `Σ victim value / rounds` | rounds (20) | — |
| `economy.value_at_death` | Valeur perdue à la mort | direct | experimental | credits | median | `median(own value at death)` | deaths (15) | — |
| `economy.save_rate` | Rounds sauvés | contextual | experimental | proportion | ratio | `rounds lost and survived / rounds lost` | rounds (20) | — |

## Jeu collectif

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `teamplay.interference_score` | Interférences avec l'équipe (TIS) | contextual | experimental | per_round | ratio | `Σ severity · (1 + consequence) / rounds` | rounds (30) | block = 40 u, 0.4 s ; redundant = 300 u, 10°, 2 s ; stack = 300 u, 2 s ; premature = 1.5 s, 1200 u |
| `teamplay.synergy` | Synergie | probabilistic | planned | score | — | — | — | human_data |
| `teamplay.ping_accuracy` | Précision des pings | contextual | planned | proportion | — | — | — | comms_events |
| `teamplay.bad_spacing_rate` | Mauvais espacement | contextual | experimental | per_round | ratio | `stacked double deaths (first victim) / rounds` | rounds (30) | stack = 300 u, 2 s |
| `teamplay.premature_exposure_rate` | Expositions prématurées | contextual | experimental | per_round | ratio | `deaths before a nearby teammate flash burst / rounds` | rounds (30) | premature = 1.5 s, 1200 u |
| `teamplay.line_of_fire_rate` | Tirs dans un coéquipier | direct | experimental | per_round | ratio | `teammate hits / rounds` | rounds (30) | — |
| `teamplay.body_block_time` | Blocages | contextual | experimental | seconds | ratio | `Σ block seconds / rounds` | rounds (30) | block = 40 u, 0.4 s |
| `teamplay.redundant_angle_time` | Angles redondants | contextual | experimental | seconds | ratio | `Σ redundant seconds / rounds` | rounds (30) | redundant = 300 u, 10°, 2 s |
| `teamplay.team_flash_consequence_rate` | Flashs alliées coûteuses | contextual | experimental | proportion | ratio | `team flashes followed by death ≤ 2 s / team flashes` | team flashes (5) | — |
| `teamplay.incident_consequence_rate` | Incidents suivis d'une mort | contextual | experimental | proportion | ratio | `incidents with death ≤ 2 s / incidents` | incidents (5) | — |
| `teamplay.cover_rate` | Couverture des coéquipiers | contextual | experimental | proportion | ratio | `covered teammate deaths / teammate deaths` | teammate deaths (20) | cover = 1 s |
| `teamplay.damage_contribution_rate` | Contribution aux kills de l'équipe | direct | experimental | proportion | ratio | `team kills of enemies damaged first / team kills of enemies` | kills (15) | — |

## Vigilance

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `awareness.unaddressed_threats` | Menaces ignorées | contextual | experimental | proportion | ratio | `deaths with an ignored threat / deaths` | deaths (20) | memory = 3 s ; team = 2 s ; sound = 1 s |
| `awareness.audio_cue_response` | Réaction aux sons | contextual | planned | milliseconds | — | — | — | information_state |
| `awareness.blindside_death_rate` | Morts prises à revers | contextual | experimental | proportion | ratio | `blindside deaths / deaths` | deaths (20) | memory = 3 s ; team = 2 s ; sound = 1 s |

## Décisions

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `decision.rotation_timing` | Timing des rotations | contextual | planned | seconds | — | — | — | navmesh, information_state |
| `decision.regret` | Regret décisionnel | counterfactual | planned | score | — | — | — | round_model, information_state, human_data |

## Impact sur la victoire

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `impact.wpa` | Probabilité de victoire ajoutée (WPA) | probabilistic | needs_data | score | sum | `Σ kill_value_shared + assist + objective + death_cost` | — | model = win |
| `impact.kill_value` | Valeur des kills | probabilistic | needs_data | score | sum | `Σ Δp(kill)` | — | model = win |
| `impact.death_cost` | Coût des morts | probabilistic | needs_data | score | sum | `−Σ Δp(death)` | — | model = win |
| `impact.high_leverage` | Actions à fort enjeu | probabilistic | needs_data | score | sum | `Σ Δp \| \|Δp\| ≥ 0.15` | — | model = win |
| `impact.wpa_per_round` | WPA par round | probabilistic | needs_data | per_round | ratio | `WPA / rounds` | rounds (50) | model = win |
| `impact.kill_value_shared` | Valeur des kills (partagée) | probabilistic | needs_data | score | sum | `Σ Δp(kill) · own damage / team damage` | — | model = win |
| `impact.assist_value` | Valeur des dégâts d'appui | probabilistic | needs_data | score | sum | `Σ Δp(teammate kill) · own damage / team damage` | — | model = win |
| `impact.objective_value` | Valeur des objectifs | probabilistic | needs_data | score | sum | `Σ Δp(plant, defuse)` | — | model = win |
| `impact.utility_value` | Valeur des flashs décisives | probabilistic | needs_data | score | sum | `Σ Δp(kill \| flash assist)` | — | model = win |
| `impact.positive_swing` | Variations positives | probabilistic | needs_data | score | sum | `Σ Δp > 0` | — | model = win |
| `impact.negative_swing` | Variations négatives | probabilistic | needs_data | score | sum | `Σ Δp < 0` | — | model = win |
| `impact.low_impact_kill_rate` | Kills à faible impact | probabilistic | needs_data | proportion | ratio | `kills with \|Δp\| < 0.05 / kills` | kills (20) | model = win |
| `impact.rounds_above_expected` | Rounds au-dessus de l'attendu (xR) | probabilistic | needs_data | score | sum | `Σ (won − xR)` | — | model = win |
| `impact.opening_value` | Valeur des ouvertures | probabilistic | needs_data | score | sum | `Σ Δp(opening kill)` | — | model = win |
| `impact.space_value` | Valeur de l'espace créé | probabilistic | needs_data | score | sum | `Σ Δp(teammate kill \| victim damaged the player in 3 s) / players concerned` | — | model = win ; space_window = 3 s |
| `impact.economic_value` | Valeur économique | probabilistic | needs_data | score | sum | `Σ rounds [p(side) − p(side \| equipment − player's)]` | — | model = win |
| `impact.team_enablement` | Valeur pour l'équipe | probabilistic | needs_data | score | sum | `assist_value + utility_value + space_value` | — | model = win |
| `impact.contribution_above_expected` | Contribution au-dessus du lobby | probabilistic | needs_data | score | ratio | `(Σ net − rounds · lobby mean net per round) / rounds` | rounds (10) | model = win |
| `impact.round_win_with_kill` | Rounds gagnés avec un kill | contextual | experimental | proportion | ratio | `rounds won with ≥ 1 kill / rounds with ≥ 1 kill` | rounds (20) | — |
| `impact.multikill_conversion` | Conversion des multi-kills | contextual | experimental | proportion | ratio | `rounds won with ≥ 2 kills / rounds with ≥ 2 kills` | rounds (10) | — |
| `impact.opening_kill_conversion` | Conversion des ouvertures | contextual | experimental | proportion | ratio | `rounds won after own opening kill / opening kills` | rounds (10) | — |
| `impact.opening_death_loss_rate` | Défaites après une mort d'ouverture | contextual | experimental | proportion | ratio | `rounds lost after own opening death / opening deaths` | rounds (10) | — |

## Objectif

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `objective.plant_rate` | Poses de bombe | direct | experimental | proportion | ratio | `plants / attack rounds` | attack rounds (20) | — |
| `objective.defuse_rate` | Désamorçages | direct | experimental | proportion | ratio | `defuses / defense rounds with a plant` | defense rounds with a plant (10) | — |
| `objective.plant_time` | Moment de la pose | direct | experimental | seconds | median | `median(plant tick − live tick)` | plants (5) | — |
| `objective.post_plant_win_rate` | Victoire après pose | direct | experimental | proportion | ratio | `won / attack rounds with a plant` | attack rounds with a plant (10) | — |
| `objective.retake_win_rate` | Reprises réussies | direct | experimental | proportion | ratio | `won / defense rounds with a plant` | defense rounds with a plant (10) | — |
| `objective.bomb_carry_share` | Port de la bombe | direct | experimental | proportion | ratio | `seconds with the bomb / attack seconds alive` | attack seconds alive (60) | — |
| `objective.interrupted_rate` | Poses et désamorçages interrompus | direct | experimental | proportion | ratio | `deaths while acting / attempts` | attempts (5) | — |
| `objective.post_plant_kill_share` | Kills après la pose | direct | experimental | proportion | ratio | `kills after plant / kills` | kills (15) | — |
| `objective.bomb_drops_per_carry` | Bombe lâchée par port | direct | experimental | ratio | ratio | `drops / rounds carried` | rounds (5) | — |
| `objective.plant_timing` | Moment des poses | direct | experimental | seconds | median | `median(t_planted − t_live)` | plants (5) | — |
| `objective.defuse_duration` | Durée des désamorçages | direct | experimental | seconds | median | `median(t_defused − t_defuse_started)` | defuses (3) | — |

## Analyse des morts

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `death.primary_cause` | Morts expliquées | contextual | experimental | proportion | ratio | `deaths with a factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_aim` | Facteur : visée | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_recoil` | Facteur : recul | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_movement` | Facteur : mouvement | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_placement` | Facteur : placement du viseur | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_decision` | Facteur : exposition | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_awareness` | Facteur : vigilance | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_utility` | Facteur : utilitaires | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_support` | Facteur : soutien | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_economy` | Facteur : économie | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.cause_opponent_execution` | Facteur : exécution adverse | contextual | experimental | proportion | ratio | `deaths with the factor / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.undetermined_rate` | Morts indéterminées | contextual | experimental | proportion | ratio | `undetermined / deaths` | deaths (20) | règles : docs/death-analysis.md |
| `death.while_blind_share` | Morts en étant aveuglé | direct | experimental | proportion | ratio | `deaths while blind / deaths` | deaths (15) | blind_alpha = 0.5 |
| `death.through_smoke_share` | Morts à travers une fumée | direct | experimental | proportion | ratio | `deaths through smoke / deaths` | deaths (15) | — |
| `death.wallbanged_share` | Morts à travers un mur | direct | experimental | proportion | ratio | `penetrating killing shots / deaths` | deaths (15) | — |
| `death.headshot_share` | Morts par tir à la tête | direct | experimental | proportion | ratio | `headshot deaths / deaths` | deaths (15) | — |
| `death.height_disadvantage_share` | Morts en contrebas | contextual | experimental | proportion | ratio | `deaths with killer ≥ 64 u higher / deaths with both positions` | deaths (15) | height_delta = 64 u |
| `death.time_in_round` | Moment des morts | direct | experimental | seconds | median | `median(t_death − t_live)` | deaths (15) | — |
| `death.distance` | Distance des morts | direct | experimental | distance | median | `median(\|killer − victim\|)` | deaths (15) | — |

## Adaptabilité

| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |
|---|---|---|---|---|---|---|---|---|
| `adapt.after_loss_kast` | KAST après une défaite | contextual | experimental | proportion | ratio | `KAST rounds after a lost round / rounds after a lost round` | rounds (20) | trade_window = 5 s |
| `adapt.after_win_kast` | KAST après une victoire | contextual | experimental | proportion | ratio | `KAST rounds after a won round / rounds after a won round` | rounds (20) | trade_window = 5 s |
| `adapt.after_streak_kast` | KAST après une série de défaites | contextual | experimental | proportion | ratio | `KAST rounds after ≥ 2 lost rounds / such rounds` | rounds (20) | streak = 2 rounds ; trade_window = 5 s |
| `adapt.position_diversity` | Diversité des positions | derived | planned | proportion | — | — | — | navmesh |
| `adapt.predictability` | Prévisibilité tactique | probabilistic | planned | proportion | — | — | — | navmesh, human_data |
| `adapt.position_repeat_rate` | Morts au même endroit | contextual | experimental | proportion | ratio | `deaths near an earlier death / deaths` | deaths (15) | repeat_radius = 400 u |
| `adapt.kill_position_repeat_rate` | Kills depuis le même endroit | contextual | experimental | proportion | ratio | `kills near an earlier kill / kills` | kills (15) | repeat_radius = 400 u |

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

