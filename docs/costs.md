# Coût des familles statistiques

`ps-analyze costs <replay> [--models FILE] [--reps N]` relance chaque famille seule sur le journal d'un match déjà analysé, et rapporte la médiane de N répétitions. Ce temps réel est indicatif : il n'est jamais écrit dans `match.json`, qui doit rester déterministe.

## Mesure du 7 décembre 2026

- **Match** : un match de bots de 24 matchs simulés, 1268 s de jeu.
- **Analyse complète** : 13.0 s. La re-simulation déterministe du replay en représente l'essentiel.
- **Conditions** : modèles expérimentaux chargés, 3 répétitions, machine de développement.

| Famille | ms |
|---|---|
| stats (general, KAST, clutch, trades) | 0.1 |
| coach | 0.2 |
| information state (index) | 0.9 |
| aim: engagements | 28.7 |
| aim: shot error decomposition | 1.0 |
| aim: sprays and target switches | 0.4 |
| context (extra) | 31.7 |
| duels (detection) | 0.4 |
| death cause analysis | 2.5 |
| teammate interference (TIS) | 29.8 |
| space | 24.4 |
| heatmaps | 7.6 |
| timeline | 0.1 |
| win probability (WPA, Shapley) | 0.9 |
| expected clutch (xC) | 0.1 |
| expected duel (xD) | 0.1 |
| advanced (all engines + registry) | 462.0 |

## Ce que la mesure a changé

Le TIS et l'espace coûtaient **1 722 ms** et **340 ms** : chaque échantillon de la piste parcourait toutes les expositions. Un index des paires visibles aux ticks échantillonnés est construit une seule fois (`tactics::SampleSight`). Ils coûtent maintenant 30 et 24 ms, et l'ensemble des moteurs avancés est passé de 2 270 à 462 ms. Les résultats sont identiques (goldens inchangés).

## Mutualisation

- **Une seule re-simulation par match** (`collect.rs`). Toutes les familles lisent le même journal.
- **Feature store** : à l'ingestion, chaque match écrit ses caractéristiques de modèle dans `features.json` (`features.rs`). `models fit --features DIR` et `models drift --features DIR` les relisent sans re-simuler. Une nouvelle partie n'entraîne aucun recalcul de l'historique : les agrégats de la méta sont reconstruits à partir des `match.json`, déjà calculés.
- **Aucun calcul dans la boucle du serveur** : l'analyse tourne hors ligne, sur les replays.
