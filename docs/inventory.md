# Inventaire et mutualisation (audit du 04/12/2026)

Audit des dépôts SforSkill pour la couche « laboratoire de performance » (registre des métriques, incertitude, espace personnel). Chaque ligne indique une décision : **conserver**, **corriger**, **étendre**, **factoriser**, **fusionner**, **remplacer** ou **supprimer**. CStonx n'a pas pu être identifié (aucune source publique trouvée, aucun dépôt accessible) : rien n'en est repris ([competitive-benchmark.md](competitive-benchmark.md)).

## Matrice

| Fonctionnalité | Implémentation existante | Dépôt | Qualité | Limites | Données nécessaires | Décision | Amélioration | Tests |
|---|---|---|---|---|---|---|---|---|
| Enregistrement des matchs | `ps_sim_net::record` (entrées par tick, `.psrp`) | simulation, server | Bonne, coût mesuré ≤ 0,05 % du tick | Rien côté client (FPS, frametime) | — | Conserver | Télémétrie client : à ajouter séparément, privée par défaut | `replay_reproduces_the_match` |
| Re-simulation et collecte | `analyze.rs`, `collect.rs` | analytics | Bonne : compteurs validés contre `Player::stats` | 1 binaire par version de simulation | `.psrp` + contenu à la même version | Conserver | — | `golden.rs` |
| Déterminisme multiplateforme | `ps_types::DetMath` | protocol, simulation (PR) | Vérifié glibc 2.35/2.43 | Linux/Windows non comparé sur un match complet | — | Conserver | Utilisé aussi par `inference::angle_deg` | CI |
| Statistiques de base (K/D, ADR, KAST…) | `stats.rs` | analytics | Formules documentées et testées | Ratios publiés sans les comptes (KAST, survie, 1re balle…) | événements | **Étendre** | `stats.counts` : comptes bruts pour agréger exactement | `formulas.rs`, golden |
| Survie | `(rounds − deaths) / rounds` | analytics | Faux avec réapparitions (plusieurs morts dans un round) | — | — | **Corriger** | `rounds survived / rounds` | golden (valeurs inchangées en mode compétitif) |
| Erreur angulaire | `acos(u·v)` | analytics `collect.rs` | Imprécise près de 0°, libm de l'hôte | — | — | **Remplacer** | `atan2(|u×v|, u·v)` avec DetMath | `inference::angle_is_exact_for_small_angles` |
| Statistiques détaillées | `detail.rs` | analytics | Bonne | Comptes derrière certains pourcentages absents | — | Étendre | `preaimed`, `too_high`, `too_low`, `stop_ms_sum`, échantillons | `detail.rs` |
| Échantillons pour les médianes | `MatchSync::samples()` relit `sightings.json` | website | Correct | **Second calcul** des filtres (en face, ms) en PHP | `sightings.json` | **Remplacer** | Échantillons produits par le registre (`players[].samples`) | golden |
| Agrégation sur plusieurs matchs | `PlayerSummary.php`, `PlayerDetail.php` | website | Ratios de sommes (correct) | **Chaque formule réécrite en PHP** ; pas d'incertitude | `match_players` | **Fusionner** dans un agrégateur générique piloté par le catalogue | Le site additionne des composantes, ne connaît plus les formules | `MetricAggregatorTest` (vecteurs partagés) |
| Définition des statistiques | `statistics.md` (texte) | analytics | Complète | Pas exploitable par une machine | — | **Étendre** | Registre `registry.rs` → `catalog.json` + `metrics.md` générés | `registry.rs` |
| S-Rating | `rating.rs` 0.1 | analytics | Explicable | Non calibré | matchs humains | Conserver | Marqué `experimental` dans le registre | `formulas.rs` |
| Coach | `coach.rs` 0.1 | analytics | Explicable | Seuils non validés | matchs humains | Conserver | Ses entrées devront référencer les ids du registre | `coach.rs` |
| Highlights | `highlights.rs` | analytics | Bonne | — | — | Conserver | — | golden |
| Replay 2D / 3D | `pswr.ts`, canvas, three.js | website (PR #5, #6) | 2D bonne ; 3D schématique | 3D sans géométrie détaillée | piste `PSWR` | Conserver, un seul moteur | Le hub réutilise les mêmes liens `?round=&tick=` | e2e Playwright |
| Comptes, profil public | Steam OpenID, `users`, `match_players` | website (PR #7) | Privé par défaut | Liaison seulement par `steam_id` écrit par le serveur (pas encore) | Core | Conserver | — | `PlayerTest` |
| Espace joueur | `/app` (sections codées en dur) | website (PR #8) | Lisible | Même page pour tous ; pas de personnalisation | — | **Étendre** | Hub : pages et widgets configurables, alimentés par le catalogue | `WorkspaceTest`, vitest |
| Graphiques | Recharts (`TechCharts`, `DetailSections`) | website | Bonne | Composants par section | — | Factoriser | Widgets génériques par type de vue | vitest |
| Compteurs serveur | `ServerStats` (Prometheus) | server | Bonne | Serveur, pas joueur | — | Conserver | Hors statistiques publiques | — |
| Mesure réseau en laboratoire | `ps-netlab` (percentiles) | lab | Bonne | Laboratoire seulement | — | Conserver | — | lab |
| FPS / frametime client | Affichage console du client | Project-S | Affichage local | Rien n'est enregistré | télémétrie client | Bloqué | Métriques `technical.*` déclarées `planned` | — |
| Visibilité | `Sim::visible` (ligne de vue œil à œil) | simulation | Exacte pour un rayon | Pas de surface de hitbox | géométrie | Étendre plus tard | Moteur de visibilité (bloqueur `visibility_engine`) | — |

## Doublons supprimés ou évités dans cette série

1. Les formules de ratio du site (`PlayerSummary::totals`, `PlayerDetail::of`) : remplacées par l'agrégation générique des composantes du registre (website).
2. La relecture de `sightings.json` par le site pour les médianes : remplacée par `players[].samples`.
3. Les intervalles : une seule définition (Rust, `inference.rs`), reproduite par le site et vérifiée sur des vecteurs communs (`tests/vectors/inference.json`).

## Ce qui reste codé en double, assumé

- L'agrégation (Σn / Σd, médiane, intervalle) est en PHP, côté site, parce que le site agrège à la demande selon les filtres de l'utilisateur. Elle ne contient aucune formule de métrique ; les vecteurs partagés la tiennent alignée sur Rust.
