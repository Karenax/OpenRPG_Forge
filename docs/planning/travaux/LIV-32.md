# LIV-32 · Contrôler les extensions déclaratives et l’ordre de chargement

Niveau 4 · LIV.3 Droits de distribution · [Index](../TRAVAUX_FORGE.md#liv) · [Action](../ACTIONS_FORGE.md#liv) · [Stratégie](../STRATEGIE_FORGE.md#liv)

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Un conflit de versions ou une capacité inconnue est refusé avant installation.

## Contexte et prérequis

Le Grand Plateau a été exporté, installé, repris et désinstallé sur le poste de développement. Un autre candidat a été testé sur Windows propre. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [LIV-31](LIV-31.md) — Une dépendance sans autorisation interrompt la diffusion et désigne sa source.
- [SOC-21](SOC-21.md) — Une demande non déclarée est refusée sans accès arbitraire au système.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/GATE7_IMPLEMENTATION_PLAN.md](../../../docs/planning/GATE7_IMPLEMENTATION_PLAN.md).

## Périmètre technique

- [tools/forge_delivery/src/orpmod.rs](../../../tools/forge_delivery/src/orpmod.rs)
- [tools/forge_delivery/src/installed_modules.rs](../../../tools/forge_delivery/src/installed_modules.rs)
- [crates/forge_project/src/module_package.rs](../../../crates/forge_project/src/module_package.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `tools/forge_delivery/src/orpmod.rs`, `tools/forge_delivery/tests/orpmod.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [SOC-21](SOC-21.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Résoudre versions, ordre de chargement et capacités déclarées avant toute activation. Maintenir les extensions dans le domaine déclaratif autorisé.
2. **Essai de référence.** Charger deux extensions compatibles dans des ordres d’entrée différents et comparer le résultat installé après redémarrage.
3. **Contre-épreuve.** Refuser cycle, version contradictoire ou capacité non reconnue avant modification de l’installation active.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

Distinguer paquet, installation active, lanceur, données personnelles et version du module. Relever les empreintes et tester en profil isolé. Aucune diffusion publique, modification d’une installation utilisateur ou suppression réelle de données.

## Vérification de chaque essai

Contrôle de proximité dans [tools/forge_delivery/tests/orpmod.rs](../../../tools/forge_delivery/tests/orpmod.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test --manifest-path tools/forge_delivery/Cargo.toml --test orpmod
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [LIV-33](LIV-33.md).
