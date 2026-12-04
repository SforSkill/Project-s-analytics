# Project-s-analytics

Analyse des matchs de Project S, hors du serveur de jeu : statistiques, S-Rating, coach, highlights, replay web 2D.

Le serveur enregistre déjà les **entrées** de chaque match (`.psrp`, `ps_sim_net::record`) et la simulation est déterministe. Ce dépôt **re-simule** ces entrées après le match et récupère chaque événement et chaque état autoritaire, tick par tick, sans rien ajouter à la boucle 128 Hz du serveur.

```text
serveur (128 Hz) ──► .psrp (entrées, ~19 Ko pour 28 rounds de bots)
                         │  après le match
                         ▼
             ps-analyze analyze ──► <match_id>/match.json   statistiques, rounds, kills, highlights, validation
                                    <match_id>/rNN.pswr     piste du replay web, un fichier par round
                                    <match_id>/shots.json   tirs (heatmaps, aim)
                                    <match_id>/damage.json  dégâts
                                    <match_id>/sightings.json  apparitions d'ennemis (placement du viseur)
                                    <match_id>/whatif.json  retries contrefactuels des morts d'humains (docs/whatif.md)
```

## Crates

| Crate | Rôle |
|---|---|
| `ps-analytics` | Bibliothèque pure (aucune E/S fichier ou réseau) : re-simulation, collecte, statistiques, S-Rating, highlights, format `PSWR`, validation |
| `ps-analyze` | CLI : `analyze`, `validate`, `record-bots` |

## Utilisation

```sh
export PS_CONTENT_DIR=../Project-s-content   # checkout à la version de .content-version
cargo run --release -p ps-analyze -- analyze replay.psrp --out matches/
cargo run --release -p ps-analyze -- validate replay.psrp
# Match de bots réel (données de développement, jamais présentées comme des joueurs) :
cargo run --release -p ps-analyze -- record-bots --map de_foundry --bots 10 --seed 7 --out foundry.psrp
```

Le code de sortie vaut 2 si une vérification de cohérence échoue (`validation` dans `match.json`).

## Documentation

- [docs/REPORT.md](docs/REPORT.md) : rapport d'état (fait, mesuré, restant, risques, ordre de merge)
- [docs/competitive-benchmark.md](docs/competitive-benchmark.md) : benchmark concurrentiel (sources publiques)
- [docs/architecture.md](docs/architecture.md) : audit de l'existant, choix du replay, pipeline post-match, compatibilité, stockage
- [docs/data-matrix.md](docs/data-matrix.md) : statistique → source → événement → stockage → calcul → interface → tests ; événements manquants
- [docs/statistics.md](docs/statistics.md) : fiche technique de chaque statistique
- [docs/s-rating.md](docs/s-rating.md) : S-Rating 0.1 (non calibré)
- [docs/coach.md](docs/coach.md) : coach 0.1, conseils déterministes et leurs règles
- [docs/web-replay-format.md](docs/web-replay-format.md) : format `PSWR` et fidélité mesurée
- [docs/benchmarks.md](docs/benchmarks.md) : mesures
- [docs/testing.md](docs/testing.md) : tests, jeu de données de référence

## Vérification

```sh
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings \
  && PS_CONTENT_DIR=../Project-s-content cargo test --workspace --release --locked \
  && python ../Project-s-docs/tools/check_boundaries.py
```

## Licence

Propriétaire, © SforSkill, comme les autres dépôts du jeu.
