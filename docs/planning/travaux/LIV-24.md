# LIV-24 · Rejouer le candidat Windows reporté sur un poste vierge

Niveau 4 · LIV.2 Maintenance · [Index](../TRAVAUX_FORGE.md#liv) · [Action](../ACTIONS_FORGE.md#liv) · [Stratégie](../STRATEGIE_FORGE.md#liv)

**[Clôture du 28 décembre 2026](../ACTIONS_FORGE.md#cloture-154)** · Report clos par décision. Candidat 063 non qualifié sur Windows vierge. Les résultats du 060 restent distincts.

**Résultat à obtenir** — Le résultat du candidat 063 reste identifiable séparément de celui du 060.

## Contexte et prérequis

Le Grand Plateau a été exporté, installé, repris et désinstallé sur le poste de développement. Un autre candidat a été testé sur Windows propre. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [LIV-22](LIV-22.md) — Une mise à jour incomplète préserve les réglages et toutes les campagnes.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE7_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE7_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [tools/forge_delivery/src/standalone.rs](../../../tools/forge_delivery/src/standalone.rs)
- [tools/forge_delivery/src/install.rs](../../../tools/forge_delivery/src/install.rs)
- [docs/evidence/gate7/GATE7_CLOSURE_20261118.md](../../../docs/evidence/gate7/GATE7_CLOSURE_20261118.md)
- [docs/HANDOFF.md](../../../docs/HANDOFF.md)

Lecture seule. Rendre un dossier de décision avec alternatives, coût, bénéfice, risque et retour arrière. Avant une éventuelle mise en œuvre, attribuer les fichiers concernés en fonction de la décision. Aucun retrait, migration ou changement du produit au titre de cette préparation.

## Procédure et cas de contrôle

1. **Analyse ciblée.** Soumettre la reprise du candidat Windows 063 avec ses empreintes, version du système, prérequis et image vierge autorisée. Garder les reçus du 060 isolés.
2. **Essai de référence.** Sur un poste propre réservé après accord, installer, lancer hors ligne, sauvegarder, réparer et restaurer. Vérifier l’absence d’outils de développement requis.
3. **Contre-épreuve.** Une archive manquante ou un poste déjà équipé laisse le rejeu propre non exécuté.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Consulter la clôture du 18 novembre et le guide de reprise. Ne pas remplacer le candidat 063 indisponible par une autre version portant un nom voisin.

Distinguer paquet, installation active, lanceur, données personnelles et version du module. Relever les empreintes et tester en profil isolé. Aucune diffusion publique, modification d’une installation utilisateur ou suppression réelle de données.

## Vérification de chaque essai

Contrôle de proximité dans [tools/forge_delivery/tests/standalone_install.rs](../../../tools/forge_delivery/tests/standalone_install.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test standalone_install
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · la revue du domaine Export, lanceur et mises à jour.
