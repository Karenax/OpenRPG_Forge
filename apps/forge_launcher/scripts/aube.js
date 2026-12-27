/* Aube-specific installed adventures; the desktop shell remains shared. */
(() => {
  'use strict';
  const bridge = window.ForgeDesktop;
  if (!bridge) return;
  const {invoke, main, statusText, appendText, readGameStatus, canLaunchZone, resumeDescription} = bridge;
  const readyLaunchButtons = new WeakSet();
  const moduleChoices = new WeakMap();
  let launching = false;

  function updateLaunchButtons() {
    for (const button of main.querySelectorAll('#launch-tidewater, .launch-module')) {
      const choice = moduleChoices.get(button);
      const zone = choice?.module.zones[choice.select.selectedIndex];
      button.disabled = launching || (choice
        ? !canLaunchZone(zone, zone?.resume.status === 'ready')
        : !readyLaunchButtons.has(button));
    }
  }

  function reportLaunch(status, message) {
    if (status?.isConnected) status.textContent = message;
    statusText.textContent = message;
  }

  function finishLaunch() {
    launching = false;
    updateLaunchButtons();
  }

  async function followLaunch(launchId, status, refreshModule) {
    try {
      const current = await readGameStatus(launchId);
      if (current.state === 'running') {
        setTimeout(() => followLaunch(launchId, status, refreshModule), 2000);
        return;
      }
      const message = current.state === 'superseded' ? 'Le suivi de ce lancement a changé.' :
        current.success ? 'Le jeu est fermé.' :
        'Le jeu s’est arrêté avec une erreur. Consultez le journal game dans le dossier de données utilisateur avant de réessayer.';
      reportLaunch(status, message);
      if (current.state === 'exited') refreshModule?.();
    } catch (error) {
      reportLaunch(status, `Le suivi du jeu est indisponible : ${String(error)}`);
    }
    finishLaunch();
  }

  async function loadModules(container, refresh, selected, restoreFocus = false) {
    refresh.disabled = true;
    container.replaceChildren();
    const status = appendText(container, 'p', 'Vérification des modules installés…');
    status.setAttribute('role', 'status');
    try {
      const view = await invoke('execute_launcher_command', { command: { kind: 'game-view' } });
      if (!status.isConnected) return;
      const tracksSaves = view.kind === 'game-view';
      const result = tracksSaves
        ? { kind: 'modules', modules: view.game.modules, rejected: [] }
        : await invoke('execute_launcher_command', { command: { kind: 'list-modules' } });
      if (!status.isConnected) return;
      if (result.kind !== 'modules') throw new Error(result.reason || 'Inventaire indisponible.');
      status.textContent = result.modules.length ? 'Choisissez un module et sa carte.' :
        'Aucun module prêt à jouer dans cette installation.';
      const list = document.createElement('ul');
      list.className = 'utility-list';
      let focusTarget;
      for (const entry of result.modules) {
        const module = tracksSaves ? entry : {...entry, zones: entry.zones.map(selection => ({
          selection, pending_resume: false, resume: {status: 'absent'},
        }))};
        const item = document.createElement('li');
        appendText(item, 'h3', module.name);
        appendText(item, 'p', `Version ${module.version}`);
        if (!module.zones.length) {
          appendText(item, 'p', 'Ce module ne contient aucune carte jouable.');
          list.append(item);
          continue;
        }
        const field = document.createElement('div');
        field.className = 'setting';
        const label = appendText(field, 'label', 'Carte à jouer');
        const select = document.createElement('select');
        select.id = `installed-module-zone-${list.children.length}`;
        label.htmlFor = select.id;
        for (const [index, zone] of module.zones.entries()) {
          const option = appendText(select, 'option', zone.name || `Carte ${index + 1}`);
          option.value = String(index);
        }
        const selectedIndex = selected ? module.zones.findIndex(({selection}) =>
          selection.module_id === selected.module_id && selection.area_id === selected.area_id) : -1;
        if (selectedIndex >= 0) select.selectedIndex = selectedIndex;
        field.append(select);
        item.append(field);
        const button = appendText(item, 'button', '', 'button primary launch-module');
        button.type = 'button';
        const launchStatus = appendText(item, 'p', '');
        launchStatus.setAttribute('role', 'status');
        const refreshModule = tracksSaves ? selection => {
          if (container.isConnected) loadModules(container, refresh, selection, document.activeElement === button);
        } : undefined;
        moduleChoices.set(button, {module, select, status: launchStatus, refreshModule});
        const showSelection = () => {
          const zone = module.zones[select.selectedIndex];
          const resume = zone?.resume.status === 'ready';
          button.textContent = resume ? 'Reprendre' : 'Lancer cette carte →';
          button.setAttribute('aria-label', resume ? `Reprendre ${module.name}` : `Lancer cette carte de ${module.name}`);
          button.disabled = launching || !canLaunchZone(zone, resume);
          launchStatus.textContent = resumeDescription(zone);
        };
        select.addEventListener('change', showSelection);
        showSelection();
        if (restoreFocus && selectedIndex >= 0) focusTarget = button.disabled ? select : button;
        list.append(item);
      }
      container.append(list);
      focusTarget?.focus();
      if (result.rejected.length) {
        const details = document.createElement('details');
        appendText(details, 'summary', `Modules indisponibles (${result.rejected.length})`);
        const rejected = document.createElement('ul');
        for (const entry of result.rejected) {
          appendText(rejected, 'li', `${entry.pack_id} : ${entry.reason}`);
        }
        details.append(rejected);
        container.append(details);
      }
    } catch (error) {
      console.warn('Inventaire des modules indisponible :', error);
      if (status.isConnected) status.textContent = 'Impossible de charger les modules. Vérifiez l’installation, puis sélectionnez Actualiser les modules.';
    } finally {
      if (status.isConnected) refresh.disabled = false;
    }
  }

  async function showAdventure() {
    if (location.hash !== '#aventures') return;
    const panel = main.querySelector('.utility');
    if (!panel) return;
    panel.innerHTML = '<p class="eyebrow">Vos aventures</p>' +
      '<h1>L’île Tidewater</h1>' +
      '<p>Explorez la carte dans le moteur natif OpenRPG Forge : marchez sur la côte, entrez dans l’eau et découvrez ses paysages.</p>' +
      '<button class="button primary" type="button" id="launch-tidewater">Lancer l’île Tidewater →</button>' +
      '<p id="launch-tidewater-status" role="status">Vérification du jeu installé…</p>' +
      '<p class="notice">Cette promenade est une démonstration en cours de création. Les sauvegardes et la création de personnage ne sont pas encore disponibles.</p>' +
      '<h2>Modules installés</h2>' +
      '<button class="button" type="button" id="refresh-installed-modules">Actualiser les modules</button>' +
      '<div id="installed-modules" aria-label="Modules installés"></div>';
    const button = panel.querySelector('#launch-tidewater');
    const status = panel.querySelector('#launch-tidewater-status');
    button.disabled = true;
    const modules = panel.querySelector('#installed-modules');
    const refresh = panel.querySelector('#refresh-installed-modules');
    refresh.addEventListener('click', () => loadModules(modules, refresh));
    loadModules(modules, refresh);
    try {
      const result = await invoke('execute_launcher_command', { command: { kind: 'snapshot' } });
      if (location.hash !== '#aventures' || !button.isConnected) return;
      if (result.kind === 'snapshot' && result.runtime_connected) {
        readyLaunchButtons.add(button);
        button.disabled = launching;
        status.textContent = 'L’île est prête à jouer.';
      } else {
        status.textContent = result.reason || 'Les fichiers de l’île sont absents ou incomplets. Vérifiez l’installation.';
      }
    } catch (error) {
      if (status.isConnected) status.textContent = `Impossible de vérifier le jeu : ${String(error)}`;
    }
  }

  main.addEventListener('click', async event => {
    const button = event.target.closest('#launch-tidewater, .launch-module');
    if (!button || button.disabled || launching) return;
    const choice = moduleChoices.get(button);
    const zone = choice?.module.zones[choice.select.selectedIndex];
    if (choice && !zone) return;
    const status = choice?.status || document.getElementById('launch-tidewater-status');
    launching = true;
    updateLaunchButtons();
    reportLaunch(status, choice ? `Ouverture de ${choice.module.name}…` : 'Ouverture de l’île…');
    try {
      const command = zone?.resume.status === 'ready'
        ? { kind: 'request-resume', resume: {selection: zone.selection, saved_hash: zone.resume.saved_hash} }
        : zone ? { kind: 'request-module-launch', selection: zone.selection } : { kind: 'request-launch' };
      const result = await invoke('execute_launcher_command', { command });
      if (result.kind === 'launch-started') {
        reportLaunch(status, 'Lancement demandé. Revenez ici après avoir fermé le jeu.');
        if (Number.isSafeInteger(result.launch_id)) {
          const refreshModule = choice?.refreshModule && (() => choice.refreshModule(zone.selection));
          setTimeout(() => followLaunch(result.launch_id, status, refreshModule), 2000);
          return;
        }
      } else {
        reportLaunch(status, result.reason || 'Le jeu n’a pas pu démarrer.');
      }
    } catch (error) {
      reportLaunch(status, `Le jeu n’a pas pu démarrer : ${String(error)}`);
    }
    finishLaunch();
  });

  const homeNote = document.querySelector('.home-note');
  if (homeNote) homeNote.textContent = 'L’île Tidewater et vos modules installés sont disponibles depuis le menu Jouer.';
  window.addEventListener('hashchange', () => {
    queueMicrotask(() => {
      showAdventure();
      const note = document.querySelector('.home-note');
      if (note) note.textContent = 'L’île Tidewater et vos modules installés sont disponibles depuis le menu Jouer.';
    });
  });
  showAdventure();
})();
