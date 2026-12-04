# Project-s-analytics (contexte agents)

Analyse hors ligne des matchs. Lire [`SCOPE.md`](SCOPE.md).

- `ps-analytics` reste pur : pas d'E/S fichier ou réseau (la CLI s'en charge).
- Toute statistique a une fiche dans `docs/statistics.md` et un test dans `crates/ps-analytics/tests/formulas.rs`.
- Les versions de Project-s-simulation et de `.content-version` suivent celles du jeu livré : changer l'une impose de réenregistrer le jeu de référence (`docs/testing.md`).
- Jamais de donnée inventée : un indicateur indirect est nommé comme tel ; un ratio sans dénominateur vaut `None`.

Vérification : `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --release --locked && python ../Project-s-docs/tools/check_boundaries.py` avec Project-s-content voisin ou `PS_CONTENT_DIR`.
