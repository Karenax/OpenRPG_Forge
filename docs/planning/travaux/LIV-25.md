# LIV-25 · Vérifier installation, lancement et maintenance sous Linux

Niveau 4 · LIV.2 Maintenance · [Index](../TRAVAUX_FORGE.md#liv) · [Action](../ACTIONS_FORGE.md#liv) · [Stratégie](../STRATEGIE_FORGE.md#liv)

**[Clôture du 28 décembre 2026](../ACTIONS_FORGE.md#cloture-154)** · Report clos par décision. Installation et maintenance sous Linux non qualifiées.

**Résultat à obtenir** — Le bilan précise les versions et limites propres à cette plateforme.

## Contexte et prérequis

Le Grand Plateau a été exporté, installé, repris et désinstallé sur le poste de développement. Un autre candidat a été testé sur Windows propre. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [LIV-22](LIV-22.md) — Une mise à jour incomplète préserve les réglages et toutes les campagnes.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE7_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE7_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [tools/forge_delivery/src/install.rs](../../../tools/forge_delivery/src/install.rs)
- [tools/forge_delivery/src/launch.rs](../../../tools/forge_delivery/src/launch.rs)
- [apps/forge_launcher/src/maintenance.rs](../../../apps/forge_launcher/src/maintenance.rs)

Lecture seule. Rendre un dossier de décision avec alternatives, coût, bénéfice, risque et retour arrière. Avant une éventuelle mise en œuvre, attribuer les fichiers concernés en fonction de la décision. Aucun retrait, migration ou changement du produit au titre de cette préparation.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Proposer la distribution, architecture, pilote et environnement graphique Linux visés. Recenser les composants limités à Windows avant de promettre le parcours.
2. **Essai de référence.** Après accord, tester installation sous compte ordinaire, premier lancement, sauvegarde, mise à jour et reprise sur une vraie cible Linux identifiée.
3. **Contre-épreuve.** Une compilation croisée ne remplace ni l’installation locale ni la vérification des droits et chemins sensibles à la casse.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Distinguer paquet, installation active, lanceur, données personnelles et version du module. Relever les empreintes et tester en profil isolé. Aucune diffusion publique, modification d’une installation utilisateur ou suppression réelle de données.

## Vérification de chaque essai

Contrôle de proximité dans [tools/forge_delivery/tests/standalone_product.rs](../../../tools/forge_delivery/tests/standalone_product.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test standalone_product
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Export, lanceur et mises à jour.
