# Benchmark concurrentiel

Recherche du 04/12/2026, faite uniquement sur des **sources publiques** citées ci-dessous. Les sites des produits sont en grande partie rendus en JavaScript et n'ont pas pu être lus directement (leetify.com et leetify.com/pricing ne renvoient qu'un titre sans contenu). Plusieurs informations viennent donc de sources secondaires, signalées comme telles. Une fonctionnalité absente de ce tableau n'est pas forcément absente du produit : elle n'a simplement pas été trouvée dans les sources.

## Produits

| Produit | Fonctionnalités constatées | Source | Fiabilité |
|---|---|---|---|
| **Leetify** (CS2) | Leetify Rating, notes Aim et Utility (0–100), Positioning, duels d'ouverture, clutchs, précision headshot sur les 30 derniers matchs ; détail du rating par match (`rating-breakdown`) | Profils publics et récapitulatifs 2025 sur leetify.com | Première main (pages produit), sans la formule |
| Leetify Pro | Serveurs d'entraînement et d'échauffement (9 modes guidés, dont prefire et lancer de grenades), highlights, replay 2D, comparaison aux statistiques des joueurs pro | [Blog Leetify](https://leetify.com/blog/scl-training-collab/) | Première main |
| Leetify, prix | 5,99 $/mois pour les fonctions premium | Test d'octobre 2023 ([theglobalgaming.com](https://theglobalgaming.com/cs/best-stats-tracker)) | Secondaire, **probablement périmé** |
| **Scope.gg** (CS2) | Enregistrement automatique de highlights, tutoriels de lancers de grenades, analyse en replay 2D, analyse des adversaires avant le match | [CB Insights](https://www.cbinsights.com/company/scopegg) | Secondaire |
| Scope.gg, replay 2D | Analyse round par round avec carte 2D : déplacements, trajectoires de grenades, issue des duels | [Guide csdb.gg](https://csdb.gg/guides/demo-guide/) | Secondaire |
| **op.gg** (CS2) | Replay 2D dans le détail d'un match : choix du round, timeline, vitesse | [op.gg/cs2/2d-replay](https://op.gg/cs2/2d-replay) | Première main |
| **csdb.gg** (CS2) | Statistiques agrégées par joueur depuis Steam et FACEIT, comparaison aux médianes par niveau | Pages de profil publiques de csdb.gg | Première main |
| **HLTV Rating 3.0** (référence de rating pro) | Lancé le 20/08/2025. Le cœur est le rating 2.1, ajusté de l'écart économique et du **Round Swing**, c'est-à-dire la variation de probabilité de victoire du round causée par chaque action, selon la carte, le camp et l'économie. L'Impact est supprimé. La mise à jour d'octobre 2025 fait passer les kills de 12 à 25 % du poids, et le Round Swing de 40 à 33 % | [escorenews](https://escorenews.com/en/csgo/article/71475-how-hltv-rating-3-0-formula-actually-works-round-swing-and-eco-adjustment-explained), [dust2.us](https://www.dust2.us/news/64901/hltv-launches-rating-30), [dust2.us (mise à jour)](https://dust2.us/news/67183/hltv-releases-update-for-rating-30), [critique CyberMeta](https://cybersport.metaratings.ru/articles/chto-ne-tak-s-hltv-rating-3-0-v-cs2-nechestniy-reyting-spornyye-mvp-i-problemy-round-swing/) | Secondaire (presse spécialisée) |
| **CStonx** | Non identifié : aucune source publique trouvée sous ce nom | — | — |

## Ce que Project S en retient

1. **Le replay 2D, les highlights et une note par axe (aim, utilitaire) sont devenus la norme** des outils CS2. Project S a le replay 2D et les highlights ([REPORT.md](REPORT.md)). Il lui manque les notes par axe, qui seraient faciles à dériver des statistiques existantes (`first_bullet_accuracy`, `accurate_speed_pct`, flashs).
2. **La référence du rating pro intègre la probabilité de victoire du round** (Round Swing) et l'économie. Le S-Rating 0.1 n'a pas cette composante, ce qui est déjà documenté comme limite dans [s-rating.md](s-rating.md). Elle demande un modèle estimé sur des matchs réels.
3. **Les ratings populaires sont contestés quand leurs poids ne sont pas publics** ou changent rétroactivement : HLTV a recalculé d'anciens matchs, ce qui a été critiqué. Project S publie déjà ses formules, ses composantes et un numéro de version. Il doit conserver la version avec laquelle chaque match a été calculé.
4. **L'entraînement et le coaching sont payants chez Leetify.** Un coach Project S doit s'appuyer sur des statistiques exactes et expliquer d'où vient chaque conseil.
5. **Avantage propre à Project S** : les outils CS2 travaillent à partir de démos du jeu, sans accès à son code. Project S re-simule avec le code autoritaire : dispersion, recul, vitesse au tir et rembobinage exacts, et validation croisée avec les compteurs de la simulation.

## Limites de ce benchmark

- Les formules des notes de Leetify et de Scope.gg ne sont pas publiques dans les sources trouvées.
- Les prix n'ont pas été confirmés à la date du jour.
- Aucun produit n'a été essayé avec un compte. Les fonctionnalités réservées aux abonnés n'ont pas été observées.
