# Mesures

Machine : VPS 4 vCPU Intel Haswell (sans TSX), 7 Go, partagée ; binaire `--release` (LTO thin). Chaque mesure lancée deux fois ; les deux valeurs sont données.

## Analyse (`ps-analyze analyze`, un cœur)

| Match (10 bots, contenu v0.5.0) | Durée de jeu | Temps d'analyse | × temps réel | RSS max |
|---|---|---|---|---|
| `de_foundry-s7` (22 rounds, 16–6) | 1 343 s | 8,41 s / 9,70 s | 160× / 138× | 24,9 Mo / 25,1 Mo |
| `aim_redline_ps-s7` (35 rounds, 19–16) | 3 061 s | 10,43 s / 9,78 s | 294× / 313× | 48,7 Mo / 48,8 Mo |

L'essentiel du temps est la re-simulation (IA des bots comprise). Un match humain n'exécute pas d'IA de bot.

## Tailles

| Donnée (`de_foundry-s7`) | Brut | gzip -6 | zstd -19 |
|---|---|---|---|
| `.psrp` du match de bots (les bots ne sont pas enregistrés : seules leurs arrivées le sont) | 17 Ko | | |
| `.psrp` « équivalent humain » : les commandes réellement produites par les 10 bots, enregistrées à chaque tick comme pour des humains (`record-bots --human-equivalent`) | 52,7 Mo (≈ 307 o/tick, ≈ 31 o/commande) | 15,4 Mo | 12,3 Mo |
| `match.json` | 269 Ko | 70 Ko | |
| Pistes `PSWR` (22 fichiers) | 5,9 Mo | 1,09 Mo | |
| `shots.json` | 319 Ko | 42 Ko | |

Estimation de stockage par match compétitif de ~22 min à 10 joueurs : ~12 Mo de replay (zstd) + ~1,2 Mo d'analyse (gzip). Pour 1 000 matchs par jour : ~13 Go/jour. Les pistes et `match.json` peuvent être régénérés depuis le `.psrp` tant que la version de simulation correspondante est conservée.

## Serveur de jeu

L'analyse n'ajoute **rien** à la boucle du serveur : elle n'utilise que le `.psrp` déjà écrit. Pendant `record-bots` (même code de simulation que le serveur, 10 bots), le pas de simulation le plus lent observé est de 4,4 ms, 10,2 ms, 3,1 ms selon les exécutions, sur cette machine partagée : au-dessus du budget de 7,81 ms (128 Hz) dans un cas sur trois. Il s'agit d'un maximum ponctuel, pas d'une moyenne, mesuré hors du serveur ; à confirmer avec les métriques du serveur (`/metrics`) avant toute conclusion.

Coût de `recorder.step()` dans le tick du serveur, 10 joueurs : moyenne 2,1–4,2 µs selon le banc (0,03–0,05 % du budget de 7,81 ms), p99 13–48 µs, pics ponctuels de 0,9–1,8 ms également présents avec une écriture sur thread dédié ; détails et décision dans [architecture.md](architecture.md#6-coût-de-lenregistrement-dans-le-tick-du-serveur-mesuré).
