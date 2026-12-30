/* Shared native desktop bridge for installed launchers. */
(() => {
  'use strict';
  const standalone = document.documentElement.dataset.forgeLauncher === 'standalone';
  const invoke = window.__TAURI__?.core?.invoke;
  if (typeof invoke !== 'function') {
    if (standalone) {
      const status = document.querySelector('#main [role="status"]');
      if (status) status.textContent = 'Le launcher ne peut pas accéder au jeu. Fermez-le puis réessayez.';
    }
    return;
  }

  const main = document.getElementById('main');
  const statusText = document.getElementById('announcer');

  const exitDialog = document.createElement('dialog');
  exitDialog.id = 'launcher-exit-dialog';
  exitDialog.setAttribute('aria-labelledby', 'launcher-exit-title');
  exitDialog.setAttribute('aria-describedby', 'launcher-exit-description');
  exitDialog.innerHTML = '<h2 id="launcher-exit-title">Quitter le launcher ?</h2>' +
    `<p id="launcher-exit-description">${standalone ? 'Voulez-vous fermer le launcher ?' : 'Voulez-vous fermer OpenRPG Forge ?'}</p>` +
    '<div class="exit-actions"><button type="button" id="launcher-exit-cancel" autofocus>Annuler</button>' +
    '<button type="button" id="launcher-exit-confirm">Quitter</button></div>' +
    '<p id="launcher-exit-error" role="alert"></p>';
  document.body.append(exitDialog);
  const exitCancel = exitDialog.querySelector('#launcher-exit-cancel');
  const exitConfirm = exitDialog.querySelector('#launcher-exit-confirm');
  const exitError = exitDialog.querySelector('#launcher-exit-error');
  let previousFocus;
  let closing = false;
  function cancelExit() {
    if (closing) return;
    exitDialog.close();
    if (previousFocus?.isConnected) previousFocus.focus();
  }
  function requestExit(focusOrigin) {
    if (closing || exitDialog.open) return;
    previousFocus = focusOrigin || document.activeElement;
    exitError.textContent = '';
    exitDialog.showModal();
    exitCancel.focus();
  }
  document.addEventListener('keydown', event => {
    if (event.key !== 'Escape' || event.repeat) return;
    event.preventDefault();
    if (exitDialog.open) { cancelExit(); return; }
    requestExit();
  });
  exitDialog.addEventListener('cancel', event => { event.preventDefault(); cancelExit(); });
  exitCancel.addEventListener('click', cancelExit);
  exitConfirm.addEventListener('click', async () => {
    if (closing) return;
    closing = true;
    exitConfirm.disabled = true;
    exitCancel.disabled = true;
    try {
      const response = await invoke('execute_launcher_command', { command: { kind: 'window', action: 'close' } });
      if (response?.kind !== 'window-action-accepted') {
        throw new Error(response?.reason || 'La fenêtre est restée ouverte.');
      }
    } catch (error) {
      closing = false;
      exitConfirm.disabled = false;
      exitCancel.disabled = false;
      exitError.textContent = `La fermeture a échoué : ${String(error)}`;
      exitCancel.focus();
    }
  });

  function appendText(parent, tag, text, className) {
    const element = document.createElement(tag);
    element.textContent = text;
    if (className) element.className = className;
    parent.append(element);
    return element;
  }

  function errorMessage(error) {
    return typeof error?.message === 'string' ? error.message : String(error);
  }

  async function readGameStatus(launchId) {
    const response = await invoke('execute_launcher_command', {command: {kind: 'game-status', launch_id: launchId}});
    if (response.kind !== 'game-status' || response.launch_id !== launchId || !response.status) {
      throw new Error(response.reason || 'Réponse de suivi invalide.');
    }
    if (!['running', 'exited', 'superseded'].includes(response.status.state)) {
      throw new Error('État du jeu inconnu.');
    }
    return response.status;
  }

  function canLaunchZone(zone, resume) {
    return !!zone && zone.pending_resume !== null && (resume
      ? zone.resume.status === 'ready'
      : zone.pending_resume === false && zone.resume.status === 'absent');
  }

  function localized(ui, key, fallback) { return typeof ui?.[key] === 'string' && ui[key].trim() ? ui[key] : fallback; }
  function resumeDescription(zone, ui = {}) {
    if (!zone) return localized(ui, 'launcher.map_missing', 'Cette carte est indisponible.');
    if (zone.pending_resume === null) return zone.resume.status === 'unavailable'
      ? zone.resume.reason : localized(ui, 'launcher.pending_unknown', 'Impossible de vérifier la demande de reprise.');
    if (zone.pending_resume && zone.resume.status !== 'ready') return localized(ui, 'launcher.pending_missing', 'Une reprise est en attente mais sa sauvegarde est indisponible.');
    if (zone.pending_resume) return localized(ui, 'launcher.pending', 'Une reprise est en attente. Choisissez Reprendre.');
    if (zone.resume.status === 'ready') return localized(ui, 'launcher.saved', 'Une sauvegarde existe. Choisissez Reprendre pour préserver votre progression.');
    if (zone.resume.status === 'unavailable') return zone.resume.reason;
    return '';
  }

  if (!standalone) {
    window.ForgeDesktop = Object.freeze({invoke, main, statusText, appendText, readGameStatus, canLaunchZone, resumeDescription});
    return;
  }
  startStandalone();

  function startStandalone() {
    const brand = document.getElementById('launcher-brand');
    const footer = document.getElementById('launcher-footer');
    const selections = new WeakMap();
    let launching = false;
    let trackedLaunch = null;
    let game = null;
    const tr = (key, fallback) => localized(game?.ui, key, fallback);
    let problem = '';
    let loading = false;
    let generation = 0;
    let installing = true;
    let launchStatus = 'Prêt à jouer.';
    let rollbackStage = 'idle';
    let rollbackMessage = '';
    let rollbackError = '';
    let rollbackBusy = false;
    let restartNeeded = false;
    let uninstallStage = 'idle';
    let uninstallBusy = false;
    let uninstallError = '';
    let handoffPath = '';
    let legacyInstallationFound = false;
    let legacyBusy = false;
    let coopState = null;
    let coopBusy = false;
    let coopProblem = null;
    let coopPanel = null;
    let coopTimer = null;
    // The host's explicit choice between the two campaign copies stays local
    // until the launcher command carries it.
    let recoveryChoice = 'committed';
    let recoveryConfirmed = false;
    let recoveryPinsShown = null;
    // The guest's own short address stays in memory only, to seed the retry
    // after its client exits. The chosen code is never kept or restored.
    let guestReturn = null;

    function entryZone() {
      return game.modules.flatMap(module => module.zones).find(zone =>
        zone.selection.module_id === game.entry.module_id && zone.selection.area_id === game.entry.area_id);
    }

    // The slot and its reviewed hash stay with the starting map. The resident
    // map is display-only, and must belong to that same admitted module.
    function soloResumeDescription(zone) {
      if (!zone?.resident_area_id || !canLaunchZone(zone, true)) return resumeDescription(zone, game?.ui);
      const source = game.modules.find(module => module.zones.includes(zone));
      const matches = source?.zones.filter(candidate =>
        candidate.selection.module_id === zone.selection.module_id &&
        candidate.selection.area_id === zone.resident_area_id);
      const name = matches?.length === 1 ? matches[0].name?.trim() : '';
      if (!name) return resumeDescription(zone, game?.ui);
      return zone.pending_resume
        ? tr('launcher.pending_area', 'Une reprise est en attente sur « {area} ». Choisissez Reprendre.').replace('{area}', () => name)
        : tr('launcher.saved_area', 'Dernière sauvegarde : « {area} ». Choisissez Reprendre pour continuer.').replace('{area}', () => name);
    }

    function zoneFor(choice) {
      return choice?.module ? choice.module.zones[choice.select.selectedIndex] : entryZone();
    }

    function updateControls() {
      for (const control of main.querySelectorAll('button')) {
        if (control.id === 'refresh-game') {
          control.disabled = launching;
          continue;
        }
        if (!selections.has(control)) continue;
        const choice = selections.get(control);
        const zone = zoneFor(choice);
        const resume = !!choice?.resume;
        control.hidden = resume && zone?.resume.status !== 'ready';
        control.disabled = launching || legacyBusy || trackedLaunch !== null || !canLaunchZone(zone, resume);
      }
      const newGame = main.querySelector('#launcher-new-game');
      const continueGame = main.querySelector('#launcher-continue');
      if (newGame && continueGame) {
        const entry = entryZone();
        const canContinue = !!entry && entry.pending_resume !== null && entry.resume.status === 'ready';
        for (const [control, primary] of [[newGame, !canContinue], [continueGame, canContinue]]) {
          const classes = String(control.className || '').split(/\s+/).filter(name => name && name !== 'primary');
          if (primary) classes.push('primary');
          control.className = classes.join(' ');
        }
      }
      showCoopStatus();
    }

    // Keep this order aligned with the Studio's 16 illustrated menu symbols.
    const menuGlyphs = ['➤', '✦', '⚓', '♟♟', '⚙', '⏻', '✧', '★', '✚', '◆', '❖', '☀', '☽', '⚔', '♛', '✉'];
    const menuCommands = ['new', 'resume', 'load', 'multiplayer', 'settings', 'quit'];
    const menuFonts = ['', 'system-ui, sans-serif', 'Georgia, serif', 'Consolas, monospace'];
    function menuCaption(part, fallback) {
      return (part?.version === 2 || part?.version === 3) && typeof part.caption === 'string'
        ? part.caption.trim() || fallback : fallback;
    }

    // Dimensions and PNG bytes are checked by the project reader. Keep image
    // sources local to the project, even in a disconnected launcher preview.
    function menuPicture(part) {
      const source = part?.picture;
      return part?.version === 3 && typeof source === 'string' &&
        source.length <= 22 + Math.ceil(262144 / 3) * 4 &&
        /^data:image\/png;base64,iVBORw0KGgo[A-Za-z0-9+/]+={0,2}$/.test(source) ? source : null;
    }

    function menuHidden(part) {
      return part?.version === 3 && part.hidden === true;
    }

    function menuMotion(node, part, rose) {
      const names = ['', 'menu-breathe', 'menu-float', 'menu-sway'];
      if (!names[part.motion] || !part.amplitude) return;
      const amplitude = Math.min(30, Math.max(0, part.amplitude));
      const period = Math.min(10000, Math.max(400, part.period_ms ?? 2000));
      const prefix = rose ? '--rose-' : '--part-';
      node.style.setProperty(prefix + 'motion', names[part.motion]);
      node.style.setProperty(prefix + 'period', period + 'ms');
      node.style.setProperty(prefix + 'amplitude', String(amplitude));
      node.setAttribute(rose ? 'data-moving-rose' : 'data-moving', 'true');
    }

    function styleMenuPart(node, part, {rose = false, free = false} = {}) {
      if (!node || ![1, 2, 3].includes(part?.version)) return;
      const [dx, dy] = part.offset ?? [0, 0];
      const [sx, sy] = part.size ?? [100, 100];
      const v2 = part.version >= 2;
      const rotation = v2 && part.rotation ? ` rotate(${part.rotation}deg)` : '';
      const center = free ? 'translate(-50%,-50%) ' : '';
      const transform = `${center}translate(${dx / 10}vw,${dy / 10}vh)${rotation} scale(${sx / 100},${sy / 100})`;
      const color = part.tint ? 'rgb(' + part.tint.join(',') + ')' : null;
      const opacity = String((v2 ? part.opacity ?? 100 : 100) / 100);
      if (part.version === 3) {
        menuMotion(node, part, rose);
        if (!rose && menuFonts[part.font]) node.style.fontFamily = menuFonts[part.font];
        if (part.hover && !free) {
          node.style.setProperty(rose ? '--rose-hover' : '--part-hover', 'rgb(' + part.hover.join(',') + ')');
          node.setAttribute(rose ? 'data-rose-hover' : 'data-part-hover', 'true');
        }
      }
      if (rose) {
        const picture = menuPicture(part);
        if (picture) {
          node.setAttribute('data-rose-picture', 'true');
          node.style.setProperty('--rose-picture', `url("${picture}")`);
        }
        if (menuHidden(part)) node.setAttribute('data-hide-rose', 'true');
        node.style.setProperty('--rose-transform', transform);
        node.style.setProperty('--rose-layer', String(part.layer ?? 0));
        node.style.setProperty('--rose-opacity', opacity);
        if (color) node.style.setProperty('--rose-color', color);
        if (v2 && part.shadow) node.style.setProperty('--rose-shadow', 'drop-shadow(0 3px 4px #000)');
        return;
      }
      node.style.position = free ? 'fixed' : 'relative';
      node.style.transform = transform;
      node.style.zIndex = String(part.layer ?? 0);
      if (color) node.style.color = color;
      if (v2) {
        node.style.opacity = opacity;
        if (part.font_percent) node.style.setProperty('--part-font', String(part.font_percent / 100));
        if (part.shadow) node.style.textShadow = '0 2px 4px #000, 0 0 1px #000';
      }
    }

    function appendMenuDecoration(id, part) {
      if (part?.version !== 3 || menuHidden(part)) return;
      let node;
      if (part.custom === 1 && menuCaption(part, '')) {
        node = appendText(main, 'span', part.caption, 'menu-decoration');
      } else if (part.custom === 2 && menuPicture(part)) {
        node = document.createElement('img');
        node.className = 'menu-decoration';
        node.alt = '';
        node.src = part.picture;
        main.append(node);
      } else {
        return;
      }
      node.setAttribute('data-decoration', id);
      styleMenuPart(node, part, {free:true});
    }

    function decorateMenu(theme, elements) {
      const parts = theme?.parts ?? {};
      // Icons are decorative children, captions supply the accessible name.
      // Only their existing button or link participates in keyboard navigation.
      menuCommands.forEach((key, index) => {
        const control = elements[key];
        if (!control) return;
        const label = menuCaption(parts[key + '-caption'], control.textContent);
        control.textContent = '';
        const icon = parts[key + '-icon'];
        if (theme?.show_art !== false && !menuHidden(icon)) {
          const glyph = (icon?.version === 2 || icon?.version === 3) && Number.isInteger(icon.icon) ? icon.icon : index;
          const symbol = appendText(control, 'span', '', 'menu-symbol');
          symbol.setAttribute('aria-hidden', 'true');
          const picture = menuPicture(icon);
          if (picture) {
            const image = document.createElement('img');
            image.src = picture;
            image.alt = '';
            symbol.append(image);
          } else {
            symbol.setAttribute('data-glyph', menuGlyphs[glyph] ?? menuGlyphs[index]);
          }
          elements[key + '-icon'] = symbol;
        }
        elements[key + '-caption'] = appendText(control, 'span', label, 'menu-caption');
      });
      for (const [id, node] of Object.entries(elements)) styleMenuPart(node, parts[id]);
      if (theme?.show_art !== false) styleMenuPart(elements.panel, parts.compass, {rose:true});
      for (const [id, part] of Object.entries(parts)) {
        if (/^custom-(?:[1-9]|[1-5]\d|6[0-4])$/.test(id)) appendMenuDecoration(id, part);
      }
    }

    function button(parent, text, className) {
      const result = appendText(parent, 'button', text, className);
      result.type = 'button';
      return result;
    }

    function menuLink(parent, text, href, className = 'button') {
      const result = appendText(parent, 'a', text, className);
      result.href = href;
      return result;
    }

    function setLaunchStatus(message) {
      if (message === launchStatus) return;
      launchStatus = message;
      const status = document.getElementById('standalone-launch-status');
      // A visible live region already announces its own text change.
      const region = status || statusText;
      if (region && region.textContent !== message) region.textContent = message;
    }

    function scheduleLaunchObservation(launchId, delay = 2000) {
      setTimeout(() => observeLaunch(launchId), delay);
    }

    async function observeLaunch(launchId) {
      if (trackedLaunch !== launchId) return;
      try {
        const status = await readGameStatus(launchId);
        if (trackedLaunch !== launchId) return;
        if (status.state === 'running') {
          setLaunchStatus('Lancement demandé. Vous pouvez revenir ici après avoir fermé le jeu.');
          scheduleLaunchObservation(launchId);
          return;
        }
        trackedLaunch = null;
        // A normal client exit says nothing about admission: bring the guest
        // back to its address, never to the invitation code.
        const returned = guestReturn?.launchId === launchId ? guestReturn.gameId : null;
        if (status.state === 'superseded') {
          setLaunchStatus('Le suivi de ce lancement a changé. Les sauvegardes vont être vérifiées.');
        } else if (status.success) {
          setLaunchStatus('Le programme du jeu s’est arrêté. Les sauvegardes vont être vérifiées.');
        } else {
          setLaunchStatus('Le programme du jeu s’est arrêté avec une erreur. Consultez le journal game dans le dossier de données utilisateur.');
        }
        await refresh(returned);
      } catch (error) {
        if (trackedLaunch !== launchId) return;
        setLaunchStatus(`Impossible de suivre le jeu : ${String(error)}. Nouvel essai automatique.`);
        scheduleLaunchObservation(launchId, 5000);
      }
    }

    function render() {
      main.replaceChildren();
      coopPanel = null;
      document.querySelectorAll('.main-nav a').forEach(link => {
        if (link.hash === '#multijoueur') link.hidden = game?.local_cooperative !== true;
        if (['#guide', '#bestiaire'].includes(link.hash)) link.hidden = !game || !window.ForgeCodexView;
      });
      const panel = appendText(main, 'section', '', 'utility');
      if (handoffPath) {
        appendText(panel, 'h1', 'Désinstallation ouverte');
        appendText(panel, 'p', 'Poursuivez dans la fenêtre de désinstallation. Si nécessaire, rouvrez ce programme :');
        appendText(panel, 'p', handoffPath);
        if (uninstallError) {
          const alert = appendText(panel, 'p', uninstallError);
          alert.setAttribute('role', 'alert');
        }
        return;
      }
      if (restartNeeded) {
        const heading = appendText(panel, 'h1', 'Version précédente restaurée');
        heading.tabIndex = -1;
        const status = appendText(panel, 'p', 'Vos sauvegardes sont conservées. Fermez et rouvrez le lanceur pour jouer.');
        status.setAttribute('role', 'status');
        queueMicrotask(() => { if (heading.isConnected) heading.focus({preventScroll: true}); });
        return;
      }
      if (!game) {
        panel.setAttribute('aria-busy', String(loading));
        appendText(panel, 'h1', 'Votre jeu');
        const status = appendText(panel, 'p', loading
          ? 'Vérification du jeu installé…'
          : 'Le jeu est indisponible. Vérifiez son installation puis réessayez.');
        status.setAttribute('role', loading ? 'status' : 'alert');
        if (!loading) {
          button(panel, 'Réessayer', 'button primary').addEventListener('click', refreshOnDemand);
          if (problem) {
            const details = document.createElement('details');
            appendText(details, 'summary', 'Détails du problème');
            appendText(details, 'p', problem);
            panel.append(details);
          }
        }
        return;
      }
      const section = location.hash.slice(1);
      if (window.ForgeCodexView && ['guide', 'bestiaire'].includes(section.split(/[/?]/, 1)[0])) {
        window.ForgeCodexView();
        return;
      }
      document.body.classList.remove('reading');
      const page = ['aventures', 'reglages'].includes(section) || (section === 'multijoueur' && game.local_cooperative)
        ? section : 'accueil';
      document.querySelectorAll('.main-nav a').forEach(link => {
        if (link.hash === `#${page}`) link.setAttribute('aria-current', 'page');
        else link.removeAttribute('aria-current');
      });
      document.title = game.title;
      const visuals = game.presentation || {};
      const raster = value => typeof value === 'string' && /^data:image\/(png|jpeg);base64,[A-Za-z0-9+/=]+$/.test(value);
      const background = document.getElementById('game-presentation-background');
      const backgroundImage = document.getElementById('game-presentation-background-image');
      if (background && backgroundImage) {
        background.hidden = !raster(visuals.background);
        if (background.hidden) backgroundImage.removeAttribute('src');
        else backgroundImage.src = visuals.background;
      }
      let icon = document.getElementById('game-presentation-icon');
      if (raster(visuals.icon)) {
        if (!icon) { icon = document.createElement('link'); icon.id = 'game-presentation-icon'; icon.rel = 'icon'; document.head.append(icon); }
        icon.href = visuals.icon;
      } else icon?.remove();
      if (page === 'multijoueur') {
        renderCooperative(panel);
        return;
      }
      if (page === 'reglages') {
        appendText(panel, 'h1', 'Réglages');
        appendText(panel, 'p', 'En jeu, ouvrez les réglages graphiques avec F2. F11 change le mode d’affichage.');
        appendText(panel, 'p', 'F3 ouvre les préférences de son, de sous-titres, de caméra et de commandes.');
        renderLegacySave(panel);
        renderRollback(panel);
        renderUninstall(panel);
        if (launchStatus !== 'Prêt à jouer.') {
          const status = appendText(panel, 'p', launchStatus);
          status.setAttribute('role', 'status');
          status.id = 'standalone-launch-status';
        }
        return;
      }
      const home = page === 'accueil';
      const theme = game.menu_design;
      if (home) {
        panel.className = theme?.show_art === false ? 'utility voyage-home' : 'utility voyage-home with-compass';
        if (theme && panel.style?.setProperty) {
          panel.style.setProperty('--menu-accent', 'rgb(' + theme.accent.join(',') + ')');
          panel.style.setProperty('--menu-measure', 'clamp(300px,' + (theme.width_percent * 0.26) + 'vw,1160px)');
        }
        if (theme?.title?.trim()) appendText(panel, 'p', game.title, 'game-signature');
      }
      const title = appendText(panel, 'h1', home
        ? menuCaption(theme?.parts?.title, theme?.title?.trim() || game.title)
        : tr('launcher.load', 'Charger une partie'));
      if (!home) {
        menuLink(panel, tr('launcher.main_menu', 'Menu principal'), '#accueil', 'back-results').id = 'launcher-main-menu-link';
        appendText(panel, 'p', tr('launcher.load_help', 'Choisissez une carte et une sauvegarde compatible.'));
      }
      let logo;
      const logoSource = menuPicture(theme?.parts?.logo) ?? visuals.logo;
      if (home && !menuHidden(theme?.parts?.logo) && raster(logoSource)) {
        logo = document.createElement('img');
        logo.src = logoSource;
        logo.alt = `Logo de ${game.title}`;
        logo.className = 'game-presentation-logo';
        panel.prepend(logo);
      }
      const description = home && !menuHidden(theme?.parts?.summary) && menuCaption(theme?.parts?.summary, game.summary);
      const summary = description ? appendText(panel, 'p', description, 'game-summary') : null;
      const menu = home ? appendText(panel, 'nav', '', 'main-menu') : panel;
      if (home) menu.setAttribute('aria-label', tr('launcher.main_menu', 'Menu principal'));
      const startLabel = game.local_cooperative
        ? tr('launcher.play_solo', 'Jouer en solo')
        : tr('launcher.new_game', tr('launcher.play', 'Nouvelle partie'));
      const start = button(menu, startLabel, 'button primary');
      start.id = 'launcher-new-game';
      selections.set(start, null);
      const resumeLabel = tr('launcher.continue', tr('launcher.resume', 'Reprendre'));
      const resumeEntry = button(menu, resumeLabel, 'button');
      resumeEntry.id = 'launcher-continue';
      selections.set(resumeEntry, {resume: true});
      if (home) {
        menuLink(menu, tr('launcher.load', 'Charger une partie'), '#aventures', 'button menu-link').id = 'launcher-load';
        if (game.local_cooperative) {
          menuLink(menu, tr('launcher.multiplayer', 'Multijoueur'), '#multijoueur', 'button menu-link').id = 'launcher-multiplayer';
        }
        menuLink(menu, tr('launcher.settings', 'Paramètres'), '#reglages', 'button menu-link').id = 'launcher-settings';
        const quit = menuLink(menu, tr('launcher.quit', 'Quitter'), '#quitter', 'button menu-link');
        quit.id = 'launcher-quit';
        quit.setAttribute('role', 'button');
        quit.setAttribute('aria-haspopup', 'dialog');
        quit.setAttribute('aria-controls', 'launcher-exit-dialog');
        quit.addEventListener('keydown', event => {
          if (event.key !== ' ' || event.repeat) return;
          event.preventDefault?.();
          requestExit(quit);
        });
      }
      if (game.preference_error) { const warning = appendText(panel, 'p', tr('launcher.preferences_error', 'Préférences joueur illisibles : {detail}').replace('{detail}', () => game.preference_error)); warning.setAttribute('role', 'alert'); }
      const notice = soloResumeDescription(entryZone());
      const status = appendText(panel, 'p', launchStatus === 'Prêt à jouer.' ? (notice || tr('launcher.ready', 'Prêt à jouer.')) : launchStatus);
      status.setAttribute('role', 'status');
      status.id = 'standalone-launch-status';
      start.setAttribute('aria-describedby', status.id);
      resumeEntry.setAttribute('aria-describedby', status.id);
      if (notice && launchStatus !== 'Prêt à jouer.') {
        const entryNotice = appendText(panel, 'p', notice);
        entryNotice.setAttribute('role', 'status');
      }
      const refreshLabel = tr('launcher.refresh', 'Actualiser');
      const refreshButton = button(panel, home ? menuCaption(theme?.parts?.refresh, refreshLabel) : refreshLabel, 'button');
      refreshButton.id = 'refresh-game';
      refreshButton.addEventListener('click', refreshOnDemand);
      if (home) {
        decorateMenu(theme, {
          panel, title, summary, logo, new:start, resume:resumeEntry, status, refresh:refreshButton,
          load:document.getElementById('launcher-load'), multiplayer:document.getElementById('launcher-multiplayer'),
          settings:document.getElementById('launcher-settings'), quit:document.getElementById('launcher-quit')
        });
        updateControls();
        return;
      }
      appendText(panel, 'h2', tr('launcher.choose_map', 'Choisir une carte'));
      const list = document.createElement('ul');
      list.className = 'utility-list';
      for (const module of game.modules) {
        const item = document.createElement('li');
        appendText(item, 'h3', module.name);
        const field = document.createElement('div');
        field.className = 'setting';
        const label = appendText(field, 'label', tr('launcher.map', 'Carte'));
        const select = document.createElement('select');
        select.id = `game-zone-${list.children.length}`;
        label.htmlFor = select.id;
        for (const [index, zone] of module.zones.entries()) {
          const option = appendText(select, 'option', zone.name);
          option.value = String(index);
          if (zone.selection.module_id === game.entry.module_id && zone.selection.area_id === game.entry.area_id) {
            option.selected = true;
          }
        }
        field.append(select);
        item.append(field);
        const play = button(item, game.local_cooperative ? tr('launcher.play_map_solo', 'Jouer cette carte en solo') : tr('launcher.play_map', 'Jouer cette carte'), 'button');
        selections.set(play, {module, select});
        const resume = button(item, tr('launcher.resume_map', 'Reprendre cette carte'), 'button');
        selections.set(resume, {module, select, resume: true});
        const saveStatus = appendText(item, 'p', soloResumeDescription(module.zones[select.selectedIndex]));
        saveStatus.setAttribute('role', 'status');
        select.addEventListener('change', () => {
          saveStatus.textContent = soloResumeDescription(module.zones[select.selectedIndex]);
          updateControls();
        });
        list.append(item);
      }
      panel.append(list);
      updateControls();
    }

    function cooperativeRecovery(playerCount) {
      return (coopState?.player_count ?? 2) === playerCount ? coopState?.recovery : null;
    }

    function renderCooperative(panel) {
      appendText(panel, 'h1', 'Multijoueur');
      appendText(panel, 'p', 'La campagne est enregistrée dans le profil de l’hôte.');
      appendText(panel, 'h2', 'Votre partie');
      const hostOptions = appendText(panel, 'div', '', 'cooperative-settings');
      const capacityField = appendText(hostOptions, 'div', '', 'setting');
      const capacityLabel = appendText(capacityField, 'label', 'Places');
      const capacity = appendText(capacityField, 'select', '');
      capacity.id = 'cooperative-host-capacity';
      capacityLabel.htmlFor = capacity.id;
      const maximum = game.max_cooperative_places ?? 4;
      const choices = game.max_cooperative_places == null
        ? [2, 4] : Array.from({length: maximum - 1}, (_, index) => index + 2);
      for (const count of choices) appendText(capacity, 'option', `${count} places`).value = String(count);
      capacity.value = '2';
      const campaignHint = appendText(capacityField, 'p', 'Chaque nombre de places a sa propre campagne. Une nouvelle campagne conserve la précédente.');
      campaignHint.id = 'cooperative-campaign-hint';
      capacity.setAttribute('aria-describedby', campaignHint.id);
      const scopeField = appendText(hostOptions, 'div', '', 'setting');
      const scopeLabel = appendText(scopeField, 'label', 'Accès à la partie');
      const scope = appendText(scopeField, 'select', '');
      scope.id = 'cooperative-host-scope';
      scopeLabel.htmlFor = scope.id;
      appendText(scope, 'option', 'Sur ce PC').value = 'computer';
      appendText(scope, 'option', 'Sur le réseau local').value = 'lan';
      appendText(scope, 'option', 'Sur Internet').value = 'internet';
      scope.value = 'computer';
      const addressField = appendText(hostOptions, 'div', '', 'setting');
      const addressLabel = appendText(addressField, 'label', 'Adresse IPv4 de ce PC');
      const address = document.createElement('input');
      address.type = 'text';
      address.id = 'cooperative-host-address';
      address.maxLength = 15;
      address.placeholder = '192.168.1.20';
      address.autocomplete = 'off';
      addressLabel.htmlFor = address.id;
      addressField.append(address);
      const firewallHelp = appendText(addressField, 'p',
        'Si les invités restent en attente, vérifiez que le pare-feu de ce PC autorise le serveur du jeu en UDP entrant sur le réseau privé.');
      firewallHelp.id = 'cooperative-firewall-help';
      address.setAttribute('aria-describedby', `${firewallHelp.id} cooperative-host-error`);
      const hostCodeField = appendText(hostOptions, 'div', '', 'setting');
      const hostCodeLabel = appendText(hostCodeField, 'label', 'Code de la partie');
      const hostCode = document.createElement('input');
      hostCode.id = 'cooperative-chosen-code';
      hostCode.type = 'password';
      hostCode.autocomplete = 'off';
      hostCodeLabel.htmlFor = hostCode.id;
      hostCodeField.append(hostCode);
      const hostCodeHelp = appendText(hostCodeField, 'p', 'Choisissez votre code et communiquez-le à vos invités. Vous pouvez laisser ce champ vide.');
      hostCodeHelp.id = 'cooperative-code-help';
      hostCode.setAttribute('aria-describedby', hostCodeHelp.id);
      const internetField = appendText(hostOptions, 'div', '', 'setting');
      const publicLabel = appendText(internetField, 'label', 'Adresse IPv4 publique');
      const publicAddress = document.createElement('input');
      publicAddress.type = 'text';
      publicAddress.id = 'cooperative-public-address';
      publicAddress.maxLength = 15;
      publicAddress.autocomplete = 'off';
      publicLabel.htmlFor = publicAddress.id;
      internetField.append(publicAddress);
      const portField = appendText(hostOptions, 'div', '', 'setting');
      const portLabel = appendText(portField, 'label', 'Port UDP');
      const port = document.createElement('input');
      port.type = 'text';
      port.inputMode = 'numeric';
      port.id = 'cooperative-host-port';
      port.maxLength = 5;
      port.autocomplete = 'off';
      portLabel.htmlFor = port.id;
      portField.append(port);
      const forwarding = appendText(portField, 'p', 'Sur le routeur, redirigez ce port UDP vers l’adresse locale de ce PC et gardez le même port.');
      forwarding.id = 'cooperative-forwarding';
      port.setAttribute('aria-describedby', forwarding.id);
      const recoveryNote = appendText(panel, 'p', 'Deux copies de la campagne ont été trouvées. Choisissez celle à reprendre ; les deux seront archivées avant toute modification.');
      recoveryNote.id = 'cooperative-recovery';
      recoveryNote.hidden = true;
      const recoveryField = appendText(panel, 'div', '', 'setting');
      recoveryField.id = 'cooperative-recovery-choice';
      recoveryField.setAttribute('role', 'radiogroup');
      recoveryField.setAttribute('aria-labelledby', recoveryNote.id);
      recoveryField.hidden = true;
      const recoveryOption = (id, label) => {
        const option = appendText(recoveryField, 'label', '', 'check');
        const input = document.createElement('input');
        input.type = 'radio';
        input.name = 'cooperative-recovery';
        input.id = id;
        input.value = id === 'cooperative-recovery-committed' ? 'committed' : 'interrupted';
        option.append(input);
        appendText(option, 'span', label);
        const hash = appendText(option, 'span', '');
        hash.id = `${id}-hash`;
        return {input, hash};
      };
      const validatedCopy = recoveryOption('cooperative-recovery-committed', 'Sauvegarde validée');
      const interruptedCopy = recoveryOption('cooperative-recovery-interrupted', 'Copie interrompue');
      const recoveryWarning = appendText(recoveryField, 'p', 'La copie interrompue peut contenir des modifications non confirmées.');
      recoveryWarning.id = 'cooperative-recovery-warning';
      const recoveryConfirmField = appendText(recoveryField, 'div', '', 'check');
      const recoveryConfirm = document.createElement('input');
      recoveryConfirm.type = 'checkbox';
      recoveryConfirm.id = 'cooperative-recovery-confirm';
      recoveryConfirmField.append(recoveryConfirm);
      const recoveryConfirmLabel = document.createElement('label');
      recoveryConfirmLabel.htmlFor = recoveryConfirm.id;
      recoveryConfirmLabel.textContent = 'J’ai examiné les deux copies et je confirme restaurer la copie interrompue.';
      recoveryConfirmField.append(recoveryConfirmLabel);
      const hostActions = appendText(panel, 'div', '', 'cooperative-host-actions');
      const open = button(hostActions, 'Héberger', 'button primary');
      const fresh = button(hostActions, 'Nouvelle campagne', 'button');
      const hostError = appendText(panel, 'p', '', 'cooperative-error');
      hostError.id = 'cooperative-host-error';
      hostError.setAttribute('role', 'alert');
      const play = button(panel, 'Jouer dans ma partie', 'button');
      const stop = button(panel, 'Fermer la partie', 'button');
      const invitationField = appendText(panel, 'div', '', 'setting');
      const inviteChoice = appendText(invitationField, 'div', '', 'setting');
      const inviteChoiceLabel = appendText(inviteChoice, 'label', 'Invité');
      const guestSeat = appendText(inviteChoice, 'select', '');
      guestSeat.id = 'cooperative-host-guest';
      inviteChoiceLabel.htmlFor = guestSeat.id;
      const inviteLabel = appendText(invitationField, 'label', 'Code à transmettre');
      const code = document.createElement('input');
      code.type = 'text';
      code.id = 'cooperative-host-code';
      code.readOnly = true;
      inviteLabel.htmlFor = code.id;
      invitationField.append(code);
      const copy = button(invitationField, 'Copier le code', 'button');
      const replaceCode = button(invitationField, 'Remplacer le code', 'button');
      const shareHelp = appendText(invitationField, 'p', 'Envoyez cette adresse à cet invité et indiquez-lui le code que vous avez choisi.');
      shareHelp.hidden = true;
      const disconnectGuest = button(invitationField, 'Déconnecter l’invité', 'button');
      const copyStatus = appendText(invitationField, 'p', '');
      copyStatus.setAttribute('role', 'status');

      const serverPanel = appendText(panel, 'section', '', 'cooperative-server');
      serverPanel.id = 'cooperative-server';
      const serverHeading = appendText(serverPanel, 'h3', 'État du serveur');
      serverHeading.id = 'cooperative-server-heading';
      serverPanel.setAttribute('aria-labelledby', serverHeading.id);
      const timingDiagnostic = appendText(serverPanel, 'p', '', 'sr-only');
      timingDiagnostic.id = 'cooperative-timing-diagnostic';
      timingDiagnostic.hidden = true;
      const serverFacts = appendText(serverPanel, 'dl', '');
      const fact = (label, id) => {
        const row = appendText(serverFacts, 'div', '');
        appendText(row, 'dt', label);
        const value = appendText(row, 'dd', 'Indisponible');
        value.id = `cooperative-${id}`;
        return value;
      };
      const facts = {
        players: fact('Joueurs connectés', 'players'),
        uptime: fact('Durée de la partie', 'uptime'),
        cpu: fact('CPU du serveur', 'cpu'),
        memory: fact('Mémoire du serveur', 'memory'),
        disk: fact('Espace disponible pour la campagne', 'disk'),
        ticks: fact('Cadence de simulation', 'ticks'),
        step: fact('Durée des pas (p95 / p99)', 'step'),
        deadlines: fact('Échéances dépassées depuis l’ouverture', 'deadlines'),
        rtt: fact('Aller-retour réseau maximal', 'rtt'),
        receive: fact('Débit entrant', 'receive'),
        send: fact('Débit sortant', 'send'),
        loss: fact('Pertes QUIC estimées', 'loss'),
        save: fact('Dernier enregistrement', 'save'),
      };

      appendText(panel, 'h2', 'Rejoindre une partie');
      const form = document.createElement('form');
      const field = appendText(form, 'div', '', 'setting');
      const label = appendText(field, 'label', 'Adresse d’invitation');
      const input = document.createElement('input');
      input.id = 'cooperative-join-address';
      input.type = 'text';
      input.autocomplete = 'off';
      input.required = true;
      input.maxLength = 4200;
      if (guestReturn && guestReturn.gameId === game.game_id) input.value = guestReturn.address;
      label.htmlFor = input.id;
      field.append(input);
      const joinError = appendText(field, 'p', '', 'cooperative-error');
      joinError.id = 'cooperative-join-error';
      joinError.setAttribute('role', 'alert');
      input.setAttribute('aria-describedby', joinError.id);
      const guestCodeField = appendText(form, 'div', '', 'setting');
      const guestCodeLabel = appendText(guestCodeField, 'label', 'Code choisi par l’hôte');
      const guestCode = document.createElement('input');
      guestCode.id = 'cooperative-join-code';
      guestCode.type = 'password';
      guestCode.autocomplete = 'off';
      guestCode.setAttribute('aria-describedby', joinError.id);
      guestCodeLabel.htmlFor = guestCode.id;
      guestCodeField.append(guestCode);
      const join = button(form, 'Rejoindre', 'button primary');
      join.type = 'submit';
      panel.append(form);
      const status = appendText(panel, 'p', '');
      status.setAttribute('role', 'status');
      status.id = 'cooperative-status';
      coopPanel = {open, fresh, play, stop, invitationField, code, copy, replaceCode, disconnectGuest, copyStatus, join, status, hostError, joinError,
        guestAddress: input, guestCode,
        serverPanel, timingDiagnostic, facts, hostOptions, scope, address, addressField, publicAddress, internetField, port, portField,
        recoveryNote, recoveryField, validatedCopy, interruptedCopy, recoveryWarning, recoveryConfirmField, recoveryConfirm,
        capacity, campaignHint, inviteChoice, guestSeat, hostCode, inviteLabel, shareHelp};
      if (coopState) coopState = {...coopState, server: null};

      scope.addEventListener('change', showCoopStatus);
      capacity.addEventListener('change', showCoopStatus);
      guestSeat.addEventListener('change', showCoopStatus);
      const chooseRecovery = choice => {
        recoveryChoice = choice;
        if (choice === 'committed') recoveryConfirmed = false;
        showCoopStatus();
      };
      validatedCopy.input.addEventListener('change', () => chooseRecovery('committed'));
      interruptedCopy.input.addEventListener('change', () => chooseRecovery('interrupted'));
      recoveryConfirm.addEventListener('change', () => {
        recoveryConfirmed = recoveryConfirm.checked;
        showCoopStatus();
      });
      const host = (newCampaign = false) => {
        if ((newCampaign ? fresh : open).disabled || open.hidden) return;
        const onNetwork = scope.value !== 'computer';
        const destination = onNetwork ? address.value?.trim() : null;
        if (onNetwork && !destination) {
          coopProblem = {form: 'host', message: 'Indiquez l’adresse IPv4 de ce PC sur le réseau local.'};
          showCoopStatus();
          address.focus();
          return;
        }
        let internet;
        if (scope.value === 'internet') {
          const publicIp = publicAddress.value?.trim();
          const udp = port.value?.trim();
          const validPort = /^\d{1,5}$/.test(udp) && Number(udp) >= 1 && Number(udp) <= 65535;
          if (!publicIp || !validPort) {
            coopProblem = {form: 'host', message: publicIp ? 'Choisissez un port UDP entre 1 et 65535.' : 'Indiquez l’adresse IPv4 publique du routeur.'};
            showCoopStatus();
            (publicIp ? port : publicAddress).focus();
            return;
          }
          internet = {public_address: publicIp, port: Number(udp)};
        }
        const playerCount = Number(capacity.value);
        const code = hostCode.value ?? '';
        const recovery = cooperativeRecovery(playerCount);
        if (recovery && !newCampaign) {
          const command = {kind: 'recover-cooperative', address: destination, recovery, code};
          command.player_count = playerCount;
          if (recoveryChoice === 'interrupted') command.restore = 'interrupted';
          if (internet) command.internet = internet;
          askCooperative(command);
        } else if (internet) {
          askCooperative({kind: 'host-internet-cooperative', address: destination, internet, player_count: playerCount, code, ...(newCampaign && {new_campaign: true})});
        } else if (playerCount > 2 || newCampaign) {
          askCooperative({kind: 'host-cooperative-party', address: destination, player_count: playerCount, code, ...(newCampaign && {new_campaign: true})});
        } else if (onNetwork) {
          askCooperative({kind: 'host-network-cooperative', address: destination, code});
        } else {
          askCooperative({kind: 'host-local-cooperative', code});
        }
      };
      open.addEventListener('click', () => host());
      fresh.addEventListener('click', () => host(true));
      for (const field of [address, publicAddress, port, hostCode]) {
        field.addEventListener('keydown', event => {
          if (event.key === 'Enter' && !cooperativeRecovery(Number(capacity.value))) host();
        });
      }
      copy.addEventListener('click', async () => {
        if (copy.disabled || !code.value) return;
        const value = code.value;
        const custom = !!coopState?.custom_code;
        try {
          await navigator.clipboard.writeText(value);
          if (code.value === value) copyStatus.textContent = custom ? 'Adresse copiée.' : 'Code copié.';
        } catch {
          if (code.value !== value) return;
          code.select();
          copyStatus.textContent = custom ? 'Adresse sélectionnée. Appuyez sur Ctrl+C pour la copier.'
            : 'Code sélectionné. Appuyez sur Ctrl+C pour le copier.';
        }
      });
      stop.addEventListener('click', () => askCooperative({kind: 'stop-local-cooperative'}));
      replaceCode.addEventListener('click', () => askCooperative({
        kind: 'replace-cooperative-invitation', seat: Number(guestSeat.value) + 1,
      }));
      disconnectGuest.addEventListener('click', () => askCooperative({
        kind: 'disconnect-cooperative-guest', seat: Number(guestSeat.value) + 1,
      }));
      play.addEventListener('click', () => askCooperative({kind: 'play-local-cooperative'}));
      form.addEventListener('submit', event => {
        event.preventDefault();
        if (join.disabled) return;
        const invitation = input.value.trim();
        if (!invitation) { input.focus(); return; }
        const command = {kind: 'join-local-cooperative', invitation};
        if (invitation.includes('#') && !invitation.startsWith('forge~')) command.code = guestCode.value ?? '';
        askCooperative(command);
      });
      showCoopStatus();
      if (coopTimer === null) pollCooperative();
    }

    function showCoopStatus() {
      if (!coopPanel) return;
      const {open, fresh, play, stop, invitationField, code, copy, replaceCode, disconnectGuest, copyStatus, join, status, hostError, joinError,
        hostOptions, scope, address, addressField, publicAddress, internetField, port, portField,
        recoveryNote, recoveryField, validatedCopy, interruptedCopy, recoveryWarning, recoveryConfirmField, recoveryConfirm,
        capacity, campaignHint, inviteChoice, guestSeat, hostCode, inviteLabel, shareHelp} = coopPanel;
      const hosted = !!coopState?.hosted;
      const stopping = !!coopState?.stopping;
      if (hosted && Array.from(capacity.options).some(option => Number(option.value) === coopState.player_count)) capacity.value = String(coopState.player_count);
      const playerCount = Number(capacity.value);
      const checkingCampaign = !hosted && (coopState?.player_count ?? 2) !== playerCount;
      const recovery = !hosted ? cooperativeRecovery(playerCount) : null;
      const canRecover = !!recovery;
      if (!canRecover) {
        recoveryPinsShown = null;
        recoveryChoice = 'committed';
        recoveryConfirmed = false;
      } else {
        const pins = `${recovery.committed}:${recovery.interrupted}`;
        if (recoveryPinsShown !== pins) {
          recoveryPinsShown = pins;
          recoveryChoice = 'committed';
          recoveryConfirmed = false;
        }
      }
      const interruptedChosen = canRecover && recoveryChoice === 'interrupted';
      campaignHint.hidden = false;
      recoveryNote.hidden = !canRecover;
      recoveryField.hidden = !canRecover;
      recoveryWarning.hidden = !interruptedChosen;
      recoveryConfirmField.hidden = !interruptedChosen;
      recoveryConfirm.checked = interruptedChosen && recoveryConfirmed;
      if (canRecover) {
        const shortHash = hash => typeof hash === 'string' ? hash.slice(0, 16) : '';
        validatedCopy.input.checked = !interruptedChosen;
        interruptedCopy.input.checked = interruptedChosen;
        validatedCopy.hash.textContent = `Empreinte ${shortHash(recovery.committed)}`;
        interruptedCopy.hash.textContent = `Empreinte ${shortHash(recovery.interrupted)}`;
      }
      const baseDisabled = !coopState || coopBusy || checkingCampaign;
      const openLabel = canRecover
        ? (interruptedChosen ? 'Restaurer la copie interrompue' : 'Reprendre la sauvegarde')
        : 'Héberger';
      if (open.textContent !== openLabel) open.textContent = openLabel;
      if (canRecover) open.setAttribute('aria-describedby', recoveryNote.id);
      else open.removeAttribute('aria-describedby');
      open.hidden = hosted;
      open.disabled = baseDisabled || (interruptedChosen && !recoveryConfirmed);
      fresh.hidden = hosted;
      fresh.disabled = baseDisabled;
      fresh.setAttribute('aria-describedby', campaignHint.id);
      hostOptions.hidden = hosted;
      addressField.hidden = scope.value === 'computer';
      internetField.hidden = portField.hidden = scope.value !== 'internet';
      scope.disabled = address.disabled = publicAddress.disabled = port.disabled = hostCode.disabled = !coopState || coopBusy;
      capacity.disabled = !coopState || coopBusy;
      play.hidden = !hosted;
      play.disabled = stopping || coopBusy || trackedLaunch !== null;
      stop.hidden = !hosted;
      stop.disabled = stopping || coopBusy;
      join.disabled = coopBusy || trackedLaunch !== null;
      const canReplace = !!coopState?.can_replace_invitation;
      const custom = !!coopState?.custom_code;
      inviteLabel.textContent = custom ? 'Adresse à transmettre' : 'Code à transmettre';
      copy.textContent = custom ? 'Copier l’adresse' : 'Copier le code';
      replaceCode.textContent = custom ? 'Renouveler l’adresse' : 'Remplacer le code';
      shareHelp.hidden = !custom;
      const invitations = coopState?.guest_invitations ??
        (coopState?.invitation || canReplace ? [coopState.invitation || ''] : []);
      invitationField.hidden = !invitations.length;
      inviteChoice.hidden = invitations.length < 2;
      guestSeat.disabled = coopBusy || invitationField.hidden;
      replaceCode.hidden = !canReplace;
      replaceCode.disabled = coopBusy || stopping;
      if (guestSeat.children.length !== invitations.length) {
        guestSeat.replaceChildren();
        invitations.forEach((_, index) => {
          appendText(guestSeat, 'option', `Invité ${index + 1}`).value = String(index);
        });
        guestSeat.value = '0';
      }
      const invitation = invitations[Number(guestSeat.value)] || '';
      disconnectGuest.hidden = !coopState?.can_disconnect_guest;
      const selectedOnline = coopState?.server?.simulation?.online?.[Number(guestSeat.value) + 1] === true;
      disconnectGuest.disabled = coopBusy || stopping || !selectedOnline;
      copy.disabled = coopBusy || !invitation;
      code.placeholder = canReplace && !invitation ? (custom ? 'Adresse expirée' : 'Code expiré') : '';
      if (code.value !== invitation) {
        code.value = invitation;
        copyStatus.textContent = '';
      }
      const gameStatus = trackedLaunch !== null ? 'Lancement demandé.' : '';
      const serverStatus = checkingCampaign ? 'Vérification de la campagne…'
        : coopState?.message || (coopState ? '' : 'Vérification de la partie…');
      const message = coopBusy ? 'Action en cours…' : [serverStatus, gameStatus].filter(Boolean).join(' ');
      if (status.textContent !== message) status.textContent = message;
      const hostMessage = coopProblem?.form === 'host' ? coopProblem.message : '';
      const joinMessage = coopProblem?.form === 'join' ? coopProblem.message : '';
      if (hostError.textContent !== hostMessage) hostError.textContent = hostMessage;
      if (joinError.textContent !== joinMessage) joinError.textContent = joinMessage;
      showCooperativeServer(hosted);
    }

    function showCooperativeServer(hosted) {
      const {serverPanel, timingDiagnostic, facts} = coopPanel;
      serverPanel.hidden = !hosted;
      const diagnostics = status => {
        const stamp = value => Number.isSafeInteger(value) && value >= 0 ? String(value) : null;
        const simulated = status?.simulation ? stamp(status.simulation_sampled_at_ms) : null;
        const resources = status?.resources;
        const interval = Number.isFinite(resources?.cpu_percent_one_core) ? resources?.cpu_interval : null;
        const values = {
          simulationSampledAtMs: simulated,
          cpuIntervalStartMs: interval ? stamp(interval.start_ms) : null,
          cpuIntervalEndMs: interval ? stamp(interval.end_ms) : null,
        };
        for (const [key, value] of Object.entries(values)) {
          if (value === null) delete serverPanel.dataset[key];
          else serverPanel.dataset[key] = value;
        }
        const text = [
          values.simulationSampledAtMs !== null && `simulation_sampled_at_ms=${values.simulationSampledAtMs}`,
          values.cpuIntervalStartMs !== null && `cpu_interval_start_ms=${values.cpuIntervalStartMs}`,
          values.cpuIntervalEndMs !== null && `cpu_interval_end_ms=${values.cpuIntervalEndMs}`,
        ].filter(Boolean).join(';');
        const expose = status?.timing_diagnostics === true && Boolean(text);
        timingDiagnostic.hidden = !expose;
        timingDiagnostic.textContent = expose ? text : '';
        if (expose) serverPanel.setAttribute('aria-description', text);
        else serverPanel.removeAttribute('aria-description');
      };
      if (!hosted) {
        diagnostics(null);
        return;
      }

      const {simulation, resources} = coopState?.server || {};
      const network = simulation?.network;
      const unavailable = 'Indisponible';
      const numeric = value => Number.isFinite(value) && value >= 0;
      const format = new Intl.NumberFormat('fr-FR', {maximumFractionDigits: 1});
      const quantity = (value, unit) => numeric(value) ? `${format.format(value)} ${unit}` : unavailable;
      const scaled = (value, scale, unit) => numeric(value) ? quantity(value / scale, unit) : unavailable;
      const duration = seconds => {
        if (!numeric(seconds)) return unavailable;
        const minutes = Math.floor(seconds / 60);
        return minutes ? `${minutes} min ${seconds % 60} s` : `${seconds} s`;
      };
      const players = Array.isArray(simulation?.online)
        ? `${simulation.online.filter(online => online === true).length} / ${simulation.online.length}`
        : unavailable;
      const percentiles = numeric(simulation?.step_p95_us) && numeric(simulation?.step_p99_us)
        ? `${format.format(simulation.step_p95_us / 1000)} / ${format.format(simulation.step_p99_us / 1000)} ms`
        : unavailable;
      const save = simulation?.saving ? 'En cours…' : numeric(simulation?.last_save_ago_seconds)
        ? `Il y a ${duration(simulation.last_save_ago_seconds)}`
        : simulation ? 'Aucun depuis l’ouverture' : unavailable;
      const values = {
        players,
        uptime: duration(simulation?.uptime_seconds),
        cpu: quantity(resources?.cpu_percent_one_core, '% d’un cœur logique'),
        memory: scaled(resources?.resident_bytes, 1e6, 'Mo'),
        disk: scaled(resources?.campaign_free_bytes, 1e9, 'Go'),
        ticks: quantity(simulation?.ticks_per_second, 'pas/s'),
        step: percentiles,
        deadlines: numeric(simulation?.missed_deadlines) ? format.format(simulation.missed_deadlines) : unavailable,
        rtt: scaled(network?.worst_rtt_us, 1000, 'ms'),
        receive: scaled(network?.receive_bits_per_second, 1000, 'kbit/s'),
        send: scaled(network?.send_bits_per_second, 1000, 'kbit/s'),
        loss: quantity(network?.loss_percent, '%'),
        save,
      };
      for (const [key, label] of Object.entries(values)) {
        if (facts[key].textContent !== label) facts[key].textContent = label;
      }
      diagnostics(coopState?.server);
    }

    async function pollCooperative() {
      coopTimer = null;
      if (!coopPanel) return;
      if (!coopBusy) {
        try {
          const playerCount = Number(coopPanel.capacity.value);
          const response = await invoke('execute_launcher_command', {command: {kind: 'cooperative-status', player_count: playerCount}});
          if (response.kind !== 'cooperative-status') throw new Error(response.reason || 'État de la partie indisponible.');
          if (!coopBusy) coopState = response;
        } catch (error) {
          if (!coopBusy) {
            coopProblem ??= {form: 'host', message: cooperativeFailureMessage(error, 'host')};
            if (coopState) coopState = {...coopState, server: null};
          }
        }
        showCoopStatus();
      }
      if (coopPanel && coopTimer === null) coopTimer = setTimeout(pollCooperative, 1000);
    }

    function canFocusCooperative() {
      return location.hash === '#multijoueur' && !closing && !exitDialog.open &&
        !coopBusy && trackedLaunch === null && document.hasFocus();
    }

    // The document store and the runtime report internal diagnostics. Keep the
    // one known English lock, and replace the runtime's `Error:` line with a
    // cause-neutral recovery path. A typed native cause is still required to
    // name the port, the address or the network without guessing.
    const campaignLockedReason = 'document is open for editing in another session';
    const campaignLockedMessage =
      'Cette campagne est déjà ouverte dans une autre session. Fermez l’autre partie ou attendez qu’elle ait fini de s’ouvrir, puis réessayez.';
    const cooperativeFailureMessages = {
      join: 'La partie n’a pas pu être rejointe. Vérifiez l’adresse d’invitation et la connexion réseau, puis réessayez.',
      internet: 'La partie n’a pas pu s’ouvrir. Vérifiez l’adresse de ce PC et la connexion réseau, puis réessayez avec un autre port UDP.',
      lan: 'La partie n’a pas pu s’ouvrir. Vérifiez l’adresse de ce PC et la connexion au réseau local, puis réessayez.',
      host: 'La partie n’a pas pu s’ouvrir. Vérifiez la version du jeu installé, puis rouvrez le lanceur et réessayez.',
    };
    function cooperativeFailureMessage(error, context, command = {}) {
      const message = errorMessage(error).trim();
      if (message === campaignLockedReason || message === `Error: "${campaignLockedReason}"`) {
        return campaignLockedMessage;
      }
      const repeatsCredential = [command.code, command.invitation]
        .some(value => typeof value === 'string' && value.length > 0 && message.includes(value));
      return message.startsWith('Error:') || repeatsCredential
        ? cooperativeFailureMessages[context] ?? cooperativeFailureMessages.host
        : message;
    }

    async function askCooperative(command) {
      if (coopBusy || !coopPanel) return;
      const panel = coopPanel;
      const origin = document.activeElement;
      const joining = command.kind === 'join-local-cooperative';
      const hosting = !coopState?.hosted && (command.kind.startsWith('host-') || command.kind === 'recover-cooperative');
      const failureContext = joining ? 'join'
        : command.internet ? 'internet'
          : command.address ? 'lan' : 'host';
      const fromForm = joining ? [panel.join, panel.guestAddress, panel.guestCode].includes(origin)
        : hosting && [panel.open, panel.fresh, panel.address, panel.publicAddress, panel.port, panel.hostCode].includes(origin);
      const sameGuest = () => joining && panel.guestAddress.value.trim() === command.invitation &&
        (command.code === undefined || (panel.guestCode.value ?? '') === command.code);
      let focusTarget = null;
      coopBusy = true;
      coopProblem = null;
      showCoopStatus();
      // Disabling the submitter can move focus to the body before the native reply.
      const waitingFocus = document.activeElement;
      const stillHere = () => fromForm && panel === coopPanel && document.activeElement === waitingFocus &&
        (waitingFocus === origin || waitingFocus === document.body);
      try {
        const response = await invoke('execute_launcher_command', {command});
        if (response.kind === 'cooperative-status') {
          coopState = response;
          if (hosting && response.hosted && !response.stopping) focusTarget = panel.play;
        } else if (response.kind === 'launch-started' && Number.isSafeInteger(response.launch_id) && response.launch_id > 0) {
          trackedLaunch = response.launch_id;
          if (sameGuest()) {
            // A short address is the invitation to keep for a retry; a pasted
            // full code carries the admission key and the chosen code is a
            // secret, so neither stays on screen.
            const retry = command.code === undefined ? '' : command.invitation;
            panel.guestCode.value = '';
            if (!retry) panel.guestAddress.value = '';
            guestReturn = stillHere() && !exitDialog.open && !closing
              ? {gameId: game?.game_id ?? null, launchId: trackedLaunch, address: retry}
              : null;
          }
          setLaunchStatus('Consultez l’état de la connexion dans le jeu.');
          scheduleLaunchObservation(trackedLaunch);
        } else {
          throw new Error(response.reason || 'La demande n’a pas abouti.');
        }
      } catch (error) {
        guestReturn = null;
        coopProblem = {form: joining ? 'join' : 'host', message: cooperativeFailureMessage(error, failureContext, command)};
        if (sameGuest()) {
          focusTarget = command.code === undefined ? panel.guestAddress : panel.guestCode;
        }
      } finally {
        coopBusy = false;
        showCoopStatus();
        if (focusTarget && stillHere() && canFocusCooperative() &&
            focusTarget.isConnected && !focusTarget.hidden && !focusTarget.disabled) {
          focusTarget.focus();
        }
      }
    }

    function renderLegacySave(panel) {
      if (!legacyInstallationFound) return;
      const choices = game.modules.flatMap(module => module.zones
        .filter(zone => zone.resume.status === 'absent' && zone.pending_resume === false)
        .map(zone => ({selection: zone.selection, label: `${module.name} — ${zone.name}`})));
      if (!choices.length) return;
      appendText(panel, 'h2', 'Ancienne sauvegarde');
      const field = appendText(panel, 'div', '', 'setting');
      const label = appendText(field, 'label', tr('launcher.map', 'Carte'));
      const select = document.createElement('select');
      select.id = 'legacy-save-zone';
      label.htmlFor = select.id;
      for (const [index, choice] of choices.entries()) {
        appendText(select, 'option', choice.label).value = String(index);
      }
      field.append(select);
      const review = button(panel, 'Rechercher une sauvegarde', 'button');
      const apply = button(panel, 'Importer la sauvegarde', 'button');
      const status = appendText(panel, 'p', '');
      status.setAttribute('role', 'status');
      let reviewed = null;
      const blocked = () => legacyBusy || rollbackBusy || uninstallBusy || launching || trackedLaunch !== null;
      function update() {
        review.disabled = blocked();
        select.disabled = blocked();
        apply.hidden = !reviewed;
        apply.disabled = blocked() || !reviewed;
      }
      select.addEventListener('change', () => {
        reviewed = null;
        status.textContent = '';
        update();
      });
      review.addEventListener('click', async () => {
        if (blocked()) return;
        const {selection} = choices[select.selectedIndex];
        reviewed = null;
        legacyBusy = true;
        status.textContent = 'Recherche de la sauvegarde…';
        update();
        try {
          const result = await invoke('execute_launcher_command', {command: {kind: 'review-legacy-save', selection}});
          if (result.kind !== 'legacy-save-reviewed') throw new Error(result.reason || 'Sauvegarde indisponible.');
          reviewed = {selection, saved_hash: result.saved_hash};
          status.textContent = 'Sauvegarde compatible trouvée. Vous pouvez l’importer dans ce jeu.';
        } catch (error) {
          status.textContent = error.message || String(error);
        } finally {
          legacyBusy = false;
          if (panel.isConnected) {
            update();
            (reviewed ? apply : review).focus({preventScroll: true});
          } else render();
        }
      });
      apply.addEventListener('click', async () => {
        if (blocked() || !reviewed) return;
        legacyBusy = true;
        status.textContent = 'Importation de la sauvegarde…';
        update();
        try {
          const result = await invoke('execute_launcher_command', {command: {kind: 'import-legacy-save', resume: reviewed}});
          if (result.kind !== 'legacy-save-imported') throw new Error(result.reason || 'Importation impossible.');
          legacyBusy = false;
          setLaunchStatus('Sauvegarde importée. Ouvrez Jouer et choisissez Reprendre cette carte.');
          await refresh();
          const notice = document.getElementById('standalone-launch-status');
          if (notice) { notice.tabIndex = -1; notice.focus({preventScroll: true}); }
        } catch (error) {
          reviewed = null;
          status.textContent = error.message || String(error);
        } finally {
          const failed = legacyBusy;
          legacyBusy = false;
          if (panel.isConnected) {
            update();
            if (failed) review.focus({preventScroll: true});
          } else if (failed) render();
        }
      });
      update();
    }

    function renderRollback(panel) {
      appendText(panel, 'h2', 'Version du jeu');
      if (rollbackStage === 'confirm') {
        appendText(panel, 'p', 'Restaurer la version précédente ? Vos sauvegardes seront conservées.');
        const cancel = button(panel, 'Annuler', 'button');
        cancel.disabled = rollbackBusy;
        cancel.addEventListener('click', () => {
          rollbackStage = 'idle'; rollbackError = ''; render();
          document.getElementById('restore-previous')?.focus({preventScroll: true});
        });
        if (!rollbackBusy) queueMicrotask(() => { if (cancel.isConnected) cancel.focus({preventScroll: true}); });
        const confirm = button(panel, 'Restaurer', 'button primary');
        confirm.disabled = rollbackBusy || uninstallBusy || launching || trackedLaunch !== null;
        confirm.addEventListener('click', applyRollback);
      } else {
        const prepare = button(panel, 'Restaurer la version précédente', 'button');
        prepare.id = 'restore-previous';
        prepare.disabled = rollbackBusy || uninstallBusy || launching || trackedLaunch !== null;
        prepare.addEventListener('click', prepareRollback);
      }
      if (rollbackBusy || rollbackMessage) {
        const status = appendText(panel, 'p', rollbackBusy ? 'Vérification en cours…' : rollbackMessage);
        status.setAttribute('role', 'status');
      }
      if (rollbackError) {
        const error = appendText(panel, 'p', rollbackError);
        error.setAttribute('role', 'alert');
        error.tabIndex = -1;
        queueMicrotask(() => { if (error.isConnected) error.focus({preventScroll: true}); });
      }
    }

    async function prepareRollback() {
      if (rollbackBusy || uninstallBusy || legacyBusy || launching || trackedLaunch !== null) return;
      uninstallStage = 'idle'; uninstallError = '';
      rollbackBusy = true; rollbackMessage = ''; rollbackError = ''; render();
      try {
        const response = await invoke('execute_launcher_command', {command: {kind: 'prepare-rollback'}});
        if (response.kind !== 'rollback-prepared') throw new Error(response.reason || 'Vérification impossible.');
        if (response.available) rollbackStage = 'confirm';
        else rollbackMessage = 'Aucune version précédente disponible.';
      } catch (error) {
        rollbackStage = 'idle'; rollbackError = `Restauration impossible : ${String(error)}`;
      } finally {
        rollbackBusy = false; render();
      }
    }

    async function applyRollback() {
      if (rollbackBusy || uninstallBusy || legacyBusy || launching || trackedLaunch !== null || rollbackStage !== 'confirm') return;
      rollbackBusy = true; rollbackError = ''; render();
      try {
        const response = await invoke('execute_launcher_command', {command: {kind: 'apply-rollback'}});
        if (response.kind !== 'rollback-completed') throw new Error(response.reason || 'Restauration impossible.');
        restartNeeded = true;
      } catch (error) {
        rollbackStage = 'idle'; rollbackError = `Restauration impossible : ${String(error)}. Vérifiez à nouveau la version précédente.`;
      } finally {
        rollbackBusy = false; render();
      }
    }

    function renderUninstall(panel) {
      appendText(panel, 'h2', 'Désinstaller le jeu');
      if (uninstallStage === 'confirm') {
        appendText(panel, 'p', 'Retirer les fichiers du jeu ? Vos sauvegardes seront conservées.');
        const cancel = button(panel, 'Annuler', 'button');
        cancel.disabled = uninstallBusy;
        cancel.addEventListener('click', () => {
          uninstallStage = 'idle'; uninstallError = ''; render();
          document.getElementById('uninstall-game')?.focus({preventScroll: true});
        });
        if (!uninstallBusy) queueMicrotask(() => { if (cancel.isConnected) cancel.focus({preventScroll: true}); });
        const confirm = button(panel, 'Ouvrir la désinstallation', 'button primary');
        confirm.disabled = uninstallBusy || launching || trackedLaunch !== null;
        confirm.addEventListener('click', startUninstall);
      } else {
        const prepare = button(panel, 'Désinstaller', 'button');
        prepare.id = 'uninstall-game';
        prepare.disabled = uninstallBusy || rollbackBusy || launching || trackedLaunch !== null;
        prepare.addEventListener('click', () => { rollbackStage = 'idle'; rollbackError = ''; uninstallStage = 'confirm'; uninstallError = ''; render(); });
      }
      if (uninstallBusy) {
        const status = appendText(panel, 'p', 'Ouverture de la désinstallation…');
        status.setAttribute('role', 'status');
      }
      if (uninstallError) {
        const alert = appendText(panel, 'p', uninstallError);
        alert.setAttribute('role', 'alert');
      }
    }

    async function startUninstall() {
      if (uninstallBusy || rollbackBusy || legacyBusy || launching || trackedLaunch !== null || uninstallStage !== 'confirm') return;
      uninstallBusy = true; uninstallError = ''; render();
      try {
        const response = await invoke('execute_launcher_command', {command: {kind: 'start-uninstall'}});
        if (response.kind !== 'uninstall-helper-started') throw new Error(response.reason || 'Ouverture impossible.');
        handoffPath = response.path;
        render();
        const closed = await invoke('execute_launcher_command', {command: {kind: 'window', action: 'close'}});
        if (closed.kind !== 'window-action-accepted') throw new Error(closed.reason || 'Fermez cette fenêtre avant de continuer.');
      } catch (error) {
        uninstallError = `Désinstallation impossible : ${String(error)}`;
      } finally {
        uninstallBusy = false; render();
      }
    }

    function refreshOnDemand() {
      if (legacyBusy) return;
      if (!launching && trackedLaunch === null) setLaunchStatus('Prêt à jouer.');
      return refresh();
    }

    async function refresh(guestGameId = null) {
      const request = ++generation;
      game = null;
      problem = '';
      loading = true;
      render();
      try {
        const response = await invoke('execute_launcher_command', { command: { kind: 'game-view' } });
        if (request !== generation) return;
        if (response.kind !== 'game-view' || !response.runtime_connected) {
          throw new Error(response.reason || 'La vérification du jeu a échoué.');
        }
        game = response.game;
        document.documentElement.lang = game.language?.toLowerCase().split('-')[0] === 'en' ? 'en' : 'fr';
        if (guestReturn && guestReturn.gameId !== game.game_id) guestReturn = null;
        legacyInstallationFound = response.legacy_installation_found === true;
        brand.textContent = game.title;
        if (typeof game.presentation?.icon === 'string' && /^data:image\/(png|jpeg);base64,[A-Za-z0-9+/=]+$/.test(game.presentation.icon)) {
          const icon = document.createElement('img');
          icon.src = game.presentation.icon;
          icon.alt = '';
          icon.className = 'game-presentation-brand-icon';
          brand.prepend(icon);
        }
        brand.setAttribute('aria-label', `${game.title} — Accueil`);
        footer.textContent = game.title;
      } catch (error) {
        if (request !== generation) return;
        problem = String(error);
      } finally {
        if (request === generation) {
          loading = false;
          render();
          if (guestGameId && game?.game_id === guestGameId && coopPanel && canFocusCooperative() &&
              document.activeElement === document.body && coopPanel.guestAddress.isConnected) {
            coopPanel.guestAddress.focus();
          }
        }
      }
    }

    main.addEventListener('click', async event => {
      const exitLink = event.target.closest('a');
      if (exitLink?.id === 'launcher-quit') {
        event.preventDefault?.();
        requestExit(exitLink);
        return;
      }
      const target = event.target.closest('button');
      if (!target || !selections.has(target) || target.disabled || launching || rollbackBusy || uninstallBusy || legacyBusy) return;
      const choice = selections.get(target);
      const zone = zoneFor(choice);
      if (!zone) return;
      launching = true;
      main.setAttribute('aria-busy', 'true');
      for (const control of main.querySelectorAll('button')) control.disabled = true;
      setLaunchStatus('Ouverture du jeu…');
      try {
        const command = choice?.resume
          ? {kind: 'request-resume', resume: {selection: zone.selection, saved_hash: zone.resume.saved_hash}}
          : choice?.module
            ? {kind: 'request-module-launch', selection: zone.selection}
            : {kind: 'request-entry-launch', selection: zone.selection};
        const response = await invoke('execute_launcher_command', {command});
        if (response.kind !== 'launch-started') throw new Error(response.reason || 'Le jeu n’a pas pu démarrer.');
        if (!Number.isSafeInteger(response.launch_id) || response.launch_id <= 0) {
          setLaunchStatus('Lancement demandé, mais son suivi est indisponible. Actualisez avant de réessayer.');
          return;
        }
        trackedLaunch = response.launch_id;
        setLaunchStatus('Lancement demandé. Vous pouvez revenir ici après avoir fermé le jeu.');
        scheduleLaunchObservation(trackedLaunch);
      } catch (error) {
        zone.pending_resume = null;
        setLaunchStatus(tr('launcher.launch_error', 'Le jeu n’a pas pu démarrer : {detail}. Actualisez avant de réessayer.').replace('{detail}', () => String(error)));
      } finally {
        launching = false;
        main.removeAttribute('aria-busy');
        updateControls();
      }
    });
    window.addEventListener('hashchange', () => {
      if (installing) return;
      render();
      main.focus({preventScroll: true});
    });

    async function detectInstaller() {
      installing = true;
      document.querySelectorAll('.main-nav a').forEach(link => { link.hidden = true; });
      main.replaceChildren();
      const panel = appendText(main, 'section', '', 'utility');
      appendText(panel, 'h1', 'Votre jeu');
      const progress = appendText(panel, 'p', 'Vérification des fichiers du jeu…');
      progress.setAttribute('role', 'status');
      try {
        const response = await invoke('execute_launcher_command', {command: {kind: 'installer-status'}});
        if (response.kind === 'not-installer') {
          installing = false;
          document.querySelectorAll('.main-nav a').forEach(link => { link.hidden = false; });
          await refresh();
          return;
        }
        if (['uninstall-helper-ready', 'uninstall-completed', 'uninstall-needs-attention'].includes(response.kind)) {
          showUninstaller(response);
          return;
        }
        if (response.kind !== 'installer-ready') throw new Error(response.reason || 'Les fichiers du jeu sont indisponibles.');
        showInstaller(response);
      } catch (error) {
        main.replaceChildren();
        const failed = appendText(main, 'section', '', 'utility');
        const heading = appendText(failed, 'h1', 'Installation indisponible');
        heading.tabIndex = -1;
        const message = appendText(failed, 'p', `Impossible de vérifier les fichiers du jeu : ${String(error)}`);
        message.setAttribute('role', 'alert');
        button(failed, 'Réessayer', 'button primary').addEventListener('click', detectInstaller);
        heading.focus({preventScroll: true});
      }
    }

    function showUninstaller(initial) {
      let view = initial;
      let busy = false;
      let error = '';
      function renderUninstaller() {
        main.replaceChildren();
        const panel = appendText(main, 'section', '', 'utility');
        const done = view.kind === 'uninstall-completed';
        const attention = view.kind === 'uninstall-needs-attention';
        const heading = appendText(panel, 'h1', attention ? 'Vérification nécessaire' : done ? 'Jeu désinstallé' : `Désinstaller ${view.title}`);
        heading.tabIndex = -1;
        const description = appendText(panel, 'p', attention ? view.reason : done
          ? 'Vos sauvegardes sont conservées. Le nettoyage du programme temporaire sera demandé à la fermeture.'
          : 'Fermez les autres fenêtres du jeu. Vos sauvegardes seront conservées.');
        if (attention) description.setAttribute('role', 'alert');
        if (done && (view.preserved_files || view.preserved_packages)) {
          appendText(panel, 'p', 'Certains fichiers ont été conservés dans le dossier du jeu.');
        }
        if (done && view.counts_partial) {
          appendText(panel, 'p', 'Après l’interruption, le bilan des fichiers est partiel.');
        }
        appendText(panel, 'p', done || attention ? 'Programme temporaire :' : 'En cas d’interruption, rouvrez ce programme :');
        appendText(panel, 'p', view.path);
        const action = button(panel, done || attention ? 'Fermer' : 'Désinstaller', 'button primary');
        action.disabled = busy;
        action.addEventListener('click', attention ? closeUninstaller : done ? finishUninstaller : applyUninstall);
        if (busy) {
          const status = appendText(panel, 'p', done ? 'Fermeture…' : 'Désinstallation en cours…');
          status.setAttribute('role', 'status');
        }
        if (error) {
          const alert = appendText(panel, 'p', error);
          alert.setAttribute('role', 'alert');
          alert.tabIndex = -1;
          queueMicrotask(() => { if (alert.isConnected) alert.focus({preventScroll: true}); });
        } else if (!busy) {
          queueMicrotask(() => { if (heading.isConnected) heading.focus({preventScroll: true}); });
        }
      }
      async function applyUninstall() {
        if (busy) return;
        busy = true; error = ''; renderUninstaller();
        try {
          const response = await invoke('execute_launcher_command', {command: {kind: 'apply-uninstall'}});
          if (!['uninstall-completed', 'uninstall-needs-attention'].includes(response.kind)) throw new Error(response.reason || 'Désinstallation impossible.');
          view = response;
        } catch (reason) {
          error = `Impossible de poursuivre : ${String(reason)}. Conservez ce programme pour réessayer après vérification.`;
        } finally { busy = false; renderUninstaller(); }
      }
      async function finishUninstaller() {
        if (busy) return;
        busy = true; error = ''; renderUninstaller();
        try {
          const response = await invoke('execute_launcher_command', {command: {kind: 'cleanup-uninstall-helper'}});
          if (response.kind !== 'uninstall-cleanup-requested') throw new Error(response.reason || 'Nettoyage impossible.');
          const closed = await invoke('execute_launcher_command', {command: {kind: 'window', action: 'close'}});
          if (closed.kind !== 'window-action-accepted') throw new Error(closed.reason || 'Fermez cette fenêtre.');
        } catch (reason) {
          error = `Fermeture ou nettoyage temporaire impossible : ${String(reason)}. Le programme indiqué est conservé.`;
        } finally { busy = false; renderUninstaller(); }
      }
      async function closeUninstaller() {
        if (busy) return;
        busy = true; error = ''; renderUninstaller();
        try {
          const closed = await invoke('execute_launcher_command', {command: {kind: 'window', action: 'close'}});
          if (closed.kind !== 'window-action-accepted') throw new Error(closed.reason || 'Fermez cette fenêtre.');
        } catch (reason) { error = `Fermeture impossible : ${String(reason)}`; }
        finally { busy = false; renderUninstaller(); }
      }
      renderUninstaller();
    }

    function showInstaller(view) {
      let destination = view.destination;
      let stage = 'choose';
      let update = false;
      let busy = false;
      let busyMessage = '';
      let error = '';
      let launched = false;
      let alreadyInstalled = false;
      let playerEntry = null;
      let entryError = '';
      let needsRevalidation = false;
      brand.textContent = view.title;
      footer.textContent = view.title;
      document.title = `Installer ${view.title}`;

      async function run(command, expected, next) {
        if (busy) return;
        busy = true;
        busyMessage = command.kind === 'apply-install' ? 'Installation en cours…'
          : command.kind === 'launch-installed' ? 'Ouverture en cours…' : 'Vérification en cours…';
        error = '';
        renderInstaller();
        try {
          const response = await invoke('execute_launcher_command', {command});
          if (response.kind !== expected) throw new Error(response.reason || 'L’opération n’a pas abouti.');
          next(response);
        } catch (failure) {
          error = errorMessage(failure);
          if (command.kind === 'apply-install') stage = 'choose';
          if (['launch-installed', 'ensure-player-entry'].includes(command.kind)) needsRevalidation = true;
        } finally {
          busy = false;
          renderInstaller(true);
        }
      }

      function renderInstaller(focusHeading = false) {
        main.replaceChildren();
        const panel = appendText(main, 'section', '', 'utility');
        const heading = appendText(panel, 'h1', `Installer ${view.title}`);
        heading.tabIndex = -1;
        if (stage === 'choose') {
          appendText(panel, 'p', 'Choisissez où installer le jeu. Vos sauvegardes sont conservées séparément.');
          const form = document.createElement('form');
          const field = document.createElement('div');
          field.className = 'setting';
          const label = appendText(field, 'label', 'Dossier d’installation');
          label.htmlFor = 'install-destination';
          const input = document.createElement('input');
          input.id = 'install-destination';
          input.type = 'text';
          input.name = 'installation-directory';
          input.autocomplete = 'off';
          input.spellcheck = false;
          input.value = destination;
          input.readOnly = true;
          input.disabled = busy;
          const locationRow = appendText(field, 'div', '', 'install-location');
          locationRow.append(input);
          if (view.browse_supported) {
            const browse = button(locationRow, 'Parcourir…', 'button');
            browse.disabled = busy;
            browse.addEventListener('click', async () => {
              await run({kind: 'browse-install-folder', destination: input.value}, 'install-folder-selected', response => {
                if (response.destination !== null) destination = response.destination;
              });
              document.getElementById('install-destination')?.focus();
            });
          }
          form.append(field);
          const submit = appendText(form, 'button', 'Vérifier', 'button primary');
          submit.type = 'submit';
          submit.disabled = busy;
          form.addEventListener('submit', event => {
            event.preventDefault();
            destination = input.value;
            run({kind: 'prepare-install', destination}, 'install-prepared', response => {
              destination = response.destination;
              update = response.update;
              alreadyInstalled = response.already_installed === true;
              playerEntry = response.entry || null;
              entryError = response.entry_error || '';
              needsRevalidation = false;
              stage = alreadyInstalled ? 'complete' : 'confirm';
            });
          });
          panel.append(form);
        } else if (stage === 'confirm') {
          appendText(panel, 'p', update ? 'Une installation de ce jeu existe déjà. Elle sera mise à jour.' : 'Le jeu sera installé dans ce dossier :');
          appendText(panel, 'p', destination, 'notice');
          const confirm = button(panel, update ? 'Mettre à jour' : 'Installer', 'button primary');
          confirm.disabled = busy;
          confirm.addEventListener('click', () => run({kind: 'apply-install'}, 'install-completed', response => {
            playerEntry = response.entry || null;
            entryError = response.entry_error || '';
            needsRevalidation = false;
            stage = 'complete';
          }));
          const change = button(panel, 'Modifier le dossier', 'button');
          change.disabled = busy;
          change.addEventListener('click', () => { stage = 'choose'; renderInstaller(true); });
        } else {
          appendText(panel, 'p', alreadyInstalled ? 'Ce jeu est déjà installé.' : 'Installation terminée.');
          appendText(panel, 'p', destination, 'notice');
          if (playerEntry) {
            appendText(panel, 'p', 'Pour rouvrir le jeu plus tard, ouvrez ce fichier :');
            appendText(panel, 'p', playerEntry, 'notice');
          } else {
            const notice = appendText(panel, 'p', 'Le jeu est installé, mais son lanceur doit être créé ou réparé.');
            notice.setAttribute('role', entryError ? 'alert' : 'status');
            if (entryError) appendText(panel, 'p', entryError);
            const repair = button(panel, 'Créer ou réparer le lanceur', 'button');
            repair.disabled = busy || launched || needsRevalidation;
            repair.addEventListener('click', () => run({kind: 'ensure-player-entry'}, 'player-entry-ready', response => {
              playerEntry = response.path;
              entryError = '';
            }));
          }
          const open = button(panel, 'Ouvrir le jeu', 'button primary');
          open.disabled = busy || launched || needsRevalidation;
          open.addEventListener('click', () => run({kind: 'launch-installed'}, 'installed-launcher-started', () => { launched = true; }));
          if (needsRevalidation) {
            const verify = button(panel, 'Vérifier l’installation', 'button');
            verify.disabled = busy;
            verify.addEventListener('click', () => run({kind: 'reverify-installed'}, 'install-revalidated', response => {
              playerEntry = response.entry || null;
              entryError = response.entry_error || '';
              needsRevalidation = false;
            }));
          }
          if (alreadyInstalled || needsRevalidation) {
            const change = button(panel, 'Choisir un autre dossier', 'button');
            change.disabled = busy || launched;
            change.addEventListener('click', () => {
              stage = 'choose';
              error = '';
              renderInstaller(true);
            });
          }
          if (launched) {
            const status = appendText(panel, 'p', 'Ouverture demandée.');
            status.setAttribute('role', 'status');
          }
        }
        if (busy) {
          const status = appendText(panel, 'p', busyMessage);
          status.setAttribute('role', 'status');
        }
        if (error) {
          const alert = appendText(panel, 'p', `L’opération a échoué : ${error}`);
          alert.setAttribute('role', 'alert');
          if (stage === 'choose') button(panel, 'Revérifier les fichiers', 'button').addEventListener('click', detectInstaller);
        }
        if (focusHeading) heading.focus({preventScroll: true});
      }
      renderInstaller();
    }
    detectInstaller();
  }

})();
