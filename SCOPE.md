# Périmètre de Project-s-analytics

## 1. Mission
Transformer un match enregistré (`.psrp`) en données d'analyse fiables : statistiques, rating, highlights, piste du replay web. Hors ligne, après le match.

## 2. Responsabilités
| Crate | Contenu |
|---|---|
| `ps-analytics` | Re-simulation d'un replay, collecte des événements et états autoritaires (`collect`), statistiques (`stats`), S-Rating (`rating`), highlights (`highlights`), format `PSWR` (`webreplay`), validation croisée avec les compteurs de la simulation (`validate`) |
| `ps-analyze` | CLI : analyse, validation, enregistrement de matchs de bots pour les tests |

## 3. Ne contient jamais
Code exécuté pendant un match, rendu, code client, secret, donnée personnelle, accès direct à une base de données (le stockage et l'API appartiennent au futur Core ou au site), règles de détection de l'anti-triche.

## 4. Dépendances autorisées
Project-s-simulation (`ps-sim`, `ps-sim-net` et leurs briques) **à la version du serveur qui a enregistré les replays** ; Project-s-protocol (`ps-replay`).

## 5. Dépendances interdites
Bevy et toute pile graphique, client, runtime asynchrone, client HTTP, client SQL (`boundaries.toml`).

## 6. Interfaces publiques
`analyze(data, bytes, Options) -> Analysis`, `MatchDocument` (`match.json`), format `PSWR` ; CLI `ps-analyze`.

## 7. Contrats
- Entrée : conteneur `PSRP` v1 (Project-s-protocol) contenant des trames `ps_sim_net::record`.
- Sortie : `match.json` (`ANALYSIS_VERSION`), `PSWR` v1 ; changements cassants = version majeure et consommateurs (site) dans la même série de PR.

## 8. Performance
Jamais dans le processus du serveur de jeu. Analyse mesurée à ~140× le temps réel sur un cœur ([docs/benchmarks.md](docs/benchmarks.md)).

## 9. Sécurité
Un replay contient la graine du match : il n'est analysé et publié qu'**après** la fin du match. Entrées non fiables : trames bornées (`MAX_FRAME`), sommes de contrôle, empreinte des données vérifiée avant la re-simulation.
