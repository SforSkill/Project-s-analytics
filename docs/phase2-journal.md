# Journal de reprise — Phase 2 (analytics)

Journal persistant : ce qui est fait, où, et ce qui reste. Mis à jour à chaque étape.

## 7 décembre 2026

Fait :
- X-P0-01 : serveur officiel passé en v0.3.0 (`/opt/projet-s`, sauvegardes `.bak-0.2.0-alpha.1-20261207`).
- X-P1-01 : analytics sur sim v0.5.0, contenu v0.6.1, goldens régénérés.
- X-P0-03 : tickets Ed25519 (site) → client (Project-S#40) → serveur (server#15, fichier `<replay>.identity.json`) → analytics (`identity.rs`). Vecteur partagé PHP/Rust.
- X-P0-04 : `ps-analyze ingest` (collecte, stockage adressé par contenu, file JSON, validation, analyse, `matches/`, `meta.json`, retraitement), testé de bout en bout sur 24 matchs simulés.
- D/E/F/G/O : analyse v4 (voir [advanced.md](advanced.md)) ; registre de 251 métriques ([metrics.md](metrics.md)), matrice de traçabilité ([metric-matrix.md](metric-matrix.md)) ; registre des modèles ([models.md](models.md)) ; S-Rating 0.2 ; page de match avancée et page `/meta` du site.

Reste :
- Revue et fusion des PR (sim#16, server#15, Project-S#40, analytics, website), puis tags et repinning des révisions en tags.
- Déploiement de l'ingestion en production (timer systemd, `CORE_TICKET_SEED`, clé `[core]` du serveur, `official_servers`) après les fusions.
- Données humaines : aucun modèle ne peut être validé avant 200 matchs humains de test.
- Métriques prévues restantes (34) : navmesh (zones, espace), télémétrie client, communications, historique (progression), annotations.
- Couverture : 251 métriques déclarées, 217 calculées ; l'objectif 300–500 sans doublons artificiels demande les zones des cartes et la télémétrie client.
