# ART-33 · Équilibrer voix, musique et effets lors de la reprise

Niveau 4 · ART.3 Paysage sonore · [Index](../TRAVAUX_FORGE.md#art) · [Action](../ACTIONS_FORGE.md#art) · [Stratégie](../STRATEGIE_FORGE.md#art)

**[Clôture du 28 décembre 2026](../ACTIONS_FORGE.md#cloture-154)** · Voix et reprise approuvées par Fred sur le moteur sans fenêtre et les contrôles de texte séparés. Aucune mesure simultanée du son et des sous-titres affichés.

**Suite du projet.** Fiche préparée pour une mission ultérieure. Vérifier les prérequis, la priorité et la version confiée avant de commencer. Cette fiche ne déclenche aucun travail sur le produit.

**Résultat à obtenir** — Un dialogue interrompu reprend au bon moment avec texte synchronisé et volumes conservés.

## Contexte et prérequis

Les modules transportent des ressources visuelles et audio. Une direction artistique complète et sa continuité sonore restent à démontrer. Ce point de départ vient du bilan du 12 décembre 2026. Vérifier sa portée sur la révision reçue.

- [ART-32](ART-32.md) — La source reste localisable en mouvement et la musique change progressivement en entrant.
- [UX-32](UX-32.md) — Deux voix restent attribuables sans audio après relance du jeu.

Préparation sur la branche Rust, base 821c47c2 avec changements locaux. Relever la révision, le diff, les entrées non suivies utilisées et l’environnement avant tout essai. Consulter les [règles du projet](../../../AGENTS.md) et la référence du domaine [docs/planning/MIGRATION_ROADMAP.md](../../../docs/planning/MIGRATION_ROADMAP.md).

## Périmètre technique

- [crates/forge_project/src/workspace/launcher.rs](../../../crates/forge_project/src/workspace/launcher.rs)
- [apps/forge_runtime/src/module_game/cooperative/client/story.rs](../../../apps/forge_runtime/src/module_game/cooperative/client/story.rs)
- [crates/forge_gameplay/src/cinematic_runtime.rs](../../../crates/forge_gameplay/src/cinematic_runtime.rs)

Pour une réalisation ultérieure confiée à l’agent, réserver `crates/forge_project/src/workspace/launcher.rs`, `crates/forge_gameplay/tests/presentation.rs`. Les autres sources servent de références. Si la correction exige une extension du contrat ou un autre fichier, isoler le besoin et faire coordonner les écritures avant intégration.

**Écriture commune à coordonner avec** [UX-32](UX-32.md), [REC-21](REC-21.md), [ART-22](ART-22.md).

## Procédure et cas de contrôle

1. **Analyse ciblée.** Séparer préférences de volume, progression de scène et synchronisation des sous-titres. Définir le point de reprise d’une réplique et la priorité de la voix.
2. **Essai de référence.** Interrompre un dialogue avec musique et ambiance, reprendre sur le même profil puis sur un autre. Mesurer décalage entre texte et son.
3. **Contre-épreuve.** Couper la voix doit préserver le texte et les réglages des deux autres canaux.
4. **Rejeu.** Repartir des mêmes entrées et comparer le résultat à la cible. Isoler les différences volontaires et vérifier un cas voisin qui doit rester inchangé.

L’intention artistique appartient au projet. Comparer les réglages effectifs du Studio et du jeu installé, aux mêmes repères temporels. Exiger une revue humaine. Distinguer une ressource valide, sa lecture effective et sa qualité perçue.

Pour les interfaces touchées, inspecter les captures à 1920 × 1080, 2560 × 1440 et 3840 × 2160 selon la [matrice UX](../../tooling/UX_UI_SYSTEM.md). Contrôler clavier, focus, erreurs et reprise. Pour une modification frontend, joindre le résultat de Check-UX.py.

Pour toute capacité de jeu affectée, refaire le parcours manuel dans le Studio, annuler puis rétablir la modification, enregistrer, rouvrir et contrôler le jeu exporté depuis son propre lanceur. Distinguer preuve moteur et accès auteur.

## Vérification de chaque essai

Contrôle de proximité dans [crates/forge_gameplay/tests/presentation.rs](../../../crates/forge_gameplay/tests/presentation.rs). Depuis la racine, sur la version confiée, relever les tests effectivement sélectionnés.

```powershell
cargo test -p forge_gameplay --test presentation
```

Cette commande est proposée comme témoin technique. La recette ci-dessus reste nécessaire. Un test ignoré ou une sélection vide n’apporte aucune preuve. Signaler explicitement tout matériel, donnée ou accès manquant. Si une correction est réalisée, vérifier le diff, le format, la compilation et les tests du composant concerné selon les règles du projet.

## Remise et reprise

- Remettre le bilan dans un dossier d’essai distinct sous `Preuves-et-analyses/` avec référence à la fiche et à la révision. Indiquer auteur, entrées et empreintes utiles, commandes réellement exécutées, résultat attendu et observé pour les deux cas, écarts et limites. Retirer les secrets.
- Pour chaque cas, indiquer réussi, échoué ou non exécuté et la condition de reprise. Restaurer les données d’essai depuis la copie initiale et fermer uniquement les processus créés pour l’essai. Préserver les modifications des autres intervenants.
- Un vérificateur indépendant rejoue le cas décisif avant intégration. La décision et les preuves acceptées sont référencées au niveau 3. La préparation ne clôture aucune action.

**Résultat utilisé ensuite par** · [ART-34](ART-34.md).
