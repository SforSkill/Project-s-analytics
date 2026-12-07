# Analyse v4 : moteurs avancés

`ANALYSIS_VERSION = 4`. Tout est calculé **hors de la boucle du serveur**, par `ps-analyze` (ingestion), sur la re-simulation déterministe du replay. Le site n'affiche que les valeurs publiées.

| Moteur | Module | Produit | Doc |
|---|---|---|---|
| Reconstruction temporelle | `state.rs` | état du round à un tick, sans information future | — |
| Aim | `aim.rs` | engagements, flicks, suivi, décomposition visée/recul/dispersion, rafales | [aim.md](aim.md) |
| Duels, xD, DAE | `duel.rs` | duels, variables au début, matrice | [models.md](models.md) |
| Probabilité de victoire, xR, WPA, xC | `winprob.rs` | P(victoire), WPA conservée, clutchs attendus | [models.md](models.md) |
| État d'information | `info.rs` | vu / mémoire / équipe / son, par tick | ci-dessous |
| Tactique | `tactics.rs` | positions de mort, causes, TIS, espace, heatmaps | [death-analysis.md](death-analysis.md) |
| Fondations statistiques | `learn.rs`, `models.rs` | logistique, scores, split temporel, bootstrap, PSI, registre des modèles | [models.md](models.md) |
| Agrégation | `adv.rs` | composantes additives du registre, sorties du match | [metrics.md](metrics.md), [metric-matrix.md](metric-matrix.md) |
| Contexte des logs | `extra.rs` | contexte des morts côté victime, timing, conversions, sauvegardes, bombe, espacement, flashs | [statistics.md](statistics.md) |
| Sous-scores | `scores.rs` | S-Aim … S-Adapt comparés au lobby du match | [s-scores.md](s-scores.md) |
| Timeline annotée | `timeline.rs` | moments clés de chaque round, variation de probabilité avec un modèle | ci-dessous |
| Méta | `meta.rs` | `meta.json` par pool : cartes, armes, achats, rôles, versions, équilibrage, explorateur, classement | ci-dessous |
| Identité | `identity.rs` | comptes vérifiés à partir du fichier d'identité signé | [verified-identity.md](verified-identity.md) côté serveur |

## WPA : attribution et conservation

Pour chaque round : `P(live) + dérive + Σ parts des événements + résidu = issue (0 ou 1)`, vérifié au 1e-9 près par `tests/advanced.rs`.

- Événements : kills, poses, désamorçages. Les événements d'un même tick sont départagés par la **valeur de Shapley exacte** (toutes les permutations, ≤ 6 événements) : leurs parts somment à la variation du tick.
- Un kill est attribué de deux façons, publiées toutes les deux : *marginale* (tout au tueur) et *partagée* (selon les dégâts de l'équipe sur la victime). La victime perd la même valeur (coût de la mort). Les flashs décisives sont comptées à part (hors somme conservée).
- La dérive (variations sans événement : temps, PV) et le résidu ne sont **jamais** répartis sur les joueurs.
- La WPA mesure la variation d'une probabilité **prédite** : elle ne prouve pas qu'une action a causé la victoire.

## Information accessible au joueur

L'analyse distingue l'état omniscient du serveur de ce qu'un joueur pouvait savoir : ligne de vue au tick, mémoire 3 s, coéquipiers 2 s (hypothèse d'information partagée, signalée partout où elle sert), son (tir < 3500 u, course < 1100 u dans la dernière seconde, portées du serveur). Les causes de mort et les menaces ignorées n'utilisent que ces canaux.

## Timeline annotée

Moments détectés par règle, pour chaque round joué :
- ouverture (premier kill) ;
- échange (`stats::trades`, fenêtre de 5 s) ;
- flash décisive (`KillContext.flash_assist`) ;
- multi-kill d'au moins 3 kills ;
- clutch gagné (`stats::clutches`) ;
- pose et désamorçage de la bombe.

Avec un modèle de victoire chargé, chaque moment porte la variation de probabilité de l'attaque (somme des parts Shapley de son auteur au même tick), et les variations d'au moins 20 points qui ne sont pas déjà annotées deviennent des moments « grosse variation ». Sans modèle, aucune variation n'est affichée. Test : `advanced::timeline_states_facts_and_swings_need_a_model`.

## Méta (`meta.json`)

Pools jamais mélangés : `official` (serveur listé, joueurs vérifiés), `casual` (humains hors serveurs officiels), `test` (sources de test, bots, enregistrements `record-bots`). Chaque taux porte son échantillon (num, den, matchs) et un intervalle à 95 % groupé par match ; sous 10 matchs il est marqué insuffisant. Non produits : par rang et par saison (classement du Core), stratégies (zones des cartes).

La méta publie aussi :
- **rôles** : rôle principal du match (`role.rs`), avec kills par round, dégâts par round, survie et KAST ;
- **versions** : victoires de l'attaque et part des kills par arme, par version du jeu ;
- **équilibrage** : une carte est signalée favorable à l'attaque ou à la défense quand l'intervalle exclut 50 % avec au moins 10 matchs. Chaque arme achetée porte ses achats et ses kills par achat ;
- **explorateur** : chaque métrique ratio ou médiane du registre, sur la pool et par carte ;
- **classement** : uniquement dans la pool officielle. Il retient les comptes vérifiés avec un S-Rating 0.2 sur au moins 200 rounds et ne publie que des identifiants de compte : le site n'affiche un nom que pour un profil public.

Les bots ne comptent que dans la pool de test. Test : `advanced::meta_pools_explorer_balance_and_leaderboard`.

## Validation scientifique : ce qui est prouvé, ce qui ne l'est pas

- **Prouvé par les tests** : exactitude des définitions (cas construits à la main), invariants (conservation de la WPA, parts de Shapley, gagnants des duels, censure, inégalité triangulaire de la décomposition des tirs), absence de changement des valeurs existantes (goldens), parité PHP/Rust (Kaplan–Meier, vecteur Ed25519).
- **Pas encore prouvé** : la valeur prédictive des modèles et la pertinence des seuils sur le jeu humain. Il n'y a pas encore de matchs humains vérifiés en nombre : les modèles sont `experimental`, les métriques à seuils aussi, et les métriques fondées sur un modèle ont l'état `needs_data`. Aucun coefficient n'est écrit à la main.

## Données simulées (développement)

`ps-analyze record-bots` sur 3 cartes × 8 graines (24 matchs, 666 rounds, 4534 kills) a servi à :
1. ajuster les modèles du pipeline (`models fit`) et mesurer la dérive (`models drift`) ;
2. exécuter l'ingestion de bout en bout (collecte → stockage → analyse → `matches/` → `meta.json`), puis le retraitement historique complet (`ingest reprocess --all`) : 24/24 ;
3. servir le site avec ces données (`/fr/meta`, page de match avancée).
Ces matchs sont de la pool `test` : ils ne décrivent pas le jeu humain.

## Performance

Analyse v4 d'un match compétitif de 21 minutes (162 265 ticks) : 15,2 s sur un cœur, soit 84 fois le temps réel (re-simulation comprise), document de 868 Ko dont 305 Ko de sorties avancées. L'ingestion tourne dans un processus séparé du serveur de jeu.
