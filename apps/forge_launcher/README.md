# Launcher installé — L’Aube des royaumes

La présentation Aube utilisée par le build est conservée dans `canonical-ui`.
Le dossier local `launcher-aube` conserve le prototype web. Le générateur
éditorial est `scripts/build_codex_content.py`. La coque desktop provient de
`OpenRPG_Forge-Launcher-Prototype/prototypes/forge_launcher` sans modifier ce checkout.
Le frontend embarqué conserve le guide, le bestiaire, la navigation et le dialogue
de sortie. Le build Aube applique la même édition sans illustrations que les candidats
web tant que la revue de diffusion est en attente. Le générateur éditorial conserve
le prototype local illustré. Le seul raccord de distribution utilise les recettes
génériques `forge_delivery` pour le jeu installé et sa copie utilisateur du workspace.
Le menu Jouer conserve Tidewater et présente les modules `.orpmod` admis dans
l’installation, avec un choix explicite de carte. Pour un jeu autonome admis,
la vue native du jeu indique les cartes et leurs sauvegardes. « Reprendre »
transmet les identifiants de carte et l’empreinte de la sauvegarde au service
de reprise commun. Le menu relit ces états à la fermeture du jeu. Les
installations historiques conservent leur inventaire de modules vérifié.

`Forge.exe` ouvre ce launcher dans la livraison historique qui comprenait
aussi `Forge-ContentManager.exe` et son assistant NSIS.
`--root DOSSIER` sélectionne l’installation ; sinon la racine de l’exécutable
est utilisée. Les diagnostics `--verify-distributable` et `--verify-webview RECU`
du launcher canonique restent disponibles. Aucun serveur web de développement requis.

## Régénérer le codex

Depuis la racine du dépôt, régénérer le corpus après une modification du guide
ou du bestiaire. L’option `--check` vérifie le corpus à l’octet près sans écrire.

```powershell
python -B apps/forge_launcher/scripts/build_codex_content.py
python -B apps/forge_launcher/scripts/build_codex_content.py --check
node apps/forge_launcher/scripts/build-aube.mjs
node apps/forge_launcher/scripts/test-build.mjs
node apps/forge_launcher/scripts/test-desktop.mjs
```

Pour les sites, la [recette des candidats publics](#recette-des-candidats-publics)
utilise les mêmes contenus et écarte les images dont la revue est en attente.

### Recette des candidats publics

Depuis la racine du dépôt, préparer deux dossiers de sortie neufs. Les chemins
de source désignent les deux bases web locales de l’audit.

```powershell
python -B scripts/Stage-PublicCodex.py --source sites/openrpgforge-ovh --output .build/tmp/codex-ovh-recette
python -B scripts/Stage-PublicCodex.py --source sites/openrpg-forge/dist --output .build/tmp/codex-sites-recette
```

Le générateur conserve la base et les liens de chaque site, exclut les 68
illustrations en attente de revue et écrit les manifestes portables. Examiner
les dossiers générés pour la validation de diffusion.

## Transition Gate 7 vers un launcher par jeu (2 novembre 2026)

Le launcher décrit ci-dessus est l'existant Aube. La cible est un launcher propre à
chaque jeu exporté par le Studio, configuré depuis son projet et limité à ses contenus
admis ; Tidewater et les contenus Aube restent des références. Cette migration n'est
pas encore réalisée. Les préférences Rust sont conservées pour la session seulement ;
le frontend Aube possède séparément ses préférences WebView et ne les applique pas au
moteur. La matrice des commandes, dépendances et preuves à rejouer figure dans la
campagne Gate 7 `editor-launcher-d1-inventory-001.md` et l'addendum ADR-0021.

Le shell commun propose désormais un profil de jeu autonome :
`FORGE_LAUNCHER_PROFILE=standalone` et `FORGE_LAUNCHER_DIST` produisent le frontend
sans contenus Aube dans un nouveau dossier temporaire. `FORGE_LAUNCHER_DIST` doit
être un chemin absolu, inexistant et directement sous `.build/tmp` du workspace ;
une autre racine temporaire absolue, existante et hors checkout peut être fournie
par `FORGE_LAUNCHER_TEMP_ROOT`. Les liens et jonctions dans cette racine sont
refusés. Le dossier `apps/forge_launcher/dist` reste réservé au profil Aube.
Le build Cargo de production sélectionne `--features standalone` et passe dans
`TAURI_CONFIG` un chemin vers ce frontend relatif à `apps/forge_launcher` sous
`build.frontendDist`, par exemple `../../../.build/tmp/mon-frontend`. Sur Windows,
un chemin absolu peut être interprété comme une URL et laisser le frontend vide.
La feature sélectionne le contrôle du frontend
attendu et le marqueur `FORGE_LAUNCHER_STANDALONE_FRONTEND_READY` pour
`--verify-distributable` ; le profil Aube reste le comportement par défaut et garde
son propre marqueur. Le nom du produit et le titre initial générique sont vérifiés
avant d'ouvrir la fenêtre. Les builds utilisent le même cache Cargo et le même nom
de binaire : leurs compilations doivent être coordonnées et chaque binaire doit
être conservé et épinglé avant le build suivant.

```json
{"productName":"OpenRPG Forge","build":{"frontendDist":"../../../.build/tmp/mon-frontend"},"app":{"windows":[{"label":"main","title":"Jeu","width":1600,"height":960,"minWidth":1280,"minHeight":720,"resizable":true,"maximized":true,"fullscreen":false,"decorations":true,"transparent":false,"shadow":true,"backgroundColor":"#071b1b"}]}}
```

Pour le kit privé Tidewater qui réutilise le guide et le bestiaire d’origine,
générer le frontend autonome avec `FORGE_LAUNCHER_INCLUDE_CODEX=1`. Les rubriques
de jeu utilisent le même pont natif. Le profil autonome standard conserve ses
contenus propres au projet. La génération accepte un nouveau dossier enfant de
`.build/tmp` en passant sa racine dans `FORGE_LAUNCHER_TEMP_ROOT`.
Le corpus reste celui du launcher de référence et décrit aussi des mécaniques
de conception au-delà du kit jouable.

Les projets coopératifs enregistrent leur plafond dans **Configurer le jeu**.
Le launcher ouvre une campagne par nombre de places. **Nouvelle campagne**
sélectionne une nouvelle génération et conserve les générations précédentes
ainsi que les emplacements historiques. Le serveur de campagne doit être fermé
avant de commencer une nouvelle génération. Sur Windows, **Parcourir…**
sélectionne le dossier dans l’installateur. **Vérifier** contrôle ensuite
la destination avant la confirmation d’installation.

Le frontend autonome affiche l'identité et les cartes du manifeste vérifié et
demande au service natif de lancer l'entrée ou une carte admise. Une sauvegarde
existante impose la reprise tant que les slots de nouvelle partie ne sont pas
disponibles ; une demande de reprise préexistante est conservée. Les réglages
audio, d'affichage et d'accessibilité ne sont pas encore appliqués depuis ce
launcher. Les contrôles de build et les fixtures ne qualifient pas l'interface
visuelle, l'export complet ni l'installation sur machine propre.
