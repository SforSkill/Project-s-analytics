# Matrice des données

Pour chaque statistique : données → source autoritaire → événement/état → stockage → calcul → exposition → tests.
Toutes les sources sont **autoritaires** (simulation serveur re-simulée) ; aucune donnée client.

| Statistique | Source (simulation) | Stockage | Calcul | Exposé | Tests |
|---|---|---|---|---|---|
| Kills, morts, assists, team kills, suicides | `GameEvent::Kill` | `match.json` `kills[]` | `stats::player_stats` | page match, scoreboard | `formulas.rs` (team kill, KAST), validation croisée avec `Player::stats` |
| Headshots (kills) | `Kill.headshot` | `kills[]` | idem | scoreboard (HS %) | validation croisée |
| Dégâts infligés/reçus, ADR | `GameEvent::Damage.amount` (plafonné à la vie restante) | `damage.json` | somme hors team damage / rounds | scoreboard | `formulas.rs`, validation croisée (`damage`) |
| KAST | kills, assists, trades, survie | `kills[]`, `rounds[].roster` | par round | scoreboard | `formulas.rs` |
| Ouvertures | premier kill du round (hors team kill) | `kills[]` | | scoreboard | `formulas.rs` |
| Trades | kills + fenêtre 5 s | `kills[]` | `stats::trades` | scoreboard | `formulas.rs` (4,9 s / 5,1 s) |
| Multi-kills, clutches 1vN | kills + roster vivant au début du round | `kills[]`, `roster` | `stats::clutches` | scoreboard, highlights | `formulas.rs` |
| Précision, % tête des touches, précision 1re balle | `ShotReport.hit`, `recoil_index` | `shots.json` | touches ennemies / tirs | profil (à venir) | golden |
| Tirs à vitesse précise, vitesse moyenne au tir | `ShotReport.speed`, `WeaponDef.accurate_fraction × max_speed` | `shots.json` | règle exacte de la simulation (pas une estimation) | | golden |
| Flashs sur ennemis/alliés, durée | `GameEvent::Flashed` + `GrenadeDetonated` du même tick | `flashes[]` | attribution au lanceur de la dernière flash du tick | | golden |
| Argent, dépenses, valeur d'équipement | `Player.money`, `Inventory`, prix du catalogue | `rounds[].roster` | début de freeze − début du live | page match (économie) | `formulas.rs` (dépenses) |
| Bombe (plant, defuse, explosion, drop, pickup, tentatives) | `GameEvent::Bomb*`, `PlantStarted`, `DefuseStarted` | `bomb[]` | | timeline | golden |
| Positions, orientation, vie, armure, arme, accroupi, au sol, flashé, porteur, plant/defuse | état `Player` échantillonné | `rNN.pswr` | quantification documentée | replay 2D | `formulas.rs` (aller-retour), `golden.rs` (erreur d'interpolation) |
| Trajectoires de grenades, smokes, feux | `Sim.grenades`, `SmokeVolume.end`, `Fire.end` | `grenades[]` | | replay 2D | golden |
| Score, rounds, raison, MVP | `RoundPhase`, `RoundEnded`, `Match.scores` | `rounds[]`, `meta.score` | | page match | validation `score_matches_rounds` |
| S-Rating | statistiques ci-dessus | `players[].rating` | [s-rating.md](s-rating.md) | scoreboard | `formulas.rs` |

## Événements manquants

Constatés en écrivant l'analyse ; à ajouter dans Project-s-simulation (changement de `GameEvent` = `PROTOCOL_VERSION` + client + serveur dans la même série de PR) :

| Manque | Effet aujourd'hui | Proposition |
|---|---|---|
| `Damage` ne porte pas l'arme | dégâts utilitaires (HE, molotov) non attribuables à coup sûr | champ `weapon: Option<WeaponId>` |
| `Flashed` ne porte pas le lanceur | attribution par tick : ambiguë si deux flashs explosent au même tick | champ `thrower` |
| Pas d'événement de ramassage d'arme | contribution des drops non mesurable | `WeaponPickedUp { player, weapon, dropper }` |
| Déconnexions/reconnexions absentes des événements | présentes dans les entrées du replay (`SimInput::Leave/Join`) mais pas reliées à un compte | les collecter depuis les entrées ; l'identité viendra du Core |
| Pas de télémétrie réseau dans le replay | ping, pertes, corrections non analysables par match | métriques serveur (`/metrics`) séparées des statistiques publiques |

## Non disponible sans calcul supplémentaire

- Visibilité réelle (qui pouvait voir qui) : calculable hors ligne avec `Sim::visible` sur la piste à 128 Hz ; nécessaire pour le temps de réaction, l'acquisition de cible et la vue « informations accessibles au joueur ». Non implémenté.
- Temps de réaction humain : impossible à mesurer depuis l'état serveur seul (latence, interpolation) ; seul un « temps entre visibilité et premier tir côté serveur » sera mesurable, et nommé ainsi.
