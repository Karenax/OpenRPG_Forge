# QUA-34 · Supprimer un contrôle redondant après comparaison des défauts détectés

Niveau 4 · QUA.3 Mesures et reproductibilité · [Index](../TRAVAUX_FORGE.md#qua) · [Action](../ACTIONS_FORGE.md#qua) · [Stratégie](../STRATEGIE_FORGE.md#qua)

**[Décision du 26 décembre 2026](../ACTIONS_FORGE.md#arbitrages-32)** · Remplacement autorisé sous condition. Vérifier les usages, l’absence de régression et la restauration avant tout retrait.

**Résultat à obtenir** — Le contrôle conservé échoue sur les mêmes régressions et protège le même périmètre.

## Contexte et prérequis

Des essais locaux couvrent plusieurs parcours complets. Les résultats restent attachés à leur version, leur scène et leur environnement. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [QUA-33](QUA-33.md) — Le kit restauré reproduit un parcours positif et un refus sur les mêmes entrées.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/HANDOFF.md](../../../docs/HANDOFF.md).

## Périmètre technique

- [docs/planning/GATE8_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE8_IMPLEMENTATION_PLAN.md)
- [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md)
- [AGENTS.md](../../../AGENTS.md)

Respecter les prérequis et les limites de la décision. Distinguer les résultats de l’essai, les modifications éventuelles et leur retour arrière.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Rapprocher chaque contrôle candidat au retrait des défauts qu’il détecte, des plateformes et de la fréquence de vérification. Soumettre l’équivalent et le coût gagné.
2. **Essai de référence.** Rejouer les deux contrôles sur des fixtures volontairement invalides et une référence saine. Comparer résultats et diagnostics.
3. **Contre-épreuve.** Conserver le contrôle initial si son remplaçant manque une seule régression ou une plateforme.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Séparer résultat constaté, jugement humain et décision du propriétaire. Relever les preuves manquantes et l’environnement exact de reproduction. Aucun échec ne disparaît par changement de filtre ou de seuil après mesure.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_project/tests/zone_session.rs](../../../crates/forge_project/tests/zone_session.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_project --test zone_session
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Qualité, sécurité et performances.
