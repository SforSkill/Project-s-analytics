# Rapport : site, analyse, replay et écosystème compétitif

État au 04/12/2026. Ce rapport répond au master plan « website, analytics, replay & competitive ecosystem ». Il distingue ce qui est **fait et vérifié**, ce qui est **fait mais non vérifié**, et ce qui **n'est pas fait**. Les mesures citées viennent de [benchmarks.md](benchmarks.md) ; aucune donnée de joueur réel n'a été utilisée (il n'en existe pas encore : les seuls matchs sont des matchs de bots, étiquetés comme tels).

## 1. Résumé

- **Le replay existait déjà** sous forme d'entrées (`.psrp`) enregistrées par le serveur. Plutôt que d'ajouter de l'instrumentation dans la boucle 128 Hz, l'analyse **re-simule** le match après coup et récupère chaque événement et chaque état autoritaire. Coût ajouté au serveur : **zéro**.
- **Constat majeur, mesuré** : la simulation v0.3.0 (celle du jeu actuel) **n'est pas déterministe entre machines**. `sin`, `cos`, `exp`, `powf`… passent par la libm de l'hôte. Les mêmes replays donnent des matchs différents sur glibc 2.35 (CI) et glibc 2.43 (local). Correctif : `ps_types::DetMath` (crate `libm`, Rust pur), appliqué à 35 appels. Les références enregistrées en local passent à l'identique sur la CI.
- **Livré** :
  - `ps-analyze` : statistiques documentées, S-Rating 0.1 non calibré, highlights, validation croisée, pistes `PSWR` ;
  - les pages `/matches` du site, avec un replay 2D dans le navigateur.
- **Non livré** :
  - comptes, Elo, équipes et esport : Project-s-core n'existe pas ;
  - académie et méta ; le viewer 3D existe en version schématique ([Project-s-website#6](https://github.com/SforSkill/Project-s-website/pull/6)) ; le coach existe en version 0.1 (règles déterministes, [coach.md](coach.md)) ;
  - benchmark concurrentiel approfondi : une première version, à partir de sources publiques, est dans [competitive-benchmark.md](competitive-benchmark.md).
- **Rien n'est mergé.** Quatre PR sont ouvertes, avec une CI verte sur chacune.

## 2. Pull requests et ordre de merge

| Ordre | PR | Contenu | Avant merge |
|---|---|---|---|
| 1 | [Project-s-protocol#3](https://github.com/SforSkill/Project-s-protocol/pull/3) | `ps_types::DetMath` (sin, cos, tan, asin, acos, atan, atan2, exp, ln, powf, hypot en f32 et f64) | Squash recommandé : deux commits, le second ajoute `detmath.rs` oublié par le premier |
| 2 | — | Tag protocol `v0.2.0` | |
| 3 | [Project-s-simulation#8](https://github.com/SforSkill/Project-s-simulation/pull/8) | Tous les appels trigonométriques et exponentiels passent par DetMath (hitreg, sensibilité, IA des bots, dispersion, dégâts) | Remplacer l'épinglage par révision (`7c7a873`) par le tag `v0.2.0` ; publier la simulation 0.4.0 |
| 4 | — | Client et serveur sur la simulation 0.4.0 | Nécessaire pour que les replays **enregistrés** soient analysables sur n'importe quelle machine |
| 5 | [Project-s-analytics#1](https://github.com/SforSkill/Project-s-analytics/pull/1) | `ps-analytics`, `ps-analyze`, documentation, références | Ré-épingler sur les tags et régénérer les références si la simulation a changé ([testing.md](testing.md)) |
| 6 | [Project-s-website#5](https://github.com/SforSkill/Project-s-website/pull/5) | Pages de match, replay 2D, conseils du coach, routes de données | **Le merge sur `main` déploie en production** |
| 7 | [Project-s-website#6](https://github.com/SforSkill/Project-s-website/pull/6) | Vue 3D schématique du replay (empilée sur #5) | Inspecter le rendu à l'œil ; merger après #5 |

La branche `exp/deterministic-math` de Project-s-analytics est identique à un commit de la PR #1 et peut être supprimée.

Changement de comportement à annoncer : DetMath change les derniers bits de certains calculs. Les replays enregistrés avec la simulation 0.3.0 ne se rejouent donc plus à l'identique avec la 0.4.0. C'était déjà le cas d'une machine à l'autre ; ce sera désormais constant sur toutes les machines.

## 3. Ce qui est fait

### 3.1 Analyse (Project-s-analytics)

| Fonction | État | Preuve |
|---|---|---|
| Re-simulation d'un `.psrp` et collecte des événements (tirs, dégâts, kills, grenades, bombe, rounds, économie) | Fait | `tests/golden.rs` (deux matchs de bots réels, 28 et 23 rounds) |
| Statistiques : K/D, ADR, KAST, HS %, ouvertures, trades, multi-kills, clutchs, précision, première balle, vitesse au tir, flashs, économie | Fait, formules documentées | [statistics.md](statistics.md), `tests/formulas.rs` (valeurs calculées à la main) |
| Validation croisée avec les compteurs de la simulation | Fait | Un écart marque le match en échec (`validation.checks`) |
| S-Rating 0.1, explicable par composante | Fait, **non calibré** | [s-rating.md](s-rating.md) |
| Highlights (multi-kills, clutchs, ouvertures…) | Fait | `highlights.rs`, références |
| Coach 0.1 : conseils déterministes (tir en mouvement, spray, duels d'ouverture, flashs et dégâts sur les coéquipiers), avec échantillon et moments du replay | Fait, seuils non validés sur des matchs réels | [coach.md](coach.md), `tests/coach.rs`, références |
| Piste de replay web `PSWR` v1 (32 Hz, 14 o par joueur et par échantillon) | Fait | [web-replay-format.md](web-replay-format.md) : erreur p99 de 0,181 u, max 12,1 u sur 1 087 773 points |
| Idempotence (`match_id` = SHA-256), écriture atomique, fichier coupé | Fait | `tests/golden.rs` |
| Refus d'un replay aux données incompatibles | Fait | `AnalyzeError::Fingerprint` |
| CI : lint, tests, deny, release-check | Fait, vert | PR #1 |

### 3.2 Déterminisme (Project-s-protocol, Project-s-simulation)

| Fonction | État | Preuve |
|---|---|---|
| `DetMath` et remplacement des 35 appels | Fait | CI Ubuntu et Windows verte sur protocol#3 et simulation#8 |
| Analyse identique entre glibc 2.43 et glibc 2.35 | Vérifié | Références enregistrées en local, passées sur la CI d'analytics |
| Identique entre Linux et Windows sur un match complet | **Non vérifié** | La CI Windows exécute les tests de la simulation, pas la comparaison des références d'analytics |

### 3.3 Site (Project-s-website)

| Fonction | État | Preuve |
|---|---|---|
| `/matches` (liste) et `/matches/{id}` : tableau des scores, rounds, kills, highlights, plan de la carte | Fait | `tests/Feature/MatchesTest.php` (exécuté sur la CI, pas en local) |
| Replay 2D : canvas unique, interpolation, grenades, bombe, sélection du round, liens partageables `?round=&tick=&player=`, préchargement du round suivant | Fait | `tests/e2e/matches.spec.ts` (Playwright, CI), `tests/js/pswr.test.ts` |
| Pistes servies en gzip (`application/vnd.project-s.pswr`) | Fait | Vérifié par le test e2e |
| Pages de match en `noindex`, hors du sitemap (noms de joueurs, données de bots) | Fait | |
| Rendu visuel du replay inspecté à l'œil | **Non fait** | Seuls les tests automatisés ont été exécutés |

## 4. Mesures principales

Mesuré sur un VPS partagé de 4 vCPU (Haswell), deux exécutions par mesure, détail dans [benchmarks.md](benchmarks.md).

| Mesure | Valeur |
|---|---|
| Analyse de `de_foundry-s7` (28 rounds, 1 496 s de jeu) | 8,81 s / 8,49 s, soit ~170× le temps réel, 26 Mo de RSS |
| Analyse de `aim_redline_ps-s7` (23 rounds, 2 201 s) | 6,46 s / 6,34 s, soit ~345× le temps réel, 35 Mo |
| `.psrp` « équivalent humain », 10 joueurs, 28 rounds | 60,2 Mo bruts, 16,7 Mo gzip, 13,3 Mo zstd |
| Sorties d'analyse par match | ~1,3 Mo gzip (`match.json` 85 Ko, pistes 1,17 Mo, tirs 63 Ko) |
| Stockage estimé pour 1 000 matchs par jour | ~15 Go/jour |
| `recorder.step()` dans le tick, 10 joueurs | moyenne 2,1–4,2 µs (≤ 0,05 % du budget de 7,81 ms), p99 13–48 µs, pics de 0,85–1,8 ms |

Une écriture disque sur un thread dédié a été prototypée et mesurée : moyenne 2,5 µs, p99 9,4–9,6 µs, pics de 2,3–2,4 ms. Les pics existent dans les deux versions, donc le gain n'est pas démontré. Le prototype n'a pas été intégré ([architecture.md §6](architecture.md#6-coût-de-lenregistrement-dans-le-tick-du-serveur-mesuré)).

## 5. Ce qui n'est pas fait

| Élément du plan | Raison | Prérequis |
|---|---|---|
| Comptes, profils, recherche de joueurs | Project-s-core n'existe pas ; le site n'a ni base de données ni comptes | Core (identité, `AccountId` relié au ticket serveur) |
| Elo/MMR, classements, saisons | Même raison. Le S-Rating ne doit pas alimenter l'Elo sans validation | Core, matchmaking |
| Équipes, tournois, esport | Même raison | Core |
| Viewer 3D complet | Version schématique faite (website#6) : blocs de collision extrudés, joueurs à la taille du hull, smokes ; rendu non inspecté à l'œil | Géométrie détaillée des cartes exportée pour le web |
| Replay Studio (montage, export vidéo) | Seuls les highlights sont détectés | Viewer, puis rendu |
| Coach | Version 0.1 : 6 règles déterministes, avec échantillon et moments du replay ([coach.md](coach.md)) ; seuils non validés sur des matchs réels | Matchs humains pour revoir les seuils |
| Académie | Pas commencée | Coach, contenus pédagogiques |
| Page méta (armes, cartes, économie) | Agrégats impossibles sans matchs réels | Volume de matchs humains |
| Vue « ce que le joueur pouvait voir » | `Sim::visible` le permet, non implémenté | |
| Calibrage du S-Rating, composante « probabilité de victoire du round » | Il faut des données réelles | Matchs humains |
| Benchmark concurrentiel approfondi | Première version faite à partir de sources publiques ([competitive-benchmark.md](competitive-benchmark.md)) ; CStonx non identifié, aucun produit essayé avec un compte | Comptes d'essai |
| Transfert des replays vers le stockage objet, worker d'analyse | Infrastructure non créée | Core / infra |

## 6. Grille comparative honnête

Comparaison avec ce qu'offrent les plateformes d'analyse de jeux tactiques. La colonne de droite décrit **Project S aujourd'hui**, pas une ambition. Les fonctionnalités concurrentes sont indiquées à titre général ; elles sont détaillées, avec leurs sources, dans [competitive-benchmark.md](competitive-benchmark.md).

| Capacité | Plateformes établies (général) | Project S aujourd'hui |
|---|---|---|
| Source des données | Démos du jeu, souvent sans accès aux internes | Re-simulation autoritaire : chaque tir avec dispersion, recul, vitesse et rembobinage exacts |
| Statistiques de base (K/D, ADR, KAST, HS %) | Oui | Oui, formules publiques et testées |
| Statistiques d'aim (première balle, vitesse au tir) | Oui, souvent estimées | Oui, calculées avec les règles exactes de la simulation |
| Rating de performance | Oui, calibré sur des millions de matchs | Oui mais **non calibré** (0.1) |
| Replay 2D web | Oui | Oui |
| Replay 3D web | Chez certains | Schématique (blocs de collision), en PR |
| Coach / conseils personnalisés | Oui | Version 0.1 : règles déterministes et explicables, sans calibrage |
| Profils, historique, progression | Oui | Non (pas de comptes) |
| Classement / Elo | Oui (souvent celui du jeu) | Non |
| Méta et agrégats | Oui | Non (pas de matchs réels) |
| Volume de données | Très élevé | Nul : matchs de bots uniquement |
| Coût pour le serveur de jeu | Sans objet | Nul (analyse hors serveur) |

Avantage structurel de Project S : l'accès au code de la simulation permet des statistiques exactes plutôt qu'estimées. Retard : tout ce qui dépend de comptes, de volume et de calibrage.

## 7. Risques

| Risque | Impact | Atténuation |
|---|---|---|
| Analyser les replays actuels (simulation 0.3.0) sur une autre machine | Statistiques fausses en silence | Merger les PR de déterminisme et sortir client et serveur 0.4.0 avant d'analyser des matchs réels |
| Changement de version de la simulation | Replays en attente impossibles à analyser avec le nouveau binaire | Un binaire `ps-analyze` par version de simulation (à automatiser) ; refus explicite en cas d'empreinte différente |
| Afficher le S-Rating comme une comparaison entre joueurs | Classement trompeur | Étiquette « non calibré » ; calibrage sur matchs réels avant tout affichage comparatif |
| Noms de joueurs dans des pages publiques | Vie privée | Pages en `noindex` et hors du sitemap ; le Core devra gérer le consentement et la suppression |
| Pics d'ordonnancement de ~1–2 ms sur le serveur | Ticks en retard (budget 7,81 ms) | Indépendants de l'enregistrement ; à mesurer sur la machine de production via `/metrics` |
| Merge du site | Déploiement immédiat en production | Merger en dernier, après validation visuelle du replay |

## 8. Ce qui a été vérifié, et comment

- **Rust** : `cargo test` en local ; `cargo test`, `clippy` et `cargo deny` sur la CI des trois dépôts. La CI tourne sous Linux et Windows pour protocol et simulation.
- **PHP** : PHPUnit et Pint sur la CI uniquement. Aucun PHP n'est installé localement.
- **Front-end** : tests unitaires, tsc et Playwright sur la CI.
- **Non vérifié** :
  - le rendu visuel du replay, inspecté à l'œil ;
  - le déterminisme Linux/Windows sur un match complet ;
  - les coûts mesurés sur la machine de production.
