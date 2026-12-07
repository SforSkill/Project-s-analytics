# Fiches des statistiques

Version des formules : `ANALYSIS_VERSION = 2`. Code : `crates/ps-analytics/src/stats.rs`. Tests : `crates/ps-analytics/tests/formulas.rs` (valeurs calculées à la main) et `tests/golden.rs` (matchs réels de bots).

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
| `survival` | `rounds survived / rounds` (un round compte une fois même avec plusieurs morts, dans un mode avec réapparition) | | |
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

## Statistiques détaillées

Code : `crates/ps-analytics/src/detail.rs` (cumuls) et `collect.rs` (mesures prises à chaque tick pendant la re-simulation). Tests : `crates/ps-analytics/tests/detail.rs` (valeurs calculées à la main) et `tests/golden.rs` (comptages figés pour chaque joueur des matchs de référence). Sortie : `players[].detail` dans `match.json` ; les tirs (`shots.json`) et les apparitions d'ennemis (`sightings.json`) sont écrits à part.

Toutes ces mesures sont lues dans l'état de la simulation au tick où elles se produisent, à 128 Hz. Elles ne sont ni estimées ni déduites de la piste web, qui est échantillonnée. Les règles communes ci-dessus s'appliquent : rounds live uniquement, une touche sur un coéquipier compte comme un raté, un team kill n'est pas un kill.

### Mouvement au tir (`movement`)

Chaque tir reçoit une catégorie (`shots.json`, champ `movement`), d'après la vitesse horizontale du tireur et la vitesse précise de l'arme (`accurate_fraction × max_speed`, règle exacte de la simulation) :

| Catégorie | Règle |
|---|---|
| `air` | tireur pas au sol |
| `moving` | au sol, au-dessus de la vitesse précise |
| `counter_strafe` | à la vitesse précise ou en dessous, au-dessus dans les `STOP_WINDOW_S` = 0,3 s précédentes, et au moins un tick de ce freinage où une touche de déplacement s'oppose à la vitesse (produit scalaire de la direction demandée par les touches et de la vitesse < 0, vitesse > `STILL_SPEED`) |
| `stopped` | même chose, sans touche opposée : arrêt par la seule friction |
| `static` | à la vitesse précise ou en dessous pendant toute la fenêtre |

- `counter_strafe_pct` = `counter_strafe` / (`counter_strafe` + `stopped`) : part des arrêts faits au counter-strafe.
- `moving_pct` = (`moving` + `air`) / tirs.
- `mean_stop_ms` : temps moyen entre le dernier tick au-dessus de la vitesse précise et le tir (`stop_ms`).
- Chaque catégorie donne ses tirs et ses touches, donc sa précision.

### Spray (`spray`)

- Rang de la balle = `floor(recoil_index) + 1` (1 = première balle).
- Tranches `SPRAY_BUCKETS` : 1, 2–3, 4–6, 7–10, 11 et plus.
- Pour chaque tranche : tirs, touches et précision.

### Zones touchées et armes (`hit_groups`, `weapons`)

- `hit_groups` : touches sur un ennemi, par zone (tête, torse, ventre, bras, jambes).
- `weapons` : pour chaque arme, kills, kills à la tête, tirs, touches, touches à la tête, dégâts des balles et précision. Le tri se fait par kills, puis par tirs.

### Placement du viseur (`crosshair`, `sightings.json`)

