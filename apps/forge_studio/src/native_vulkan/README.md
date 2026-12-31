# Vue Vulkan du Studio Windows

Dans une carte ouverte hors test de jeu, terminer les retouches et les aperçus en attente. Choisir **Vue Vulkan**, modifier la carte puis **Examiner dans le Studio**. Le Studio présente chaque retouche séparément. Choisir **Appliquer** pour l’accepter et examiner la suivante. **Abandonner l’aperçu** interrompt la série sans appliquer la suite. Les étapes déjà acceptées restent annulables séparément. Choisir **Sauvegarder** pour conserver le document. La croix revient sans transmettre. Le brouillon conservé appartient à la révision ouverte.

Le terrain est un document unique, que les hauteurs soient calculées ou lues dans une grille. Le même atelier propose **Relief** et **Matières**. Choisir une opération, régler le rayon et l’intensité, puis tracer sur la carte. Pour les hauteurs issues d’une grille, relâcher la souris ramène directement à l’aperçu du Studio. Le tracé ne sauvegarde rien. La vue 3D occupe la fenêtre du Studio. Le panneau **Scène** filtre les placements enregistrés. Choisir un objet pour le cadrer, puis le bouton de recentrage pour retrouver le départ. **Retour au Studio** redonne accès à WebGPU et aux autres ateliers.

## Fonctionnement

- [La barre de commandes](../vulkan_controls.rs) envoie l’empreinte attendue et, pour poursuivre une revue, l’identifiant de la commande acceptée. La permission locale Windows est réservée à la fenêtre principale.
- [La session](session.rs) prend une archive de l’hôte et ouvre une seule surface enfant. Le [pont de présentation](viewport.js) mesure la zone cliente en pixels physiques et signale les changements au processus principal. Le navigateur ne fournit aucun chemin ni identifiant de fenêtre. La géométrie est liée à la session et limitée au cadre par [l’ancrage Windows](dock.rs).
- La page reste montée. Le rythme WebGPU passe au régime de repos pendant la session native. Un dialogue détecté au-dessus du Studio masque temporairement la surface native. La fermeture du processus, y compris sur erreur, libère la transmission et rend la main au Studio.
- [Le retour](snapshot.rs) relit les archives, vérifie la base et la totalité de l’historique commun, puis rejoue les opérations supplémentaires avec de nouveaux identifiants. Le Studio vérifie les empreintes, les révisions, les corrections et les inverses. Il refuse un changement direct du jeu par un outil de terrain. Chaque opération repasse par les mêmes commandes `PreviewZone` et `ApplyZone` que WebGPU. Une commande en attente ne donne aucun droit d’écriture. Une carte inchangée ne crée aucune commande. La page WebView2 ne reçoit aucun chemin du projet. Les préférences, les finitions locales et l’organisation du brouillon restent locales.

- Pour un module importé, le processus principal vérifie le SHA-256 du paquet et identifie sa révision de transport. Le processus Vulkan accède au dossier de cache correspondant et contrôle son descripteur. Le [chargement](../../vulkan/N2/sampled.rs) utilise les ressources du module avec la révision active de la carte. L’[adaptateur commun](../../../forge_runtime/src/module_game/studio.rs) installe les composants du jeu sur le terrain et la caméra de l’atelier. Il ne lance aucune partie.

## Vérification ciblée

Le [test des deux ordres](../../tests/vulkan_documents.rs) utilise la scène locale N24 et un export de travail Tidewater. Définir `FORGE_N28_SOURCE` sur le dossier contenant `zone.json` et `source-blobs`, puis lancer depuis le checkout Windows la commande suivante. Seul un dossier temporaire reçoit les sauvegardes.

```powershell
cargo test --offline --locked -p forge_studio --features vulkan --test vulkan_documents -- --ignored
```

## Composant de développement

Le [rendu natif](../../vulkan/viewport.rs) est une cible Windows du même paquet Cargo. Les sources N2 à N16 et N24 sont sous `apps/forge_studio/vulkan`. Les couches successives sont activées ensemble par `build.rs` pour la fonctionnalité `vulkan`. Les deux modules Win32 isolent les opérations de composition et d’ancrage. La cible web conserve ses dépendances et son démarrage.

Compilation vérifiée depuis la racine du checkout sur Windows avec le profil de développement partagé.

```powershell
cargo build --offline --locked -p forge_studio --features vulkan --bins
```

### Bibliothèque dans la vue 3D · N30

**Objets** ouvre le catalogue au bas de la scène. Sur une carte à terrain importé, **4** ouvre ce volet et **Ctrl + F** place le curseur dans sa recherche. Filtrer par collection, famille ou disponibilité, puis choisir une vignette. **Provenance et révision** interroge la fiche à la révision affichée. Les usages comptent les placements manuels du même identifiant sur la carte, toutes versions confondues. Les attestations décrivent les textures dérivées et ne valent pas qualification pour le jeu.

