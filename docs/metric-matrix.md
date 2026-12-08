# Matrice de traçabilité des métriques

Fichier généré depuis le registre (`UPDATE_DOCS=1 cargo test --release --test registry`). Données : toutes les métriques sont calculées sur la re-simulation déterministe du replay (état autoritaire du serveur). Précision : classe scientifique et état (voir [metrics.md](metrics.md)).

| Métrique | Données (unité d'échantillon) | Source (moteur) | Précision | Algorithme | Tests |
|---|---|---|---|---|---|
| `general.rounds` | — | stats.rs / detail.rs | direct / tested | `Σ rounds` | formulas::kast_adr_kd_and_opening |
| `general.matches` | — | stats.rs / detail.rs | direct / tested | `Σ 1` | — |
| `general.win_rate` | matches | stats.rs / detail.rs | direct / tested | `matches won / matches decided` | — |
| `general.round_win_rate` | rounds | stats.rs / detail.rs | direct / tested | `rounds won / rounds` | — |
| `general.kills` | — | stats.rs / detail.rs | direct / tested | `Σ kills` | formulas::team_kills_are_not_kills |
| `general.deaths` | — | stats.rs / detail.rs | direct / tested | `Σ deaths` | — |
| `general.assists` | — | stats.rs / detail.rs | direct / tested | `Σ assists` | — |
| `general.kd` | deaths | stats.rs / detail.rs | derived / tested | `Σ kills / Σ deaths` | formulas::kast_adr_kd_and_opening, formulas::empty_match_has_no_ratios |
| `general.kda` | deaths | stats.rs / detail.rs | derived / tested | `(Σ kills + Σ assists) / Σ deaths` | — |
| `general.kpr` | rounds | stats.rs / detail.rs | derived / tested | `Σ kills / Σ rounds` | — |
| `general.dpr` | rounds | stats.rs / detail.rs | derived / tested | `Σ deaths / Σ rounds` | — |
| `general.apr` | rounds | stats.rs / detail.rs | derived / tested | `Σ assists / Σ rounds` | — |
| `general.damage` | — | stats.rs / detail.rs | direct / tested | `Σ damage` | — |
| `general.adr` | rounds | stats.rs / detail.rs | derived / tested | `Σ damage / Σ rounds` | formulas::kast_adr_kd_and_opening |
| `general.damage_taken_per_round` | rounds | stats.rs / detail.rs | derived / tested | `Σ damage taken / Σ rounds` | — |
| `general.damage_diff_per_round` | rounds | stats.rs / detail.rs | derived / tested | `(Σ damage − Σ damage taken) / Σ rounds` | — |
| `general.kast` | rounds | stats.rs / detail.rs | contextual / tested | `rounds with K ∨ A ∨ S ∨ T / Σ rounds` ; trade_window = 5 s | formulas::kast_adr_kd_and_opening |
| `adapt.after_loss_kast` | rounds | stats.rs / detail.rs | contextual / experimental | `KAST rounds after a lost round / rounds after a lost round` ; trade_window = 5 s | formulas::kast_after_a_loss_a_win_and_a_losing_streak |
| `adapt.after_win_kast` | rounds | stats.rs / detail.rs | contextual / experimental | `KAST rounds after a won round / rounds after a won round` ; trade_window = 5 s | formulas::kast_after_a_loss_a_win_and_a_losing_streak |
| `adapt.after_streak_kast` | rounds | stats.rs / detail.rs | contextual / experimental | `KAST rounds after ≥ 2 lost rounds / such rounds` ; streak = 2 rounds ; trade_window = 5 s | formulas::kast_after_a_loss_a_win_and_a_losing_streak |
| `general.survival` | rounds | stats.rs / detail.rs | direct / tested | `rounds survived / Σ rounds` | — |
| `general.hs_kill_rate` | kills | stats.rs / detail.rs | direct / tested | `Σ headshot kills / Σ kills` | — |
| `general.multikill_rate` | rounds | stats.rs / detail.rs | direct / tested | `rounds with ≥ 2 kills / Σ rounds` | — |
| `general.mvp_rate` | rounds | stats.rs / detail.rs | direct / tested | `Σ MVPs / Σ rounds` | — |
| `general.team_kills` | — | stats.rs / detail.rs | direct / tested | `Σ team kills` | — |
| `general.team_damage_per_round` | rounds | stats.rs / detail.rs | direct / tested | `Σ team damage / Σ rounds` | — |
| `general.suicides` | — | stats.rs / detail.rs | direct / tested | `Σ suicides` | — |
| `rating.s_rating` | rounds | stats.rs / detail.rs | derived / experimental | `Σ(rating × rounds) / Σ rounds (see docs/s-rating.md)` | formulas::rating_reference_player_is_one |
| `aim.shots` | — | stats.rs / detail.rs | direct / tested | `Σ shots` | — |
| `aim.accuracy` | shots | stats.rs / detail.rs | derived / tested | `Σ enemy hits / Σ shots` | detail::movement_spray_and_weapons |
| `aim.head_hit_rate` | hits | stats.rs / detail.rs | derived / tested | `Σ head hits / Σ enemy hits` | — |
| `aim.hit_groups` | — | stats.rs / detail.rs | direct / tested | `Σ enemy hits, by group` | — |
| `aim.first_bullet_accuracy` | first bullets | stats.rs / detail.rs | derived / tested | `first-bullet enemy hits / first bullets` | — |
| `aim.damage_per_hit` | hits | stats.rs / detail.rs | derived / tested | `Σ weapon damage / Σ enemy hits` | — |
| `aim.time_to_shot` | sightings with a shot | stats.rs / detail.rs | contextual / experimental | `median(t_first_shot − t_sighting)` ; sighting_gap = 0.5 s ; reaction_window = 1.5 s | detail::crosshair_placement |
| `aim.shot_response_rate` | sightings | stats.rs / detail.rs | contextual / experimental | `sightings with a shot / sightings in front` ; reaction_window = 1.5 s | — |
| `aim.time_to_damage` | sightings with damage | stats.rs / detail.rs | contextual / experimental | `median(t_first_damage − t_sighting)` ; sighting_gap = 0.5 s ; reaction_window = 1.5 s | detail::crosshair_placement |
| `aim.damage_response_rate` | sightings | stats.rs / detail.rs | contextual / experimental | `sightings with damage / sightings in front` | — |
| `crosshair.sightings` | — | stats.rs / detail.rs | derived / tested | `Σ sightings` ; sighting_gap = 0.5 s | — |
| `crosshair.error` | sightings | stats.rs / detail.rs | derived / tested | `median(angle(view, eye_enemy − eye_self))` | inference::angle_is_exact_for_small_angles |
| `crosshair.preaim_rate` | sightings | stats.rs / detail.rs | contextual / experimental | `sightings with error ≤ 5° / sightings in front` ; preaim = 5° | detail::crosshair_placement |
| `crosshair.pitch_error` | sightings | stats.rs / detail.rs | derived / tested | `median(pitch_view − pitch_target)` | — |
| `crosshair.yaw_error` | sightings | stats.rs / detail.rs | derived / tested | `median(\|wrap(yaw_target − yaw_view)\|)` | — |
| `crosshair.too_high_rate` | sightings | stats.rs / detail.rs | contextual / experimental | `sightings with pitch error > 2° / sightings in front` ; height_tolerance = 2° | — |
| `crosshair.too_low_rate` | sightings | stats.rs / detail.rs | contextual / experimental | `sightings with pitch error < −2° / sightings in front` ; height_tolerance = 2° | — |
| `duels.win_rate` | decided duels | stats.rs / detail.rs | contextual / experimental | `won / (won + lost)` ; duel_window = 3 s | — |
| `duels.seen_first_conversion` | decided duels | stats.rs / detail.rs | contextual / experimental | `seen-first won / seen-first decided` | — |
| `opening.attempt_rate` | rounds | stats.rs / detail.rs | direct / tested | `(opening kills + opening deaths) / Σ rounds` | formulas::kast_adr_kd_and_opening |
| `opening.success_rate` | openings | stats.rs / detail.rs | direct / tested | `opening kills / (opening kills + opening deaths)` | formulas::kast_adr_kd_and_opening |
| `opening.kills` | — | stats.rs / detail.rs | direct / tested | `Σ opening kills` | — |
| `opening.deaths` | — | stats.rs / detail.rs | direct / tested | `Σ opening deaths` | — |
| `trading.trade_kills_per_round` | rounds | stats.rs / detail.rs | contextual / tested | `Σ trade kills / Σ rounds` ; trade_window = 5 s | formulas::trade_within_window_only |
| `trading.traded_death_rate` | deaths | stats.rs / detail.rs | contextual / tested | `Σ traded deaths / Σ deaths` ; trade_window = 5 s | formulas::trade_within_window_only |
| `clutch.attempts` | — | stats.rs / detail.rs | direct / tested | `Σ clutch episodes` | formulas::clutch_detection |
| `clutch.win_rate` | clutches | stats.rs / detail.rs | direct / tested | `Σ clutches won / Σ clutch episodes` | formulas::clutch_detection |
| `recoil.spray_accuracy` | shots | stats.rs / detail.rs | derived / tested | `enemy hits of rank ≥ 2 / shots of rank ≥ 2` | detail::movement_spray_and_weapons |
| `recoil.spray_share` | shots | stats.rs / detail.rs | derived / tested | `shots of rank ≥ 2 / Σ shots` | — |
| `movement.counter_strafe_rate` | shots after a stop | stats.rs / detail.rs | contextual / experimental | `counter-strafed shots / (counter-strafed + stopped shots)` ; stop_window = 0.3 s ; accurate_speed = accurate_fraction × max_speed (weapon) | detail::movement_spray_and_weapons |
| `movement.moving_shot_rate` | shots | stats.rs / detail.rs | derived / tested | `(moving + air shots) / Σ shots` | detail::movement_spray_and_weapons |
| `movement.accurate_speed_rate` | shots | stats.rs / detail.rs | derived / tested | `shots at accurate speed / Σ shots` | — |
| `movement.speed_at_shot` | shots | stats.rs / detail.rs | direct / tested | `Σ speed at shot / Σ shots` | — |
| `movement.stop_to_shot` | shots after a stop | stats.rs / detail.rs | derived / tested | `Σ stop time / shots after a stop` ; stop_window = 0.3 s | — |
| `movement.distance_per_round` | rounds | stats.rs / detail.rs | direct / tested | `Σ distance / Σ rounds` | — |
| `movement.still_share` | seconds alive | stats.rs / detail.rs | derived / tested | `seconds in state / seconds alive` ; still_speed = 10 u/s | golden::components_match_player_stats |
| `movement.walk_share` | seconds alive | stats.rs / detail.rs | derived / tested | `seconds in state / seconds alive` ; still_speed = 10 u/s | golden::components_match_player_stats |
| `movement.run_share` | seconds alive | stats.rs / detail.rs | derived / tested | `seconds in state / seconds alive` ; still_speed = 10 u/s | golden::components_match_player_stats |
| `movement.crouch_share` | seconds alive | stats.rs / detail.rs | derived / tested | `seconds in state / seconds alive` ; still_speed = 10 u/s | golden::components_match_player_stats |
| `movement.air_share` | seconds alive | stats.rs / detail.rs | derived / tested | `seconds in state / seconds alive` ; still_speed = 10 u/s | golden::components_match_player_stats |
| `movement.blind_share` | seconds alive | stats.rs / detail.rs | derived / tested | `seconds in state / seconds alive` ; blind_alpha = 0.5 | golden::components_match_player_stats |
| `movement.white_share` | seconds alive | stats.rs / detail.rs | derived / tested | `seconds in state / seconds alive` ; white_alpha = 0.95 | golden::components_match_player_stats |
| `kills.through_smoke_share` | kills | stats.rs / detail.rs | derived / tested | `kills through smoke / Σ kills` | detail::kill_context_entry_and_flash_assist |
| `kills.while_blind_share` | kills | stats.rs / detail.rs | derived / tested | `kills while blind / Σ kills` ; blind_alpha = 0.5 | detail::kill_context_entry_and_flash_assist |
| `kills.blind_victim_share` | kills | stats.rs / detail.rs | derived / tested | `kills on blind victims / Σ kills` ; blind_alpha = 0.5 | detail::kill_context_entry_and_flash_assist |
| `kills.airborne_share` | kills | stats.rs / detail.rs | derived / tested | `airborne kills / Σ kills` | detail::kill_context_entry_and_flash_assist |
| `kills.crouched_share` | kills | stats.rs / detail.rs | derived / tested | `crouched kills / Σ kills` | detail::kill_context_entry_and_flash_assist |
| `kills.moving_share` | kills | stats.rs / detail.rs | derived / tested | `moving kills / Σ kills` | detail::kill_context_entry_and_flash_assist |
| `kills.wallbang_share` | kills | stats.rs / detail.rs | derived / tested | `wallbang kills / Σ kills` | detail::kill_context_entry_and_flash_assist |
| `kills.close_share` | kills | stats.rs / detail.rs | derived / tested | `kills < 500 u / Σ kills` ; close < 500 u | detail::kill_context_entry_and_flash_assist |
| `kills.mid_share` | kills | stats.rs / detail.rs | derived / tested | `kills in [500, 1500) u / Σ kills` ; close < 500 u ; long ≥ 1500 u | detail::kill_context_entry_and_flash_assist |
| `kills.long_share` | kills | stats.rs / detail.rs | derived / tested | `kills ≥ 1500 u / Σ kills` ; long ≥ 1500 u | detail::kill_context_entry_and_flash_assist |
| `weapons.kill_share` | kills | stats.rs / detail.rs | direct / tested | `kills with weapon / Σ kills` | — |
| `weapons.shot_share` | shots | stats.rs / detail.rs | direct / tested | `shots with weapon / Σ shots` | — |
| `utility.thrown_per_round` | rounds | stats.rs / detail.rs | direct / tested | `Σ grenades thrown / Σ rounds` | — |
| `utility.damage_per_round` | rounds | stats.rs / detail.rs | direct / tested | `Σ utility damage / Σ rounds` | — |
| `utility.enemies_flashed_per_round` | rounds | stats.rs / detail.rs | direct / tested | `Σ enemies flashed / Σ rounds` | — |
| `utility.blind_time_per_flash` | flashes | stats.rs / detail.rs | derived / tested | `Σ enemy blind seconds / flashes thrown` | — |
| `utility.flash_assists` | — | stats.rs / detail.rs | contextual / tested | `Σ flash assists` ; blind_alpha = 0.5 (victim's flash opacity at the kill) | detail::kill_context_entry_and_flash_assist |
| `utility.teammates_flashed_per_round` | rounds | stats.rs / detail.rs | direct / tested | `Σ teammates flashed / Σ rounds` | — |
| `utility.unused_value_per_death` | deaths | stats.rs / detail.rs | derived / tested | `Σ grenade value at death / Σ deaths` | — |
| `economy.spent_per_round` | rounds | stats.rs / detail.rs | direct / tested | `Σ spent / Σ rounds` | — |
| `economy.equipment_per_round` | rounds | stats.rs / detail.rs | direct / tested | `Σ equipment value / Σ rounds` | — |
| `economy.damage_per_1000` | rounds | stats.rs / detail.rs | derived / tested | `Σ damage / (Σ equipment value / 1000)` | — |
| `economy.value_ratio` | deaths | stats.rs / detail.rs | derived / tested | `Σ value killed / Σ value lost` | — |
| `economy.buy_share` | rounds | stats.rs / detail.rs | contextual / tested | `rounds of buy type / Σ rounds` ; eco < helmet + armor ; full ≥ rifle + helmet + armor | — |
| `economy.kpr_by_buy` | rounds | stats.rs / detail.rs | derived / tested | `Σ kills in buy type / rounds of buy type` | — |
| `economy.adr_by_buy` | rounds | stats.rs / detail.rs | derived / tested | `Σ damage in buy type / rounds of buy type` | — |
| `aim.time_to_kill` | engagements | aim.rs | derived / experimental | `KM median(kill tick − exposure start)` | advanced::components_match_the_engines |
| `aim.acquisition_time` | engagements | aim.rs | derived / experimental | `KM median(first on-hitbox tick − exposure start)` | advanced::components_match_the_engines |
| `aim.target_switch_time` | kills with another enemy in sight | aim.rs | derived / experimental | `KM median(next on-hitbox tick − kill tick)` | advanced::components_match_the_engines |
| `aim.min_hitbox_error` | — | — | derived / planned | prévue, bloquée par visibility_engine | — |
| `aim.angular_size` | — | — | derived / planned | prévue, bloquée par visibility_engine | — |
| `aim.flick_speed` | flicks | aim.rs | derived / experimental | `median(peak ω)` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.flick_accuracy` | flicks | aim.rs | derived / experimental | `flicks ending on a hitbox / flicks` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.overshoot` | overshooting flicks | aim.rs | derived / experimental | `median((r − 1) · amplitude), r > 1` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.undershoot` | undershooting flicks | aim.rs | derived / experimental | `median((1 − r) · amplitude), r < 1` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.correction_count` | seconds on target | aim.rs | derived / experimental | `direction changes / seconds on target` ; micro_speed = 5–120 °/s | advanced::components_match_the_engines |
| `aim.path_efficiency` | acquisitions | aim.rs | derived / experimental | `median(initial error / Σ\|Δview\| until acquisition)` | advanced::components_match_the_engines |
| `aim.tracking_rms_error` | tracking segments | aim.rs | derived / experimental | `median over segments(√mean(error²))` ; track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks | advanced::components_match_the_engines |
| `aim.tracking_lag` | tracking segments | aim.rs | derived / experimental | `median(argmin_lag mean \|view(t+lag) − target(t)\|²)` ; track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks | advanced::components_match_the_engines |
| `aim.time_on_target` | visible seconds | aim.rs | derived / experimental | `ticks on a hitbox / visible ticks` | advanced::components_match_the_engines |
| `crosshair.angle_readiness` | — | — | contextual / planned | prévue, bloquée par navmesh, information_state | — |
| `crosshair.relevant_angle_coverage` | — | — | contextual / planned | prévue, bloquée par navmesh, information_state | — |
| `crosshair.unnecessary_movement` | — | — | contextual / planned | prévue, bloquée par aim_trajectory, information_state | — |
| `recoil.residual_error` | spray bullets at a visible enemy | aim.rs | derived / experimental | `median(angle(view + recoil, head) \| bullet ≥ 2)` | advanced::components_match_the_engines |
| `recoil.vertical_control` | spray bullets | aim.rs | derived / experimental | `median(\|Δpitch + recoil pitch\|)` ; recoil_min = 0.5° | advanced::components_match_the_engines |
| `recoil.horizontal_control` | spray bullets | aim.rs | derived / experimental | `median(\|Δyaw + recoil yaw\|)` ; recoil_min = 0.5° | advanced::components_match_the_engines |
| `recoil.overcompensation_rate` | spray bullets | aim.rs | derived / experimental | `bullets with −Δpitch > 1.25 · recoil / bullets` ; overcompensation = 125 % | advanced::components_match_the_engines |
| `recoil.spray_transfer_time` | spray transfers | aim.rs | derived / experimental | `median(t(hit B) − t(hit A))` | advanced::components_match_the_engines |
| `recoil.unnecessary_bullets` | kills | aim.rs | derived / experimental | `misses after the kill / kills in sprays` | advanced::components_match_the_engines |
| `movement.counter_strafe_timing` | counter-strafed shots | tactics.rs / adv.rs | derived / experimental | `median(stop_ms \| counter-strafe)` ; stop_window = 0.3 s | formulas::pressure_spacing_overlap_and_counter_strafe, advanced::components_match_the_engines |
| `movement.peek_exposure` | — | — | derived / planned | prévue, bloquée par visibility_engine | — |
| `movement.path_efficiency` | — | — | contextual / planned | prévue, bloquée par navmesh | — |
| `movement.predictability` | — | — | contextual / planned | prévue, bloquée par navmesh, human_data | — |
| `duels.expected_wins` | — | duel.rs | probabilistic / needs_data | `Σ xD` ; model = duel ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.wins_above_expected` | — | duel.rs | probabilistic / needs_data | `Σ won − Σ xD` ; model = duel ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.favorable_conversion` | favorable duels | duel.rs | probabilistic / needs_data | `won / decided \| xD ≥ 0.6` ; model = duel | advanced::components_match_the_engines |
| `duels.unfavorable_conversion` | unfavorable duels | duel.rs | probabilistic / needs_data | `won / decided \| xD ≤ 0.4` ; model = duel | advanced::components_match_the_engines |
| `duels.selection_quality` | peeked duels | duel.rs | probabilistic / needs_data | `Σ xD(peeked) / peeked` ; model = duel | advanced::components_match_the_engines |
| `trading.opportunities` | — | info.rs + aim.rs | contextual / experimental | `Σ opportunities` ; window = −1 s … +2 s | advanced::components_match_the_engines |
| `trading.attempt_rate` | opportunities | info.rs + aim.rs | contextual / experimental | `attempts / opportunities` ; window = 2 s | advanced::components_match_the_engines |
| `trading.reaction_time` | opportunities | info.rs + aim.rs | contextual / experimental | `KM median(first shot at killer − death)` ; window = 2 s | advanced::components_match_the_engines |
| `trading.tradeable_death_rate` | deaths | info.rs + aim.rs | contextual / experimental | `deaths with a teammate seeing the killer ≤ 2 s / deaths` ; trade_sight = 2 s | advanced::components_match_the_engines |
| `clutch.expected_winrate` | clutches | winprob.rs | probabilistic / needs_data | `Σ xC / clutches` ; model = win | advanced::components_match_the_engines |
| `clutch.above_expected` | — | winprob.rs | probabilistic / needs_data | `Σ won − Σ xC` ; model = win | advanced::components_match_the_engines |
| `positioning.exposure` | seconds alive | tactics.rs / adv.rs | contextual / experimental | `seconds seen / seconds alive` | advanced::components_match_the_engines |
| `positioning.cover_availability` | — | — | contextual / planned | prévue, bloquée par navmesh | — |
| `positioning.isolation_time` | seconds alive | tactics.rs / adv.rs | contextual / experimental | `seconds isolated / seconds alive` ; support_range = 800 u | advanced::components_match_the_engines |
| `positioning.tradeability` | — | — | contextual / planned | prévue, bloquée par navmesh, visibility_engine | — |
| `positioning.crossfire_quality` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with cover ≤ 1 s / deaths` ; cover = 1 s | advanced::components_match_the_engines |
| `positioning.overextension` | — | — | contextual / planned | prévue, bloquée par navmesh, information_state | — |
| `teamplay.interference_score` | rounds | tactics.rs / adv.rs | contextual / experimental | `Σ severity · (1 + consequence) / rounds` ; block = 40 u, 0.4 s ; redundant = 300 u, 10°, 2 s ; stack = 300 u, 2 s ; premature = 1.5 s, 1200 u | advanced::components_match_the_engines |
| `teamplay.synergy` | — | — | probabilistic / planned | prévue, bloquée par human_data | — |
| `teamplay.ping_accuracy` | — | — | contextual / planned | prévue, bloquée par comms_events | — |
| `space.created` | — | — | contextual / planned | prévue, bloquée par navmesh, information_state | — |
| `space.secured` | — | — | contextual / planned | prévue, bloquée par navmesh | — |
| `space.territory_progression` | — | — | contextual / planned | prévue, bloquée par navmesh | — |
| `utility.smoke_coverage` | — | — | contextual / planned | prévue, bloquée par visibility_engine, navmesh | — |
| `utility.flash_conversion` | enemies flashed | tactics.rs / adv.rs | contextual / experimental | `flashed enemies killed ≤ 2 s / enemies flashed` ; window = 2 s | advanced::components_match_the_engines |
| `utility.lineup_training_success` | — | — | direct / planned | prévue, bloquée par training_attempts | — |
| `utility.lineups_mastered` | — | — | derived / planned | prévue, bloquée par training_attempts | — |
| `utility.overlap` | smokes | tactics.rs / adv.rs | contextual / experimental | `smokes inside an active teammate smoke / smokes` | formulas::pressure_spacing_overlap_and_counter_strafe, advanced::components_match_the_engines |
| `economy.purchase_decision_quality` | — | — | counterfactual / planned | prévue, bloquée par round_model, human_data | — |
| `economy.upset_rate` | disadvantaged rounds | tactics.rs / adv.rs | direct / experimental | `won / rounds with Δequipment ≤ −1000` | advanced::components_match_the_engines |
| `impact.wpa` | — | winprob.rs | probabilistic / needs_data | `Σ kill_value_shared + assist + objective + death_cost` ; model = win | advanced::components_match_the_engines |
| `impact.kill_value` | — | winprob.rs | probabilistic / needs_data | `Σ Δp(kill)` ; model = win | advanced::components_match_the_engines |
| `impact.death_cost` | — | winprob.rs | probabilistic / needs_data | `−Σ Δp(death)` ; model = win | advanced::components_match_the_engines |
| `impact.high_leverage` | — | winprob.rs | probabilistic / needs_data | `Σ Δp \| \|Δp\| ≥ 0.15` ; model = win | advanced::components_match_the_engines |
| `objective.plant_rate` | attack rounds | tactics.rs / adv.rs | direct / experimental | `plants / attack rounds` | advanced::components_match_the_engines |
| `objective.defuse_rate` | defense rounds with a plant | tactics.rs / adv.rs | direct / experimental | `defuses / defense rounds with a plant` | advanced::components_match_the_engines |
| `awareness.unaddressed_threats` | deaths | info.rs + tactics.rs | contextual / experimental | `deaths with an ignored threat / deaths` ; memory = 3 s ; team = 2 s ; sound = 1 s | advanced::components_match_the_engines |
| `awareness.audio_cue_response` | — | — | contextual / planned | prévue, bloquée par information_state | — |
| `decision.rotation_timing` | — | — | contextual / planned | prévue, bloquée par navmesh, information_state | — |
| `decision.regret` | — | — | counterfactual / planned | prévue, bloquée par round_model, information_state, human_data | — |
| `death.primary_cause` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with a factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `adapt.position_diversity` | — | — | derived / planned | prévue, bloquée par navmesh | — |
| `adapt.predictability` | — | — | probabilistic / planned | prévue, bloquée par navmesh, human_data | — |
| `progression.skill_growth` | — | — | derived / planned | prévue, bloquée par history, human_data | — |
| `progression.training_transfer` | — | — | derived / planned | prévue, bloquée par history, human_data | — |
| `technical.fps_p1_low` | — | — | direct / planned | prévue, bloquée par client_telemetry | — |
| `technical.frametime_p99` | — | — | direct / planned | prévue, bloquée par client_telemetry | — |
| `technical.ping` | — | — | direct / planned | prévue, bloquée par client_telemetry | — |
| `technical.packet_loss` | — | — | direct / planned | prévue, bloquée par client_telemetry | — |
| `rating.s_aim` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_position` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_impact` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `aim.engagements` | engagements | aim.rs | direct / experimental | `Σ exposures` | advanced::components_match_the_engines |
| `aim.engagement_kill_rate` | engagements | aim.rs | derived / experimental | `engagements with kill / engagements` | advanced::components_match_the_engines |
| `aim.engagement_hit_rate` | engagements | aim.rs | derived / experimental | `engagements with a hit / engagements` | advanced::components_match_the_engines |
| `aim.engagement_silent_rate` | engagements | aim.rs | derived / experimental | `engagements without shot / engagements` | advanced::components_match_the_engines |
| `aim.first_shot_hit_rate` | engagements with a shot | aim.rs | derived / experimental | `first shot hits / engagements with a shot` | advanced::components_match_the_engines |
| `aim.flick_head_rate` | flicks | aim.rs | derived / experimental | `flicks ending on the head / flicks` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.flick_rate` | engagements | aim.rs | derived / experimental | `flicks / engagements` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.flick_amplitude` | flicks | aim.rs | derived / experimental | `median(error at flick start)` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.flick_duration` | flicks | aim.rs | derived / experimental | `median(flick ticks × 1000 / tick rate)` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.flick_end_error` | flicks | aim.rs | derived / experimental | `median(error at flick end)` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.flick_overshoot_rate` | flicks | aim.rs | derived / experimental | `overshooting flicks / flicks` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.flick_undershoot_rate` | flicks | aim.rs | derived / experimental | `undershooting flicks / flicks` ; flick_on = 300 °/s ; flick_off = 60 °/s ; flick_min_error = 2° ; flick_min_progress = 50 % | advanced::components_match_the_engines |
| `aim.tracking_time` | — | aim.rs | derived / experimental | `Σ segment ticks / tick rate` ; track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks | advanced::components_match_the_engines |
| `aim.tracking_on_target` | tracking seconds | aim.rs | derived / experimental | `Σ on-hitbox ticks / Σ segment ticks` ; track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks | advanced::components_match_the_engines |
| `aim.tracked_target_speed` | tracking segments | aim.rs | derived / experimental | `median(mean target ω)` ; track_target_speed = 15 °/s ; track_min = 32 ticks ; track_max_lag = 32 ticks | advanced::components_match_the_engines |
| `aim.reacquisition_rate` | engagements | aim.rs | derived / experimental | `reacquisitions / engagements` ; reacquire_gap = 4 ticks | advanced::components_match_the_engines |
| `aim.reacquisition_time` | reacquisitions | aim.rs | derived / experimental | `median(off-target ticks)` ; reacquire_gap = 4 ticks | advanced::components_match_the_engines |
| `aim.shot_aim_error` | shots at a visible enemy | aim.rs | derived / experimental | `median(atan2(\|v×t\|, v·t))` | advanced::components_match_the_engines |
| `aim.shot_total_error` | shots at a visible enemy | aim.rs | derived / experimental | `median(angle(bullet, head))` | advanced::components_match_the_engines |
| `aim.spread_offset` | shots at a visible enemy | aim.rs | derived / experimental | `median(\|spread offset\|)` | advanced::components_match_the_engines |
| `crosshair.head_level_time` | visible seconds | aim.rs | derived / experimental | `ticks on the head hitbox / visible ticks` | advanced::components_match_the_engines |
| `recoil.first_bullet_aim_error` | first bullets at a visible enemy | aim.rs | derived / experimental | `median(aim error \| bullet 1)` | advanced::components_match_the_engines |
| `recoil.uncompensated_error` | spray bullets at a visible enemy | aim.rs | derived / experimental | `median(angle(view₁ + recoil, head))` | advanced::components_match_the_engines |
| `recoil.compensation` | spray bullets | aim.rs | derived / experimental | `Σ clip(1 − residual / uncompensated) / bullets` ; recoil_min = 0.5° | advanced::components_match_the_engines |
| `recoil.spray_transfer_rate` | sprays with a hit | aim.rs | derived / experimental | `sprays hitting ≥ 2 enemies / sprays with a hit` | advanced::components_match_the_engines |
| `recoil.spray_length` | sprays | aim.rs | derived / experimental | `median(bullets per spray)` | advanced::components_match_the_engines |
| `recoil.spray_kill_rate` | sprays ≥ 3 bullets | aim.rs | derived / experimental | `sprays ≥ 3 with a kill / sprays ≥ 3` | advanced::components_match_the_engines |
| `recoil.burst_rate` | sprays | aim.rs | derived / experimental | `sprays of 2–4 / sprays` | advanced::components_match_the_engines |
| `duels.count` | — | duel.rs | contextual / experimental | `Σ duels` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.decided_rate` | duels | duel.rs | contextual / experimental | `decided / duels` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.mutual_rate` | duels | duel.rs | contextual / experimental | `mutual / duels` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.peek_rate` | duels | duel.rs | contextual / experimental | `peeked / duels` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.peek_win_rate` | peeked duels | duel.rs | contextual / experimental | `peeked won / peeked decided` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.hold_win_rate` | held duels | duel.rs | contextual / experimental | `held won / held decided` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.distance` | duels | duel.rs | derived / experimental | `median(distance at start)` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.underdog_weapon_win_rate` | duels | duel.rs | contextual / experimental | `won / decided \| Δweapon ≤ −1000` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.health_disadvantage_win_rate` | duels | duel.rs | contextual / experimental | `won / decided \| Δhealth ≤ −30` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.first_sight_rate` | duels | duel.rs | contextual / experimental | `duels seen first / duels` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.reaction_advantage` | duels seen first | duel.rs | contextual / experimental | `median(t(enemy sees) − t(player sees)) > 0` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.first_damage_conversion` | duels | duel.rs | contextual / experimental | `duels won after own first damage / decided duels with own first damage` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.decision_time` | duels | duel.rs | direct / experimental | `median(t_decided − t_start)` ; duel_window = 3 s ; peek_speed = 135 u/s | advanced::components_match_the_engines |
| `duels.difficulty` | decided duels | duel.rs | probabilistic / needs_data | `Σ (1 − xD) / decided` ; model = duel | advanced::components_match_the_engines |
| `impact.wpa_per_round` | rounds | winprob.rs | probabilistic / needs_data | `WPA / rounds` ; model = win | advanced::components_match_the_engines |
| `impact.kill_value_shared` | — | winprob.rs | probabilistic / needs_data | `Σ Δp(kill) · own damage / team damage` ; model = win | advanced::components_match_the_engines |
| `impact.assist_value` | — | winprob.rs | probabilistic / needs_data | `Σ Δp(teammate kill) · own damage / team damage` ; model = win | advanced::components_match_the_engines |
| `impact.objective_value` | — | winprob.rs | probabilistic / needs_data | `Σ Δp(plant, defuse)` ; model = win | advanced::components_match_the_engines |
| `impact.utility_value` | — | winprob.rs | probabilistic / needs_data | `Σ Δp(kill \| flash assist)` ; model = win | advanced::components_match_the_engines |
| `impact.positive_swing` | — | winprob.rs | probabilistic / needs_data | `Σ Δp > 0` ; model = win | advanced::components_match_the_engines |
| `impact.negative_swing` | — | winprob.rs | probabilistic / needs_data | `Σ Δp < 0` ; model = win | advanced::components_match_the_engines |
| `impact.low_impact_kill_rate` | kills | winprob.rs | probabilistic / needs_data | `kills with \|Δp\| < 0.05 / kills` ; model = win | advanced::components_match_the_engines |
| `impact.rounds_above_expected` | — | winprob.rs | probabilistic / needs_data | `Σ (won − xR)` ; model = win | advanced::components_match_the_engines |
| `impact.opening_value` | — | winprob.rs | probabilistic / needs_data | `Σ Δp(opening kill)` ; model = win | advanced::components_match_the_engines |
| `duels.execution_quality` | decided duels | duel.rs | probabilistic / needs_data | `(wins − Σ xD) / decided` ; model = duel | advanced::components_match_the_engines |
| `duels.lost_advantage_rate` | favourable duels | duel.rs | probabilistic / needs_data | `lost with xD ≥ 0.6 / duels with xD ≥ 0.6` ; model = duel ; favorable = 0.6 | advanced::components_match_the_engines |
| `impact.space_value` | — | winprob.rs | probabilistic / needs_data | `Σ Δp(teammate kill \| victim damaged the player in 3 s) / players concerned` ; model = win ; space_window = 3 s | advanced::components_match_the_engines, advanced::wpa_is_conserved_round_by_round |
| `impact.economic_value` | — | winprob.rs | probabilistic / needs_data | `Σ rounds [p(side) − p(side \| equipment − player's)]` ; model = win | advanced::components_match_the_engines, advanced::wpa_is_conserved_round_by_round |
| `impact.team_enablement` | — | winprob.rs | probabilistic / needs_data | `assist_value + utility_value + space_value` ; model = win | advanced::components_match_the_engines |
| `impact.contribution_above_expected` | rounds | winprob.rs | probabilistic / needs_data | `(Σ net − rounds · lobby mean net per round) / rounds` ; model = win | advanced::components_match_the_engines, advanced::wpa_is_conserved_round_by_round |
| `clutch.pressure_aim_delta` | pressure shots | winprob.rs | contextual / experimental | `Σ (hit − own accuracy outside) / pressure shots` | formulas::pressure_spacing_overlap_and_counter_strafe, advanced::components_match_the_engines |
| `clutch.pressure_movement_delta` | pressure shots | winprob.rs | contextual / experimental | `Σ (accurate − own share outside) / pressure shots` | formulas::pressure_spacing_overlap_and_counter_strafe, advanced::components_match_the_engines |
| `clutch.pressure_decision_delta` | pressure deaths | winprob.rs | contextual / experimental | `Σ (multi-exposed − own share outside) / pressure deaths` | formulas::pressure_spacing_overlap_and_counter_strafe, advanced::components_match_the_engines |
| `positioning.isolated_death_rate` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths isolated / deaths` ; support_range = 800 u | advanced::components_match_the_engines |
| `positioning.multi_exposure_death_rate` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths seen by ≥ 2 / deaths` | advanced::components_match_the_engines |
| `positioning.teammate_distance_at_death` | deaths | tactics.rs / adv.rs | derived / experimental | `median(min distance)` | advanced::components_match_the_engines |
| `positioning.multi_exposure_time` | seconds alive | tactics.rs / adv.rs | contextual / experimental | `seconds seen by ≥ 2 / seconds alive` | advanced::components_match_the_engines |
| `positioning.lead_distance` | matches | tactics.rs / adv.rs | derived / experimental | `mean(d_self − mean_team d)` | advanced::components_match_the_engines |
| `space.attention_time` | rounds | tactics.rs / adv.rs | contextual / experimental | `seconds seen by ≥ 2 / rounds` | advanced::components_match_the_engines |
| `teamplay.bad_spacing_rate` | rounds | tactics.rs / adv.rs | contextual / experimental | `stacked double deaths (first victim) / rounds` ; stack = 300 u, 2 s | formulas::pressure_spacing_overlap_and_counter_strafe, advanced::components_match_the_engines |
| `teamplay.premature_exposure_rate` | rounds | tactics.rs / adv.rs | contextual / experimental | `deaths before a nearby teammate flash burst / rounds` ; premature = 1.5 s, 1200 u | formulas::pressure_spacing_overlap_and_counter_strafe, advanced::components_match_the_engines |
| `teamplay.line_of_fire_rate` | rounds | tactics.rs / adv.rs | direct / experimental | `teammate hits / rounds` | advanced::components_match_the_engines |
| `teamplay.body_block_time` | rounds | tactics.rs / adv.rs | contextual / experimental | `Σ block seconds / rounds` ; block = 40 u, 0.4 s | advanced::components_match_the_engines |
| `teamplay.redundant_angle_time` | rounds | tactics.rs / adv.rs | contextual / experimental | `Σ redundant seconds / rounds` ; redundant = 300 u, 10°, 2 s | advanced::components_match_the_engines |
| `teamplay.team_flash_consequence_rate` | team flashes | tactics.rs / adv.rs | contextual / experimental | `team flashes followed by death ≤ 2 s / team flashes` | advanced::components_match_the_engines |
| `teamplay.incident_consequence_rate` | incidents | tactics.rs / adv.rs | contextual / experimental | `incidents with death ≤ 2 s / incidents` | advanced::components_match_the_engines |
| `teamplay.cover_rate` | teammate deaths | tactics.rs / adv.rs | contextual / experimental | `covered teammate deaths / teammate deaths` ; cover = 1 s | advanced::components_match_the_engines |
| `death.cause_aim` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.cause_recoil` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.cause_movement` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.cause_placement` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.cause_decision` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.cause_awareness` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.cause_utility` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.cause_support` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.cause_economy` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.cause_opponent_execution` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with the factor / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `death.undetermined_rate` | deaths | tactics.rs / adv.rs | contextual / experimental | `undetermined / deaths` ; règles : docs/death-analysis.md | advanced::components_match_the_engines |
| `awareness.blindside_death_rate` | deaths | info.rs + tactics.rs | contextual / experimental | `blindside deaths / deaths` ; memory = 3 s ; team = 2 s ; sound = 1 s | advanced::components_match_the_engines |
| `objective.plant_time` | plants | tactics.rs / adv.rs | direct / experimental | `median(plant tick − live tick)` | advanced::components_match_the_engines |
| `objective.post_plant_win_rate` | attack rounds with a plant | tactics.rs / adv.rs | direct / experimental | `won / attack rounds with a plant` | advanced::components_match_the_engines |
| `objective.retake_win_rate` | defense rounds with a plant | tactics.rs / adv.rs | direct / experimental | `won / defense rounds with a plant` | advanced::components_match_the_engines |
| `objective.bomb_carry_share` | attack seconds alive | tactics.rs / adv.rs | direct / experimental | `seconds with the bomb / attack seconds alive` | advanced::components_match_the_engines |
| `objective.interrupted_rate` | attempts | tactics.rs / adv.rs | direct / experimental | `deaths while acting / attempts` | advanced::components_match_the_engines |
| `movement.speed_at_death` | deaths | tactics.rs / adv.rs | derived / experimental | `median(\|Δpos\| / Δt)` | advanced::components_match_the_engines |
| `death.while_blind_share` | deaths | tactics.rs / adv.rs | direct / experimental | `deaths while blind / deaths` ; blind_alpha = 0.5 | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `death.through_smoke_share` | deaths | tactics.rs / adv.rs | direct / experimental | `deaths through smoke / deaths` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `death.wallbanged_share` | deaths | tactics.rs / adv.rs | direct / experimental | `penetrating killing shots / deaths` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `death.headshot_share` | deaths | tactics.rs / adv.rs | direct / experimental | `headshot deaths / deaths` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `death.height_disadvantage_share` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths with killer ≥ 64 u higher / deaths with both positions` ; height_delta = 64 u | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `death.time_in_round` | deaths | tactics.rs / adv.rs | direct / experimental | `median(t_death − t_live)` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `death.distance` | deaths | tactics.rs / adv.rs | direct / experimental | `median(\|killer − victim\|)` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `kills.time_in_round` | kills | tactics.rs / adv.rs | direct / experimental | `median(t_kill − t_live)` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `kills.first_bullet_share` | kills | tactics.rs / adv.rs | direct / experimental | `kills with recoil index 0 / kills with a shot at the kill tick` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `kills.one_hit_share` | kills | tactics.rs / adv.rs | direct / experimental | `kills with 1 damage event / kills with damage` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `kills.height_advantage_share` | kills | tactics.rs / adv.rs | contextual / experimental | `kills ≥ 64 u above / kills with both positions` ; height_delta = 64 u | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `objective.post_plant_kill_share` | kills | tactics.rs / adv.rs | direct / experimental | `kills after plant / kills` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `economy.enemy_value_destroyed` | rounds | tactics.rs / adv.rs | direct / experimental | `Σ victim value / rounds` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `economy.value_at_death` | deaths | tactics.rs / adv.rs | direct / experimental | `median(own value at death)` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `economy.save_rate` | rounds | tactics.rs / adv.rs | contextual / experimental | `rounds lost and survived / rounds lost` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `impact.round_win_with_kill` | rounds | winprob.rs | contextual / experimental | `rounds won with ≥ 1 kill / rounds with ≥ 1 kill` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `impact.multikill_conversion` | rounds | winprob.rs | contextual / experimental | `rounds won with ≥ 2 kills / rounds with ≥ 2 kills` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `impact.opening_kill_conversion` | rounds | winprob.rs | contextual / experimental | `rounds won after own opening kill / opening kills` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `impact.opening_death_loss_rate` | rounds | winprob.rs | contextual / experimental | `rounds lost after own opening death / opening deaths` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `opening.traded_rate` | rounds | tactics.rs / adv.rs | direct / experimental | `traded opening deaths / opening deaths` ; trade_window = 5 s | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `opening.timing` | rounds | tactics.rs / adv.rs | direct / experimental | `median(t_first_kill − t_live)` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `general.alive_share` | rounds | tactics.rs / adv.rs | direct / experimental | `Σ time alive / Σ live round time` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `general.first_contact_time` | rounds | tactics.rs / adv.rs | direct / experimental | `median(first engagement − t_live)` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `trading.trader_distance` | trades | info.rs + aim.rs | direct / experimental | `median(\|trader − traded death\|)` ; trade_window = 5 s | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `movement.jumps_per_round` | rounds | tactics.rs / adv.rs | direct / experimental | `ground → air transitions / rounds` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `positioning.nearest_teammate_distance` | rounds | tactics.rs / adv.rs | direct / experimental | `median(min \|p − teammate\|), 1 s` ; every = 1 s | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `objective.bomb_drops_per_carry` | rounds | tactics.rs / adv.rs | direct / experimental | `drops / rounds carried` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `objective.plant_timing` | plants | tactics.rs / adv.rs | direct / experimental | `median(t_planted − t_live)` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `objective.defuse_duration` | defuses | tactics.rs / adv.rs | direct / experimental | `median(t_defused − t_defuse_started)` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `utility.enemies_per_flash` | flashes | tactics.rs / adv.rs | direct / experimental | `enemies blinded / flashes thrown` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `utility.self_flash_rate` | flashes | tactics.rs / adv.rs | direct / experimental | `flashes blinding the thrower / flashes thrown` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `utility.wasted_flash_rate` | flashes | tactics.rs / adv.rs | direct / experimental | `flashes with no enemy blinded / flashes thrown` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `utility.smoke_time_per_round` | rounds | tactics.rs / adv.rs | direct / experimental | `Σ smoke duration / rounds` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `utility.first_throw_time` | rounds | tactics.rs / adv.rs | direct / experimental | `median(first throw − t_live)` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `teamplay.damage_contribution_rate` | kills | tactics.rs / adv.rs | direct / experimental | `team kills of enemies damaged first / team kills of enemies` | formulas::extra_context_metrics, advanced::components_match_the_engines |
| `adapt.position_repeat_rate` | deaths | tactics.rs / adv.rs | contextual / experimental | `deaths near an earlier death / deaths` ; repeat_radius = 400 u | advanced::components_match_the_engines |
| `adapt.kill_position_repeat_rate` | kills | tactics.rs / adv.rs | contextual / experimental | `kills near an earlier kill / kills` ; repeat_radius = 400 u | advanced::components_match_the_engines |
| `rating.s_movement` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_decision` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_space` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_team` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_awareness` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_utility` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_economy` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_adapt` | rounds | scores.rs | derived / experimental | `mean of 2x/(x+m) (or 2m/(x+m)) over ≥ 2 components; Σ rounds·S / Σ rounds` ; docs/s-scores.md ; min_components = 2 ; min_sample = 5 | advanced::subscores_are_bounded_and_centred_on_the_lobby |
| `rating.s_rating_v2` | rounds | rating.rs | derived / experimental | `Σ wᵢ · 2xᵢ/(xᵢ + refᵢ), shrunk (n·S + 10)/(n + 10)` ; docs/s-rating.md | advanced::components_match_the_engines |