- **Apparition.** Un ennemi apparaît quand il entre dans la ligne de vue d'un joueur (œil à œil, murs et smokes compris, avec la fonction de visibilité de la simulation), après en être sorti depuis au moins `SIGHTING_GAP_S` = 0,5 s. Une mort remet la ligne de vue à zéro.
- **Mesures à l'apparition :**
  - angle entre la visée et l'œil de l'ennemi (`error`), calculé `atan2(|u×v|, u·v)` (exact près de 0°, contrairement à `acos(u·v)`) ;
  - écart horizontal signé (`yaw_error`, positif quand l'ennemi est à gauche) ;
  - écart vertical signé (`pitch_error`, positif quand le viseur est au-dessus) ;
  - distance ;
  - `mutual` : l'ennemi voyait déjà le joueur.
- **Base des chiffres de placement.** Seules les apparitions devant le joueur (`error` < 90°) comptent. Celles de dos sont comptées dans `sightings`, sans plus.
- `preaim_pct` : part des apparitions avec `error` ≤ `PREAIM_DEG` = 5° (viseur déjà sur l'angle).
- **Hauteur du viseur :**
  - `median_pitch_error` : médiane de l'écart vertical ;
  - `too_high_pct` et `too_low_pct` : part des apparitions où cet écart dépasse ±`HEIGHT_TOLERANCE_DEG` = 2°.
- `median_reaction_ms` : médiane du temps entre l'apparition et le premier tir du joueur, si ce tir arrive dans les `REACTION_WINDOW_S` = 1,5 s.
- `median_damage_ms` : même calcul pour les premiers dégâts sur cet ennemi.
- **Duels.**
  - `duels_won` et `duels_lost` : lequel des deux tue l'autre en premier dans les `DUEL_WINDOW_S` = 3 s.
  - `seen_first_won` et `seen_first_lost` : le même calcul, limité aux duels où le joueur a vu l'ennemi le premier.

### Contexte des kills (`kills`, `KillRec.context`)

Lu au tick du kill :

| Champ | Règle |
|---|---|
| `through_smoke` | le segment entre l'œil du tueur et le torse de la victime traverse une smoke active (même test que la visibilité de la simulation) |
| `while_blind` | opacité du flash du tueur > `BLIND_ALPHA` = 0,5 |
| `blind_victim` | même règle pour la victime |
| `airborne`, `crouched` | état du tueur |
| `moving` | la balle qui tue est un tir `moving` ou `air` |
| `wallbang` | la balle a traversé une surface |
| `close`, `mid`, `long` | distance < 500 u, < 1 500 u, au-delà (`DISTANCE_BUCKETS`) |
| `flash_assists` | la victime était aveuglée par le flash d'un coéquipier du tueur, autre que lui : le lanceur gagne l'assist |

### Entrées (`entry`)

- `attempts` : rounds où le joueur prend le premier duel du round, qu'il le gagne ou le perde.
- `attempt_pct` = `attempts` / rounds.
- `success_pct` = gagnés / `attempts`.

### Temps (`time`)

- **Mesure.** Secondes de round live passées en vie, mesurées à chaque tick.
- **États de mouvement**, exclusifs et testés dans cet ordre :
  1. `air` : pas au sol ;
  2. `crouch` : accroupi ;
  3. `still` : vitesse < `STILL_SPEED` = 10 u/s ;
  4. `walk` : touche de marche tenue ;
  5. `run` : tous les autres cas.
- **États d'aveuglement**, qui s'ajoutent aux états de mouvement :
  - `blind` : opacité du flash > 0,5 ;
  - `white` : opacité > `WHITE_ALPHA` = 0,95, écran blanc.
- `distance` : distance parcourue sur le plan.

### Utilitaires (`utility`)

- `thrown` : grenades lancées, par type.
- `damage` : dégâts sans zone touchée sur un ennemi, c'est-à-dire grenades et feu.
- `enemies_flashed`, `enemy_blind_seconds` et `flash_assists`.
- `unused_at_death` : valeur des grenades achetées dans le round et pas encore lancées au moment de la mort. Seuls les achats sont enregistrés : une grenade gardée d'un round précédent n'est pas comptée.

### Économie (`economy`, `RoundPlayer.buy`)

- **Type d'achat du round**, d'après la valeur de l'équipement au début du live, aux prix du catalogue chargé :
  - `eco` : sous le prix casque + gilet ;
  - `full` : à partir du prix fusil + casque + gilet ;
  - `force` : entre les deux.
- Pour chaque type d'achat : rounds, rounds gagnés, kills et dégâts.
- `spent` : somme des prix des achats du round (`BuyRec.price`). Un casque acheté sur un gilet plein coûte le prix de l'amélioration.
- `value_killed` : valeur de l'équipement des ennemis tués.
- `value_lost` : valeur de l'équipement du joueur à ses morts.
- `value_ratio` = `value_killed` / `value_lost`.
- `damage_per_1000` = dégâts / (valeur totale de l'équipement / 1 000).

Correction de la version 2 : `money_spent` valait 0 en version 1. Les bots achètent au tick où le round s'ouvre, avant que l'événement d'ouverture ne soit lu. Les achats sont maintenant rattachés au round des règles, et la dépense est la somme de leurs prix.

### Limites

- L'écart de visée est mesuré vers l'œil de l'ennemi, pas vers sa hitbox de tête exacte. L'écart vertical a donc un biais constant de quelques unités.
- Une apparition ne dit pas ce que le joueur pouvait voir à l'écran : le champ de vision et l'opacité partielle d'un flash ne sont pas pris en compte. Les apparitions de dos sont exclues des chiffres de placement.
- Matchs de bots : toutes ces mesures décrivent l'IA, pas un joueur.

## Registre et agrégation sur plusieurs matchs

Depuis l'analyse v2 + registre (catalogue v1), chaque statistique ci-dessus a une définition officielle dans le registre des métriques ([metrics.md](metrics.md), généré depuis `registry.rs`). Le registre publie, pour chaque joueur et chaque match, les **composantes additives** de chaque métrique (`players[].metrics`, `players[].samples`) : le site les additionne et ne recalcule aucune formule. Les comptes bruts derrière les ratios (`stats.counts`, `detail.crosshair.preaimed`…) sont publiés pour la même raison. Les intervalles d'incertitude sont décrits dans [inference.md](inference.md).


## Intelligence (version 0.1, en attente de données humaines)

Six modules purs, sans E/S, testés sur des cas à forme close dans `tests/formulas.rs` (module `intelligence`). **Aucun seuil n'est calibré** : il n'existe pas encore de match humain. Chaque résultat porte la version de son module, que la lignée (`quality`) enregistre.

Dans `match.json` (champs facultatifs, absents des analyses plus anciennes) :
- `players[].role` : rôles de chaque joueur dans son équipe (`role::infer`) ;
- `players[].dna` et `players[].dna_counts` : ADN du match et les comptages qui le produisent. Un match seul n'a pas de population : les percentiles valent `null`. Le site additionne `dna_counts` sur les matchs d'un joueur ;
- `players[].drills` : exercices générés depuis les conseils du coach (`drills::session`) ;
- `quality` et `lineage` : qualité des données et lignée de l'analyse.

L'arbre de compétences (`skills`) n'est pas écrit dans `match.json` : son contenu et ses seuils ne sont pas encore définis. Le laboratoire (`experiment`) attend des séries appariées de matchs humains.

### Laboratoire d'expériences (`experiment`)

Comparer une condition B à une condition A sur une métrique, par exemple deux sensibilités, deux réglages de viseur ou deux routines d'échauffement.

| Méthode | Formule | Quand | `None` |
|---|---|---|---|
| `welch` | d = x̄_B − x̄_A, se² = s²_A/n_A + s²_B/n_B, ddl de Welch–Satterthwaite, p bilatéral de Student, IC d ± t_q·se | deux groupes indépendants, variances différentes | moins de 2 valeurs par bras, ou se = 0 |
| `bootstrap_diff` | IC par percentiles de x̄*_B − x̄*_A sur R tirages avec remise dans chaque bras, graine fixée | distribution inconnue, petits échantillons | bras vide, R < 100 |
| `permutation_test` | p = (c + 1)/(R + 1), c = nombre de réétiquetages avec \|d*\| ≥ \|d\| | test sans hypothèse de loi | bras vide, R < 100 |
| `beta_binomial` | a priori Beta(α, β), a posteriori Beta(α + k, β + n − k), P(p_B > p_A) par la somme exacte de Miller (2015) | taux de réussite : duels, lineups, headshots | k > n, α non entier |
| `abba` | par sujet e = ((B₁ + B₂) − (A₁ + A₂))/2 et dérive δ = (A₂ − A₁)/3, puis t à un échantillon sur les e | même joueur dans les deux conditions, avec échauffement ou fatigue | aucun sujet ; t, p et IC à `None` sous 2 sujets ou à variance nulle |

- Une dérive linéaire δ par bloc s'annule exactement dans e. Le test le vérifie avec deux sujets de dérives +1 et −0,5.
- `assign(n, seed)` répartit les sujets en deux bras équilibrés, A recevant n/2 sujets arrondi à l'inférieur, dans un ordre tiré.
- Les tirages utilisent SplitMix64 et les fonctions transcendantes passent par `DetMath` : mêmes entrées, même résultat sur toute machine.
- Fonctions spéciales, vérifiées contre des formes closes : ln Γ (Lanczos), I_x(a, b) (fraction continue de Lentz), p de Student, quantile par bissection.

### ADN joueur (`dna`)

Dix axes, chacun un rapport de sommes calculé sur `DnaCounts`, additif sur plusieurs matchs :

| Axe | Calcul | Échantillon minimum |
|---|---|---|
| `kills_per_round` | kills / manches | 20 manches |
| `damage_per_round` | dégâts / manches | 20 manches |
| `survival` | manches survécues / manches | 20 manches |
| `opening_rate` | duels d'ouverture / manches | 20 manches |
| `opening_success` | duels d'ouverture gagnés / duels | 10 duels |
| `trade_rate` | trade kills / manches | 20 manches |
| `first_bullet_accuracy` | premières balles touchées / premières balles | 50 |
| `head_hit_share` | touches à la tête / touches | 50 |
| `accurate_speed_share` | tirs à la vitesse précise / tirs | 100 |
| `enemies_flashed_per_round` | ennemis aveuglés / manches | 20 manches |

- Le percentile (`inference::percentile_rank`, rang moyen pour les ex æquo) n'existe que si la fiabilité est `low` ou `good` **et** si la population compte au moins `MIN_POPULATION` = 30 joueurs.
- `similarity` : cosinus des percentiles centrés sur 0,5, calculé sur au moins 4 axes communs.
- `traits` : les axes les plus éloignés de la médiane, ex æquo départagés par identifiant.

### Rôles (`role`)

Pour chaque rôle, la part du joueur dans les événements de son équipe, comparée à une part égale (lift = part × taille de l'équipe) :

| Rôle | Événements |
|---|---|
| Entry | duels d'ouverture |
| Support | ennemis aveuglés |
| Trader | trade kills |
| Closer | situations de clutch |

- Un rôle est tenu si le joueur a joué au moins 10 manches, compte au moins 3 événements, si l'équipe en compte au moins 8 et si le lift atteint au moins 1,5.
- Le rôle principal est celui dont le lift est le plus fort.
- La comparaison reste interne à l'équipe : elle n'a pas besoin de population, mais les seuils sont raisonnés, pas calibrés.

### Arbre de compétences (`skills`)

- L'arbre (compétences, prérequis, critères min/max avec un échantillon minimum) est du contenu fourni par l'appelant.
- `check` refuse :
  - un identifiant en double,
  - un prérequis inconnu,
  - un cycle (tri de Kahn déterministe),
  - un critère sans borne finie.
- Statuts :
  - `locked` : un prérequis n'est pas maîtrisé ;
  - `available` : un critère n'est pas atteint ;
  - `not_enough_data` : aucun critère échoué, mais au moins un sans assez d'échantillon (jamais compté comme un échec) ;
  - `mastered`.

### Entraînement généré (`drills`)

D'abord les conseils « improve » du coach, dans leur ordre, puis les axes ADN faibles (percentile ≤ 0,25 avec fiabilité `good`), du plus faible au moins faible. Un seul exercice de chaque type, 3 au plus, joués dans le profil de règles `training` :

| Source | Exercice | Critère de réussite |
|---|---|---|
| `shooting_while_moving` | contre-strafe | `accurate_speed_share` ≥ 0,85 (règle de vitesse précise de la simulation) |
| `spray_control` | spray | `spray_accuracy` ≥ précision de la première balle du joueur − 0,15 (ses propres chiffres) |
| `opening_duels_lost` | préaim d'angles | `opening_success` ≥ 0,5 |
| `team_flashes` | lineups (moteur de lineups et `setpos`/`setang`/`setstance`) | 0 coéquipier aveuglé |
| `team_damage` | discipline du viseur | 0 dégât d'équipe |
| axe ADN faible | flicks, niveau tête, contre-strafe, lineups, préaim | percentile de l'axe ≥ 0,5 |

### Qualité des données et lignée (`quality`)

| Code | Gravité | Effet |
|---|---|---|
| `validation_failed` | bloquante | les statistiques du match ne sont pas fiables |
| `truncated` | exclusion | replay coupé : hors population et classements |
| `bots_only` | exclusion | aucun humain |
| `unfinished` | exclusion | match non terminé |
| `short_match` | exclusion | moins de `rating::MIN_ROUNDS` manches jouées |
| `bots_present` | info | les bots ne sont jamais dans `population_pids` |

- La lignée enregistre :
  - le hash SHA-256 du replay (`match_id`),
  - la version du jeu,
  - l'empreinte des données,
  - le hash d'état final de la re-simulation,
  - `analysis_version`,
  - la version de chaque module.
- `stale` liste les raisons de recalculer une analyse stockée. Il refuse de comparer deux matchs différents.

## Analyse v4 : contexte, conversions et adaptabilité

Calculées sur les rounds joués en direct, kills sur un adversaire seulement. Tests : `formulas::extra_context_metrics`, `formulas::kast_after_a_loss_a_win_and_a_losing_streak`, `advanced::components_match_the_engines`. Liste complète, unités et formules : [metrics.md](metrics.md).

### Contexte des morts, vu par la victime (`extra.rs`)

`death.while_blind_share`, `death.through_smoke_share`, `death.wallbanged_share`, `death.headshot_share` : part des morts avec l'état correspondant de `KillRec` (même source que les parts de `kills`, mais du côté de la victime). `death.height_disadvantage_share` : le tueur était au moins `HEIGHT_DELTA` = 64 u plus haut (axe vertical y) ; le dénominateur ne compte que les morts dont la position du tueur est connue. `death.time_in_round` et `kills.time_in_round` : médianes du temps écoulé depuis le début du round. `death.distance` : médiane de la distance 3D tueur–victime.

### Kills

- `kills.first_bullet_share` : un tir du tueur au tick du kill avec un indice de recul nul. Les kills sans tir à ce tick (grenade, feu) sortent du dénominateur.
- `kills.one_hit_share` : un seul événement de dégâts du tueur sur la victime dans le round, jusqu'au kill.
- `kills.height_advantage_share` : définition symétrique de celle de la mort en contrebas.

### Conversions (association, pas causalité)

- `impact.round_win_with_kill` : rounds gagnés parmi ceux avec au moins un kill du joueur.
- `impact.multikill_conversion` : la même chose avec au moins deux kills.
- `impact.opening_kill_conversion` : rounds gagnés après une ouverture du joueur.
- `impact.opening_death_loss_rate` : rounds perdus après sa mort d'ouverture.
- `opening.traded_rate` : morts d'ouverture vengées, avec la fenêtre d'échange de `stats::trades` (5 s).
- `opening.timing` : moment du premier kill quand le joueur y est impliqué.

### Économie, survie, objectifs

- `economy.save_rate` : rounds perdus par l'équipe et terminés en vie.
- `economy.enemy_value_destroyed` : Σ `victim_value` des kills, par round.
- `economy.value_at_death` : médiane de la valeur portée à la mort.
- `general.alive_share` : temps en vie sur le temps de jeu des rounds.
- `general.first_contact_time` : premier engagement (ligne de vue) du round.
- `objective.post_plant_kill_share` : kills après l'événement `planted` du round.
- `objective.plant_timing` : moment de la pose.
- `objective.defuse_duration` : du dernier `defuse_started` du joueur au `defused`.
- `objective.bomb_drops_per_carry` : événements `dropped` (morts comprises) par round où le drapeau `HAS_BOMB` du joueur a été vu.

### Espacement, mouvement, utilitaires, équipe

- `positioning.nearest_teammate_distance` : médiane, échantillonnée chaque seconde en vie, de la distance horizontale au coéquipier vivant le plus proche.
- `movement.jumps_per_round` : transitions sol → air en vie entre deux échantillons de piste. Échantillonnage tous les `track.every` ticks : un saut plus court que l'intervalle est manqué.
- Flashs : un aveuglement est rattaché à la flash du même lanceur dont la détonation est à 2 ticks près.
  - `utility.enemies_per_flash` : adversaires aveuglés par flash.
  - `utility.self_flash_rate` : flashs qui ont aveuglé le lanceur.
  - `utility.wasted_flash_rate` : flashs sans aucun adversaire aveuglé.
- `utility.smoke_time_per_round` : Σ (dissipation − détonation) des fumées lancées.
- `utility.first_throw_time` : premier utilitaire lancé dans le round.
- `teamplay.damage_contribution_rate` : adversaires tués par un coéquipier que le joueur avait touchés avant dans le round.
- `trading.trader_distance` : distance horizontale entre le joueur au moment où il venge un coéquipier et l'endroit où ce coéquipier est mort.

### Adaptabilité et prévisibilité

- `adapt.after_loss_kast`, `adapt.after_win_kast`, `adapt.after_streak_kast` : KAST dans les rounds qui suivent, pour l'équipe du joueur, un round perdu, un round gagné, ou au moins deux rounds perdus d'affilée. Le premier round du match n'a pas de précédent.
- `adapt.position_repeat_rate` (morts) et `adapt.kill_position_repeat_rate` (kills) : part des événements à moins de `REPEAT_RADIUS` = 400 u d'un événement antérieur du même joueur, du même côté, dans un autre round. C'est un indicateur indirect de prévisibilité : la navmesh manque pour parler de positions nommées.

### Sous-scores S-* (`scores.rs`)

Voir [s-scores.md](s-scores.md).

## Analyse v4 : pression, espace, valeur économique, frictions

Toutes ces métriques sont expérimentales ou en attente de données (`needs_data`, avec un modèle). Leurs seuils sont documentés dans les paramètres du registre ; aucun n'est calibré sur des matchs humains.

- **Fenêtre de pression** (`extra.rs`) : elle commence au kill qui laisse le joueur seul dans son camp face à au moins un adversaire, et finit à sa mort ou à la fin du round. Il y a une fenêtre par camp et par round, comme pour `stats::clutches`.
- **`clutch.pressure_aim_delta`** = Σ (touché − précision du joueur hors pression, dans le même match) / tirs sous pression. Il s'agit d'un ratio de sommes, agrégeable d'un match à l'autre : le joueur est comparé à lui-même.
- **`clutch.pressure_movement_delta`** : même construction, avec les tirs au sol à la vitesse précise.
- **`clutch.pressure_decision_delta`** : même construction, avec les morts en ligne de vue d'au moins deux adversaires (expositions de la simulation). C'est un indicateur indirect d'exposition, pas un jugement de la décision.
- **`movement.counter_strafe_timing`** : médiane du temps entre le retour à la vitesse précise et le tir, sur les tirs classés « contre-strafe » (`collect.rs`, fenêtre de 0,3 s, résolution : le tick).
- **`utility.overlap`** : part des fumées qui éclatent dans le rayon d'une fumée encore active d'un coéquipier. C'est une approximation géométrique, sans calcul de visibilité.
- **`teamplay.bad_spacing_rate`** : deux coéquipiers à moins de 300 u l'un de l'autre, tués par le même adversaire en moins de 2 s. L'incident est attribué à la première victime.
- **`teamplay.premature_exposure_rate`** : mort pendant qu'une flash d'un coéquipier était en l'air, si elle éclate dans les 1,5 s suivantes à moins de 1200 u. Ces deux nouveaux types entrent dans le TIS (`teamplay.interference_score`, version 2). Ils n'entrent pas dans `teamplay.incident_consequence_rate`, parce qu'ils sont définis par une mort.
- **`duels.execution_quality`** = (victoires − Σ xD) / duels décidés.
- **`duels.lost_advantage_rate`** = duels perdus avec xD ≥ 0,6 / duels avec xD ≥ 0,6.
- **`impact.space_value`** : variation des kills de coéquipiers sur des adversaires qui avaient touché le joueur dans les 3 s précédentes, quand le joueur ne les avait pas touchés. Elle est partagée entre les joueurs concernés et ne fait pas partie de la somme conservée.
- **`impact.economic_value`** = Σ rounds [p(camp) − p(camp | équipement − celui du joueur)] au passage en live. C'est une méthode marginale, pas une part additive. Elle vaut 0 avec le modèle à information limitée, qui ne voit pas l'équipement.
- **`impact.team_enablement`** = assist_value + utility_value + space_value.
- **`impact.contribution_above_expected`** = (WPA net − rounds · moyenne du lobby du WPA net par round) / rounds. Sa somme sur le lobby est nulle (test `advanced::wpa_is_conserved_round_by_round`).