Sur ce terrain, cliquer sur le sol montre le modèle en situation. Choisir **Annuler** ou **Examiner dans le Studio**. Pour remplacer un objet, le choisir dans **Scène**, choisir le modèle puis **Remplacer la sélection**. Annuler laisse la scène intacte. La commande commune protège les textures liées. Les objets verrouillés et ceux dotés de physique, de particules ou de lumières nécessitent l’atelier complet. Sur une carte générée, les modifications passent toujours par le brouillon et **Examiner dans le Studio**.

Les modèles ajoutés au document ouvert et absents du module sont résolus dans le catalogue local avec leur identifiant et leur empreinte exacte. Cette lecture est réservée à l’éditeur. Le jeu installé continue de charger les ressources de son paquet.

### Objets et tracés · N31

Dans **Explorer**, choisir un placement dans **Scène**. La sélection recentre la caméra et donne accès à la rotation relative, au facteur d’échelle et au décalage vertical. **Déplacer** et **Dupliquer** attendent un clic sur le terrain et conservent le décalage initial par rapport au sol. Échap annule le choix de destination. Les transformations, le verrouillage et la suppression passent par la revue des commandes du Studio.

Sur terrain importé, **Tracés** ou **5** ouvre les outils de route, rivière, plan d’eau et pont. Cliquer pour poser des points ou glisser pour dessiner. Déplacer les repères numérotés, insérer un point ou en retirer un, puis choisir **Examiner**. Les contours, raccords et profils utilisent les mêmes commandes que les cartes générées. Quitter cet outil abandonne la ligne en cours. L’aperçu du tracé ne simule pas l’hydraulique.

Le [rendu des feuillages](../authoring_assets/foliage.rs) reconnaît le profil privé v13 et le shader S_Foliage. Après vérification des empreintes, une copie de rendu en mémoire utilise les coordonnées UV et les PNG de couleur d’origine, les faces doubles et la découpe alpha selon les propriétés du matériau. Les programmes DirectX embarqués ne sont jamais exécutés. Le vent et les ombres utilisent le traitement N32 ci-dessous. Les normales et les masques de surface propres au programme DirectX ne sont pas reproduits. Ce traitement ne donne aucun droit de redistribution, ne transforme pas le Vault et ne qualifie pas le jeu exporté.

### Vent et ombres des arbres · N32

La pose d’un feuillage adapté propose **Vent de la carte**, **Calme** ou **Brise · 6 m/s**. Cette comparaison ne fait pas partie de la commande de placement. Annuler rétablit le vent de la carte. Pour le changer durablement, utiliser **Vent de la carte** dans le document du Studio.

Le mouvement est calculé par rapport à la pose de repos, selon la direction, la vitesse et la phase du vent. La rotation dépend du pivot du modèle. La géométrie des ombres suit ce même mouvement. Elle est partagée par les occurrences d’un même couple maillage et matériau. Les grandes faces sont subdivisées puis filtrées selon la transparence de la texture. Cette approximation évite les ombres rectangulaires des plans de feuilles sans reproduire une découpe par pixel. Une texture sans couverture exploitable est signalée au journal.

### Lancement

Le Studio recherche `forge-studio-vulkan.exe` à côté de `forge-studio.exe`. Le frontend de développement est servi par Trunk. Aucun script de prototype, chemin de bibliothèque précompilée ou dossier de preuves n’est nécessaire au lancement. Le catalogue vient de la configuration du Studio ou du Vault local. Les brouillons et préférences sont dans `%LOCALAPPDATA%/OpenRPG Forge/Studio/Vulkan` par défaut. Pour réutiliser les anciens brouillons locaux, désigner avec `FORGE_VULKAN_DATA` le répertoire contenant `travail` et `preferences` avant le lancement. La carte ouverte reste la référence pour la révision.

Pour une livraison privée Windows, la cible `studio-vulkan` de `scripts/delivery/complete_rebuild.py` produit le compagnon. Fournir à `scripts/delivery/build_delivery.py` l’exécutable avec `--studio-vulkan`, sa preuve de compilation avec `--studio-vulkan-proof` et l’empreinte attendue de cette preuve avec `--studio-vulkan-proof-sha256`. Omettre les trois pour un Studio WebGPU seul. Le compagnon n’est pas une application à lancer séparément.

Le conditionnement de l’installation et la qualification de la parité sont distincts du build de développement. Consulter le [plan de remplacement](../../../../docs/planning/REMPLACEMENT_STUDIO.md) et la [décision technique](../../../../docs/ADR/ADR-0100-studio-vulkan.md).
