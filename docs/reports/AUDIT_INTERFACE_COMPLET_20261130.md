# Audit complet de l'interface OpenRPG Forge — schéma global, brique par brique, pistes d'amélioration

**Date :** 30 novembre 2026
**Périmètre (lecture seule) :** `H:\OpenRPG` — `apps\forge_studio`, `apps\forge_launcher` (+ `launcher-aube`), `apps\forge_runtime`, `apps\forge_aurora_visual`, `crates\forge_engine`/`forge_gameplay`/`forge_world`/`forge_tidewater`, `sites\`
**Méthode :** 4 auditeurs parallèles (Studio Leptos, Launcher, Sites publics, UI 3D Bevy) + recoupement manuel. Aucune modification de fichier. Citations au format `chemin:ligne` relatif à `H:\OpenRPG`.

---

## 0. Résumé exécutif

OpenRPG Forge expose **quatre interfaces utilisateur distinctes**, construites sur **deux technologies** (DOM Leptos/WASM + webview Tauri d'un côté, Bevy UI natif de l'autre) et **une base de code « codex » dupliquée en 5 copies** :

| Interface | Technologie | Emplacement | Rôle |
|---|---|---|---|
| **Studio Forge** (éditeur) | Tauri 2 + Leptos/WASM + canvas WebGPU Bevy embarqué | `apps\forge_studio` | Créer/retoucher les mondes, bibliothèque d'assets, assistant IA, export |
| **Launcher du jeu** | Tauri 2 + webview (SPA hash-router) + pont Rust | `apps\forge_launcher\canonical-ui` + `scripts\desktop.js`/`aube.js` ; source web `launcher-aube` | Jouer/reprendre, installer, coop, maintenance, codex embarqué |
| **Sites publics** | HTML/CSS/JS statique zéro réseau | `sites\openrpgforge-ovh` (+ `openrpg-forge\dist`) | Landing karenax.net/openrpgforge, manifeste, codex public |
| **Jeu exporté / visite 3D** | Bevy natif 100 % Bevy UI | `apps\forge_runtime`, `apps\forge_aurora_visual`, `crates\forge_engine\native_gameplay` | HUD, panneau PARTIE (G), réglages (F2), overlay diagnostics |

**Constat global :** architecture saine et bien séparée (logique pure sans UI dans `forge_gameplay`/`forge_world`, protocoles IPC typés `deny_unknown_fields`, CSP stricte, accessibilité DOM globalement bonne). Les vraies dettes : **duplication manuelle du codex (5 copies déjà divergentes)**, **`content.js` de 1,5 Mo parsé de façon bloquante**, **code mort** (playtest embarqué retiré mais toujours monté ; onglet Multijoueur du launcher vide), **dist/ du launcher périmé**, **absence de navigation clavier dans le panneau PARTIE du jeu**, et quelques **fuites de chemins locaux / liens absolus** dans les fichiers publiés.

---

## 1. Schéma complet de l'ensemble

### 1.1 Arborescence des interfaces

```
H:\OpenRPG
│
├─ apps\forge_studio ................ STUDIO (Tauri 2 + Leptos WASM, fenêtre "main" sur index.html?authoring=1)
│   ├─ index.html (19 L) → Trunk → styles.css + 4 JS utilitaires + WASM (wasm-opt=z)
│   ├─ src\main.rs (1 115 L) : binaire Tauri, 21 commandes #[tauri::command], toutes bornées (label "main" + tailles)
│   └─ src\lib.rs (3 844 L) : routage par query string (start() L1251) + composant racine + pont Tauri
│       ├─ ?authoring=1 → AuthoringWorkspace (authoring_viewport.rs:73-180) — ÉDITEUR
│       │    ├─ topbar : LibraryLauncher, AssetImportLauncher, WindowControls, menu Aide & diagnostics
│       │    ├─ aside outils : AuthoringControls (authoring_controls.rs:140-494, 8 onglets :
│       │    │    Modules | Terrain | Nature | Chemins | Eau | Objets | Construire | Départ & suivi)
│       │    │    ├─ CommandBar (Appliquer/Annuler/Rétablir/Sauvegarder) + LaunchGame (jeu en fenêtre séparée)
│       │    │    ├─ dock authoring_dock.rs (8 panneaux dockables, prefs localStorage versionnées)
│       │    │    └─ journal d'événements aria-live
│       │    └─ section vue 3D : canvas #forge-authoring-canvas (Bevy WebGPU embarqué) + HUD DOM
│       │         (WorkspaceWelcome, MapLoading, PausedView, ToolMode, CompassHud, AxisHud, statut aria-live)
│       ├─ bibliothèque plein écran → LibraryWorkspace (asset_library_ui.rs:19-294) : recherche, filtres,
│       │    pagination ±24, inspecteur AssetDetails ; natif : read_asset_library
│       ├─ 2ᵉ écran "Atelier" → SecondaryWorkspace (atelier_ui.rs:406-502) + protocole atelier_protocol.rs
│       ├─ dialogues : import d'assets (asset_import_ui.rs), Assistant IA (assistant_ui.rs:182-377,
│       │    double consentement, brouillon localStorage), MCP (mcp_ui.rs), export module .orpmod (module_export_ui.rs)
│       └─ défaut → Studio "Visual Workspace" (lib.rs:1265-1664) : scènes de preuve Gate0/VisualValley,
│            canvas #forge-canvas, hiérarchie, inspecteur, métriques, ledgers debug
│
├─ apps\forge_launcher .............. LAUNCHER DU JEU EXPORTÉ (Tauri 2, fenêtre 1600×960)
│   ├─ canonical-ui\  index.html (30 L, squelette SPA) + app.js (45 Ko, hash-router) + codex-core.js (8,6 Ko)
│   │    + content.js (1,57 Mo, 1 ligne, généré) + styles.css (22,6 Ko) + assets/ (68 images)
│   │    routes # : accueil · aventures (Jouer) · multijoueur · guide · bestiaire · réglages · a-propos
│   ├─ scripts\  build-aube.mjs (canonical-ui → dist/, profils aube/standalone) · serve-aube.mjs (127.0.0.1:1430)
│   │    · desktop.js (66,5 Ko, 1 314 L : pont __TAURI__ + shell standalone complet : installer/désinstaller,
│   │      jouer/reprendre, coop complet renderCooperative L367-615, rollback) · aube.js (7,6 Ko : profil Aube,
│   │      bouton #launch-tidewater + liste modules)
│   └─ src\ (Rust) : contrat LauncherCommand kebab-case (lib.rs:88-331) → main.rs dispatch → play.rs,
│        installed_play.rs, installer.rs, maintenance.rs, cooperative.rs (1 201 L), webview_probe.rs
│        (26 commandes invoquées ; save-settings jamais appelé)
│
├─ launcher-aube\ ................... SOURCE WEB DU « CODEX AUBE » (SPA identique à canonical-ui, profil web pur,
│   │                                    servi par http.server, + build_content.py, tests, evidence/)
│
├─ sites\ ........................... SITES PUBLICS (statiques, zéro appel réseau)
│   ├─ openrpgforge-ovh\  index.html (42,7 Ko, one-page 10 sections : accueil/projet/mondes/liberte/
│   │    bibliotheque/studio/fonctionnement/vision/avancement + FAQ + lightbox <dialog> 4 captures)
│   │    · manifeste.html (26 Ko, 8 chapitres, autonome, sans JS) · assets\ (style.css 42 Ko, app.js 9,4 Ko,
│   │      captures.js 1,7 Ko, world-valley.webp 435 Ko LCP, captures/ ~5 Mo + provenance.json sha256)
│   │    └─ codex\ : SPA identique famille launcher (index.html + app.js 45,5 Ko + codex-core.js + content.js
│   │         1,57 Mo + styles.css + 68 webp = 26,9 Mo + sources/ manifest.json 138 sources sha256)
│   └─ openrpg-forge\  README + .openai\hosting.json (sert dist\ = miroir adapté au domaine chatgpt.site)
│
└─ Jeu / visite 3D (Bevy natif, 100 % Bevy UI)
    ├─ apps\forge_runtime : HUD + panneau PARTIE (G) crates\forge_engine\src\native_gameplay\presentation.rs
    │    (boutons Sauvegarder/Reprendre/Nouvelle partie/Quitter + actions/dialogues filtrées par portée + LOS Rapier)
    │    · menu réglages F2 plein écran apps\forge_runtime\src\module_game\graphics\ui.rs (navigation clavier complète)
    │    · overlay diagnostics "warming up" forge_engine\src\lib.rs:1149-1168 + frame_overlay.rs
    ├─ apps\forge_aurora_visual : HUD minimal (1 texte) app de qualification automatisée
    └─ crates\forge_gameplay, forge_world, forge_tidewater : ZÉRO UI (logique pure — bon découpage)
```

### 1.2 Flux entre les interfaces

```
Site public (karenax.net/openrpgforge) ── docs/captures ──► Studio (création, retouche, test)
                                                        │  export .orpmod / kit jeu + launcher embarqué
                                                        ▼
                                              Launcher du jeu (installé avec le jeu)
                                                        │  request-launch / request-resume / coop
                                                        ▼
                                              Jeu exporté (forge_runtime, fenêtre séparée Bevy)
                 ▲                                              │
                 └──── sauvegarde/reprise ◄────────────────────┘

Le codex (guide + bestiaire) est embarqué à l'identique dans : launcher-aube, canonical-ui, forge_launcher\dist,
sites\openrpgforge-ovh\codex, sites\openrpg-forge\dist\codex  → 5 copies manuelles (voir §4, D-02).
```

---

## 2. Audit brique par brique (résumé des rapports détaillés)

### 2.1 Studio Forge (`apps\forge_studio`) — 4 écrans, ~37 composants `#[component]`, 293 fichiers Rust

**Écrans :** AuthoringWorkspace (éditeur, route par défaut) · Studio Visual Workspace · LibraryWorkspace (plein écran) · SecondaryWorkspace (2ᵉ écran) + dialogues transverses (import, assistant IA, MCP, export).

**Points forts**
- Bus de commandes unique avec preview/apply explicite, garde anti double-requête, journal `aria-live` (`authoring_controls.rs:241-260, 485-493`).
- Accessibilité DOM soignée : labels explicites, `role="status"/"alert"`, `aria-pressed`, `aria-current`, `aria-describedby`+`aria-invalid` sur erreurs de formulaire (`authoring_gameplay/editor.rs:314,343-356`), canvas avec `tabindex`/`aria-label`/`aria-describedby`, raccourcis testés (`editor_shortcut.rs:3-33`, `authoring_shortcuts.rs:36-80`), panneaux dockables avec prefs versionnées et tests (`panel_layout.rs:132-195`).
- Sécurité : protocoles IPC typés `deny_unknown_fields` avec doc explicite (« No provider URL/key… from AI tools », `assistant_protocol.rs:1`), commandes bornées côté natif, CSP stricte, consentement double pour l'assistant IA (`assistant_ui.rs:364-377`).
- 0 TODO/FIXME dans `src`.

**Problèmes notables**
- Composants monolithes : `authoring_controls.rs` (1 125 L, `#[allow(clippy::too_many_lines)]`), `authoring_gameplay/editor.rs` (1 049 L), `lib.rs` (3 844 L).
- CSS embarqué ré-injecté en `<style>` (`authoring_gold.css` 60 Ko ×2, `asset_library_ui.rs:26,59`, `asset_import_ui.rs:284`) → force `style-src 'unsafe-inline'` dans la CSP (`tauri.conf.json:27`).
- Deux couples de contraste sous 4.5:1 dans le thème gold (`--muted #70675b` sur `--well` = 4,19:1 ; `--gold #99713f` sur panel = 3,80:1).
- `min-width: 960px` fixe sur `html,body` (`styles.css:22`) bloque le zoom/fenêtres étroites.
- Code mort : playtest embarqué retiré (`lib.rs:97-101`) mais `<Show>` et envoi `StartPlaytest` toujours présents (`authoring_controls.rs:449-471`, `authoring_gameplay/hud.rs:144-146` → refus systématique).
- Hiérarchie Studio en boutons plats sans `role="tree"` (`lib.rs:1553-1577`) ; `autofocus` systématique (`asset_library_ui.rs:207`) ; pagination incohérente (24 vs `PAGE_SIZE=40`, `authoring_index_page.rs:3`) ; label anglais « NodeId » (`lib.rs:1613`) ; `index.html` sans `<noscript>`/fallback.

### 2.2 Launcher du jeu (`apps\forge_launcher` + `launcher-aube`)

**Écrans (hash-router) :** accueil · aventures/Jouer (remplacé par `aube.js` dans la webview : « L'île Tidewater », `#launch-tidewater`, liste modules) · multijoueur · guide · bestiaire · réglages · a-propos. Profil standalone (`desktop.js`) : accueil Jouer/Reprendre/Actualiser, installateur/désinstalleur, coop complet, rollback 2 confirmations, dialog Échap modale.

**Points forts**
- SPA codex de qualité : skip-link, `#announcer` `role=status`, `prefers-reduced-motion` CSS+JS, `:focus-visible`, recherche locale testée (`test_codex_core.cjs`), pagination 18/page, images `loading="lazy"`, secrets bestiaire masqués de l'index de recherche (`codex-core.js:13-90`), focus rendu après navigation.
- Pont Tauri unique `execute_launcher_command` (26 commandes), contrat typé, CSP `script-src 'self'`, webview fail-closed (`webview_profile.rs`), tous les `invoke` en try/catch, anti-course (`generation`), focus géré dans la dialog Échap (`desktop.js:48-83`).

**Problèmes notables**
- **🔴 `dist/` périmé** : pas de `aube.js`, `app.js`/`desktop.js` ≠ sources → la webview servie aurait une page Jouer sans bouton de lancement (D-01).
- **🔴 3 copies divergentes du codex** (canonical-ui / launcher-aube / ovh-codex) : `content.js` identique entre canonical et aube mais ≠ ovh ; `app.js`, `styles.css`, `index.html` tous différents ; fins de ligne mixtes CRLF/LF (D-02).
- **🔴 `content.js` = 1 571 052 octets sur UNE ligne**, `<script defer>` bloquant + copie profonde des 81 créatures au démarrage (`app.js:30-33`) — poste perf #1 (D-03).
- Onglet **Multijoueur mort dans le profil Aube** (placeholder « pas encore raccordé », `app.js:188`) alors que `cooperative.rs` (1 201 L) et l'UI coop (`desktop.js:367-752`) existent en profil standalone (M-01).
- `save-settings` exposé côté Rust (`lib.rs:46-80`, `main.rs:367`) mais **jamais appelé** par l'UI ; formulaire Réglages = localStorage uniquement (M-02).
- Re-rendu intégral `innerHTML`/`replaceChildren()` à chaque navigation (focus/scroll perdus, compensés) ; `matching()` calculé 2× (`app.js:209,233`) ; `aria-pressed` du bouton `#motion` initialisé faux ; pas de cible tactile 44 px garantie ; contrastes non audités par outil ; `<style>` injecté par `desktop.js:17-34` force `style-src 'unsafe-inline'` ; références à `E:\OpenRPG_Forge` dans README/scripts alors que le dépôt est sur `H:\OpenRPG`.

### 2.3 Sites publics (`sites\`)

**Pages :** `index.html` (one-page 10 sections + lightbox native 4 captures) · `manifeste.html` (8 chapitres, autonome) · `codex/index.html` (SPA guide 126 rubriques + bestiaire 51 fiches).

**Points forts**
- Site racine exemplaire : contrastes AAA calculés (`--paper`/`--bg` = 10+), OG complet, `srcset`/`sizes`/`width`/`height`/`lazy` WebP partout, `alt` descriptifs, tabs clavier fléché/Home/End, dialog lightbox native avec retour de focus (`captures.js`), scrollspy IntersectionObserver, 15 media queries, `prefers-reduced-motion`, **zéro appel réseau**, provenance sha256 des captures.
- Codex : skip-link, live region, recherche pré-indexée, `document.title` dynamique, images lazy avec dimensions.

**Problèmes notables**
- **🔴 Licence images IA non soldée** : 68 illustrations avec `distribution_review: "required-before-external-release"` (`codex\sources\bestiary-asset-provenance.json:5-7`) sur un site public.
- **🔴 `content.js` 1,5 Mo en une ligne**, parse bloquant + pré-indexation au chargement (`codex\app.js:29-32`).
- Liens absolus `/openrpgforge/` (`codex\index.html:20,22,26`, `manifeste.html:4`) → liens morts si déployé ailleurs (la variante `dist\` a corrigé en `/`).
- **Fuite de chemins locaux publiés** : `E:\OpenRPG_Forge\…` et `%USERPROFILE%\.codex\…` dans `codex\sources\manifest.json:6-691` et `launcher-aube\build_content.py:12-13`.
- SEO codex quasi nul : pas d'OG/canonical/twitter card, favicon `data:,` vide, routage `#hash` → 51 fiches + 126 rubriques **non indexables**, `<main>` vide sans JS.
- `manifeste.html` : pas de skip-link, `<nav>` sans `aria-label`, `<th>` sans `scope` (L65, L98), `scroll-behavior:smooth` sans garde reduced-motion.
- LCP `world-valley.webp` (435 Ko) en background CSS sans preload ; `studio-full.webp` 2,19 Mo ; 2 PNG originaux multi-Mo servis en téléchargement ; `app.js:2-3` `querySelector` sans garde ; cache-busting manuel incohérent (`?v=site1`/`?v=3`) ; `color-scheme: dark light` annoncé mais pas de thème sombre ; pas de `robots.txt`/`sitemap.xml`/404 ; `hosting.json` expose un `project_id` ; code mort côté site (`app.js:72-74,184-192`, whitelist L66).

### 2.4 UI in-game / 3D (Bevy)

**Écrans jeu exporté :** préflight CLI (stderr) → overlay « Forge diagnostics: warming up » → HUD permanent (`presentation.rs:49-68`) + panneau PARTIE (G, `presentation.rs:69-123,399-439`) + menu réglages F2 plein écran (`graphics/ui.rs:227-295`, navigation clavier complète flèches/TAB/Entrée) + état erreur terrain (pause + retry R).

**Points forts**
- Séparation propre : ressource d'état `NativeGameplayUi` + commandes typées ; le HUD ne fait que lire `GameplayRuntime` ; filtrage actions par portée **et LOS Rapier** ; mise à jour minimale (respawn seulement si `GameView` change) ; tests de recovery (`presentation.rs:652-714`).
- Entrées bien gérées : libération du curseur si UI ouverte/Échap (`scene.rs:902-963`), annulation de l'input joueur quand UI ouverte, ordre de systèmes explicite.
- Studio : séparation nette « le canvas observe, le DOM ne pilote pas » (`authoring_gameplay.rs:1`) ; overlay diagnostics désactivé proprement ; double couche DOM + canvas WebGPU documentée.

**Problèmes notables**
- **🔴 Duplication ~200 L** : `game_view/actor_actions/object_actions` recopiés entre `authoring_gameplay.rs:248-432` (pont Studio) et `native_gameplay/presentation.rs:461-644` (HUD jeu) — formats de résumé déjà différents.
- **🔴 Code playtest mort-but-monté** : `GameplayControls` monté (`authoring_controls.rs:468`) envoie `StartPlaytest` systématiquement refusé ; `authoring_playtest.rs` (331 L) construit encore une App Bevy embarquée.
- Panneau PARTIE (G) : boutons **souris uniquement**, pas de focus clavier (contrairement au menu F2) ; un seul `AccessibleLabel` (`presentation.rs:80-85`).
- Police `%WINDIR%/Fonts/segoeui.ttf` en dur et dupliquée (`presentation.rs:41-47`, `graphics/ui.rs:228-233`) — Windows-only, fallback silencieux.
- Pas d'écran de chargement avec progression ni d'écran d'erreur in-game (erreurs → exit code, rien à l'écran) ; scroll du panneau réimplémenté à la main (`presentation.rs:183-207`) ; collision `ZIndex(100)` overlay vs `GlobalZIndex(100)` menu F2 ; double routage clavier DOM/Winit Studio (`input_capture.rs:43-59`).

---

## 3. Tableau consolidé des problèmes (par sévérité)

| # | Sév. | Interface | Zone | Problème |
|---|---|---|---|---|
| 1 | 🔴 | Launcher | `apps\forge_launcher\dist\` | Build dist périmé (pas de `aube.js`, fichiers ≠ sources) — page Jouer cassée si servi tel quel |
| 2 | 🔴 | Codex ×5 | `canonical-ui` / `launcher-aube` / `ovh\codex` / `dist` ×2 | 5 copies manuelles du codex, déjà divergentes (`app.js`, `content.js`, `styles.css`, `manifest.json`) |
| 3 | 🔴 | Launcher + Sites | `content.js` (1,57 Mo, 1 ligne) | Parse JS bloquant à chaque chargement + copie profonde des créatures au démarrage |
| 4 | 🔴 | Jeu 3D | `authoring_gameplay.rs:248-432` vs `native_gameplay\presentation.rs:461-644` | Duplication ~200 L de la vue gameplay jeu/éditeur — risque de divergence |
| 5 | 🔴 | Jeu 3D / Studio | `authoring_playtest.rs`, `hud.rs:144-146` | Code playtest embarqué mort mais monté (requête garantie refusée) |
| 6 | 🔴 | Sites | `codex\sources\bestiary-asset-provenance.json:5-7` | 68 illustrations IA `required-before-external-release` sur site public |
| 7 | 🟠 | Studio | `tauri.conf.json:27` + `include_str!` CSS | `style-src 'unsafe-inline'` forcé par 60 Ko de CSS inline ×2 écrans |
| 8 | 🟠 | Launcher | `app.js:188` vs `desktop.js:367-752` | Onglet Multijoueur mort en profil Aube alors que le backend coop existe |
| 9 | 🟠 | Launcher | `lib.rs:46-80`, `main.rs:367` | `save-settings` jamais appelé — réglages "moteur" décoratifs |
| 10 | 🟠 | Sites | `codex\index.html:20-26`, `manifeste.html:4` | Liens absolus `/openrpgforge/` → morts hors ce chemin |
| 11 | 🟠 | Sites | `codex\sources\manifest.json`, `build_content.py:12-13` | Fuite de chemins locaux `E:\…`, `%USERPROFILE%\…` publiés |
| 12 | 🟠 | Sites | `codex\index.html` head | SEO nul du codex (hash-router non indexable, pas d'OG/canonical) |
| 13 | 🟠 | Jeu 3D | `presentation.rs:130-180` | Panneau PARTIE sans navigation clavier (souris seule) |
| 14 | 🟠 | Jeu 3D | `presentation.rs:41-47`, `graphics\ui.rs:228-233` | Police `segoeui.ttf` via `%WINDIR%`, dupliquée, non portable |
| 15 | 🟠 | Jeu 3D | `forge_runtime\main.rs:67-141`, `lib.rs:1149-1168` | Pas d'écran de chargement/erreur in-game (exit codes seulement) |
| 16 | 🟠 | Studio | `authoring_controls.rs` (1 125 L), `editor.rs` (1 049 L) | Composants monolithes avec `#[allow(too_many_lines)]` |
| 17 | 🟠 | Studio | `authoring_gold.css` | 2 couples de contraste < 4,5:1 (`--muted`/`--well` 4,19 ; `--gold`/panel 3,80) |
| 18 | 🟠 | Studio | `styles.css:22` | `min-width:960px` fixe bloque zoom/fenêtres étroites |
| 19 | 🟠 | Sites | `manifeste.html:3-4,65,98` | Pas de skip-link, nav sans aria-label, `<th>` sans scope, smooth sans reduced-motion |
| 20 | 🟡 | Studio | `lib.rs:1553-1577`, `asset_library_ui.rs:207`, `authoring_index_page.rs:3` | Hiérarchie sans role=tree ; autofocus systématique ; pagination 24 vs 40 |
| 21 | 🟡 | Launcher/Sites | `styles.css` ×3 | Pas de cible tactile 44 px ; contrastes non audités ; `aria-pressed` initial faux ; cache-busting incohérent |
| 22 | 🟡 | Sites | `assets\world-valley.webp`, `captures\studio-full.webp` | LCP en background CSS sans preload ; capture HD 2,19 Mo |
| 23 | 🟡 | Tous | README/scripts | Chemins `E:\OpenRPG_Forge` obsolètes (dépôt sur `H:\OpenRPG`) ; fins de ligne mixtes |
| 24 | ℹ️ | Studio | `lib.rs:1233-1237`, `main.rs:24` | `thread_local!` de signaux ; `window.__TAURI__` global (mitigé par CSP + bornes) |

---

## 4. Pistes d'amélioration (priorisées)

### P0 — Corriger avant toute diffusion / risque immédiat
1. **Régénérer `apps\forge_launcher\dist\` via `build-aube.mjs` avant chaque packaging** et brancher `test-build.mjs`/`test-desktop.mjs` en CI (assertion : dist contient `aube.js`, `desktop.js` == `scripts\desktop.js`). *(#1)*
2. **Source unique du codex** : désigner `launcher-aube` (ou `canonical-ui`) comme canonique et générer par script les 3 cibles (webview Tauri, site OVH, dist chatgpt.site) avec paramètres `BASE_PATH` + `ASSET_FORMAT` (webp/png) + flag standalone ; ajouter un diff CI entre copies. Unifier les fins de ligne (`.gitattributes` LF). *(#2, #10, #23)*
3. **Alléger `content.js`** : émettre du JSON chargé par `fetch` + parse différé (ou split `content-guide.js`/`content-bestiary.js` chargés à la demande) ; lazy-charger les images par famille ; déplacer la pré-indexation recherche dans `requestIdleCallback`. *(#3)*
4. **Dé-dupliquer la vue gameplay** : déplacer `game_view/actor_actions/object_actions` dans `forge_gameplay` (point d'ancrage naturel : `DialogueView`, `lib.rs:47`), consommé par le HUD Bevy (`presentation.rs`) et le pont Studio (`authoring_gameplay.rs`). *(#4)*
5. **Décider du playtest embarqué** : supprimer `authoring_playtest.rs`, `authoring_playtest_controls.rs`, le montage `authoring_controls.rs:383-385,468` et l'envoi `hud.rs:144-146` (le jeu reste en fenêtre séparée). *(#5)*
6. **Régler la licence des 68 illustrations IA** (`distribution_review: required-before-external-release`) avant toute mise à jour publique du site. *(#6)*

### P1 — Accessibilité & robustesse
7. Panneau PARTIE (G) : navigation clavier à focus (même mécanisme que le menu F2 : flèches/TAB/Entrée, `graphics\ui.rs:655-690`) ; `AccessibleLabel` sur tous les boutons Bevy in-game.
8. Studio : remplacer `min-width:960px` par un layout fluide ; skip-link + `role="main"` sur chaque écran racine ; `role="tree"/"treeitem"` sur la hiérarchie ; remonter les contrastes gold à ≥ 4,5:1 ; remplacer `autofocus` par focus sur le `<dialog>` ; unifier la pagination (constante partagée).
9. `manifeste.html` : skip-link, `aria-label` sur la nav, `scope="col"` sur les `<th>`, garde `prefers-reduced-motion` sur `scroll-behavior`.
10. Jeu : écran de chargement avec progression + écran d'erreur in-game (au lieu des exit codes) ; trousse UI Bevy réutilisable (bouton commun, police embarquée via `include_bytes!` au lieu de `%WINDIR%`).
11. Launcher : cibles tactiles ≥ 44 px, audit de contrastes (axe/Lighthouse), `aria-pressed` initial correct sur `#motion`, `maxlength` visible sur la recherche.

### P2 — Performance & packaging
12. Sortir les CSS des `include_str!` inline (60 Ko ×2) vers des fichiers servis par Trunk → retirer `'unsafe-inline'` de la CSP Studio ; remplacer le `<style>` injecté par `desktop.js` par une classe statique → idem côté launcher.
13. LCP du site : preload de `world-valley.webp` (ou `<img fetchpriority="high">`) ; réencoder `studio-full.webp` (2,19 Mo) en AVIF/q75 ; convertir les PNG originaux en WebP pour le téléchargement.
14. Cache/hébergement : gzip/brotli + `Cache-Control: immutable` sur `assets\*`, `?v=` unique par build ; `robots.txt`, `sitemap.xml`, page 404 ; pré-rendre ou rendre crawlables les fiches du codex (51 + 126 URLs).
15. Rendu : mettre en cache `matching()` (éviter le double calcul `app.js:209,233`) ; ne re-rendre que la liste de résultats en conservant le focus.

### P3 — Cohérence, SEO & maintenance
16. Brancher ou supprimer les bouts morts : `save-settings` (commande Rust jamais appelée), onglet Multijoueur du profil Aube (réutiliser `renderCooperative` via le pont ou retirer l'onglet).
17. SEO : canonical + OG complet + Twitter cards sur les 3 pages ; favicon codex = `forge-mark.svg` ; meta description dynamique par fiche ; retirer le `project_id` de `hosting.json` du dépôt public.
18. Nettoyer les fuites de chemins locaux (`manifest.json`, `build_content.py`, README) ; documenter que `content.js` est généré (ne pas éditer à la main).
19. Extraire des composants réutilisables côté Studio (`StatusLine`/`ErrorAlert`/`EmptyState`) ; remplacer les `thread_local!` de signaux par `provide_context` ; découper `AuthoringControls` et `GameplayEditor` en sous-composants par onglet.
20. Harmoniser les deux systèmes de raccourcis (Studio : Ctrl+Entrée/S/Z/Y ; jeu : G/F2/F5/F9/R/F11) via une couche de mapping partagée documentée ; monter le menu F2 à `GlobalZIndex(200)` pour lever la collision avec l'overlay.
21. QA navigateur réelle sur les sites (le README `sites\openrpg-forge` admet qu'aucun contrôle visuel navigateur n'a été fait) ; vérifier les 4 liens GitHub externes (branche `Rust`).

---

## 5. Annexes

### 5.1 Poids des principales briques d'interface

| Fichier | Taille | Remarque |
|---|---|---|
| `launcher-aube\content.js` (= `canonical-ui\content.js`) | 1 571 052 o, 1 ligne | généré par `build_content.py` — parse bloquant |
| `sites\openrpgforge-ovh\codex\content.js` | 1 571 141 o, 1 ligne | variante webp |
| `apps\forge_launcher\scripts\desktop.js` | 66 532 o (1 314 L) | pont + shell standalone |
| `apps\forge_studio\src\lib.rs` | 165 Ko (3 844 L) | cœur frontend |
| `apps\forge_studio\src\authoring_gold.css` | 59 786 o (556 L) | injecté inline ×2 écrans |
| codex `app.js` ×3 variantes | 44,8–45,5 Ko | 3 versions divergentes |
| `apps\forge_studio\src\asset_library_native.rs` | ~302 Ko (7 234 L) | plus gros fichier du workspace (backend natif) |
| `sites\openrpgforge-ovh\codex\assets` | 26,9 Mo (68 webp) | lazy |
| `sites\openrpgforge-ovh\assets\captures` | ~5 Mo | dont studio-full.webp 2,19 Mo |
| `sites\openrpgforge-ovh\index.html` | 42 682 o | one-page minifiée |

### 5.2 Chaîne de duplication du codex constatée

`launcher-aube\` (source, avec générateur + tests) → `apps\forge_launcher\canonical-ui\` (copie, README forge_launcher:3) → `apps\forge_launcher\dist\` (+ desktop.js, périmé) → `sites\openrpg-forge\dist\codex\` → `sites\openrpgforge-ovh\codex\`. Seul `codex-core.js` est stable (identique dans 4/5 copies). `app.js`, `content.js`, `styles.css`, `index.html`, `sources\manifest.json` divergent déjà.

### 5.3 Points positifs transverses à conserver

- Contrats IPC typés `deny_unknown_fields` avec docs de sécurité explicites ; commandes Tauri bornées (label + taille) ; CSP stricte des deux côtés ; webview fail-closed.
- Accessibilité DOM : skip-links, live regions, `aria-pressed/current/invalid/describedby`, focus management (dialogs, navigation, erreurs), `prefers-reduced-motion` CSS+JS, contrastes site racine AAA.
- Sites : zéro appel réseau, WebP + srcset + lazy + provenance sha256, dialog native exemplaire.
- 0 TODO/FIXME dans les frontaux audités ; tests unitaires présents sur les parties sensibles (codex-core, panel_layout, presentation recovery).

---

*Rapport généré en lecture seule le 30/11/2026. Sources : rapports détaillés des 4 auditeurs (Studio, Launcher, Sites, UI Bevy) + recoupement manuel des tailles et structures de fichiers.*
