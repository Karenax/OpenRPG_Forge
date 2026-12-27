/* Local presentation only. No engine, gameplay simulation or network requests. */
((createCodex) => {
  'use strict';
  if (typeof module === 'object' && module.exports) {
    module.exports = (content, core, restoreOVH = false) => createCodex(content, core, 'public').publicPages(restoreOVH);
  } else {
    const profile = document.documentElement.dataset.forgeLauncher;
    const manifest = window.FORGE_CODEX;
    const read = manifest && (async group => {
      const response = await fetch(manifest.files[group]);
      if (!response.ok) throw new Error(`Codex HTTP ${response.status}`);
      return response.json();
    });
    createCodex(manifest || window.FORGE_CONTENT, window.ForgeCodex, profile, read).mount();
  }
})((content, core, profile, read) => {
  'use strict';
  const standalone = profile === 'standalone';
  const publicSite = profile === 'public';
  const searchLengthLimit = 180;
  const homeHref = publicSite ? '../' : '#accueil';
  const homeLabel = publicSite ? 'Le projet' : 'Accueil';
  const groups = ['Premiers pas', 'Personnage et compétences', 'Talents', 'Règles de jeu', 'Aides de jeu', 'Annexes techniques'];
  const escape = value => String(value ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
  const norm = core.normalize;
  const clean = value => String(value).replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/^\|[\s:|\-]+\|$/gm,'').replace(/^(?:```|~~~).*$/gm,'').replace(/\|/g,' · ').replace(/[`*#]/g, '').replace(/\s+/g, ' ').trim();
  const flatten = value => typeof value === 'string' ? value : Array.isArray(value) ? value.map(flatten).join(' ') : value && typeof value === 'object' ? Object.values(value).map(flatten).join(' ') : String(value ?? '');
  const url = (page, id = '', params = {}) => '#' + page + (id ? '/' + encodeURIComponent(id) : '') + (Object.keys(params).length ? '?' + new URLSearchParams(params) : '');
  const readStored = () => { try { return JSON.parse(localStorage.getItem('forge-aube.preferences.v1') || '{}'); } catch { return {}; } };
  const persist = () => { try {localStorage.setItem('forge-aube.preferences.v1', JSON.stringify(preferences)); return true;} catch {return false;} };
  let main, announcer, motionButton, reducedMotion, preferences, directLinks;
  let route, searchTimer, bestiaryTab = 'portrait';
  let matchKey, matchResult;
  let guideIndex, talentIndex, creaturesIndex, families;
  let renderGeneration = 0;
  const loading = new Map();
  const labels = {strength:'Force',dexterity:'Dextérité',constitution:'Constitution',intelligence:'Intelligence',willpower:'Volonté',perception:'Perception',presence:'Présence',vitality:'Vitalité',stamina:'Endurance',mana:'Mana',balance:'Équilibre',focus:'Concentration',nature:'Nature',family:'Famille',rarity:'Rareté',activity:'Activité',social:'Vie sociale',threat:'Menace',threat_reason:'Pourquoi cette menace',dimensions:'Dimensions',mass_kg:'Masse (kg)',locomotion:'Déplacements',center_of_gravity:'Appuis et équilibre',silhouette:'Silhouette',anatomy_zones:'Zones anatomiques',zone:'Zone',description:'Description',protection:'Protection',diet:'Alimentation',lifecycle:'Cycle de vie',reproduction:'Reproduction',behavior:'Comportement',niche:'Rôle écologique',environmental_impact:'Effets sur le milieu',objectives:'Objectifs',fears:'Craintes',morale:'Moral',escalation:'Montée de tension',retreat:'Retraite',attributes:'Attributs',skills:'Compétences',resources:'Ressources',movement:'Mobilité',protections:'Protections',attacks:'Attaques',abilities:'Capacités',resistances:'Résistances',vulnerabilities:'Vulnérabilités',immunities:'Immunités',environmental_interactions:'Interactions avec le milieu',subject:'Sujet',mechanism:'Mécanisme',input:'Situation',result:'Conséquence',chain:'Chaîne causale',roles:'Rôles',telegraphs:'Signes annonciateurs',noncombat_options:'Éviter le combat',complications:'Complications',arena:'Terrain de rencontre',sequence:'Déroulement',causal_opportunities:'Possibilités offertes par le décor',aftermath:'Après la rencontre',status:'État du savoir',difficulty:'Difficulté',fact:'Observation',skill_id:'Compétence',attribute_id:'Attribut',impact:'Impact',reach:'Portée',stamina_cost:'Coût en Endurance',preparation:'Préparation',telegraph:'Signe annonciateur',effect:'Effet',counterplay:'Comment réagir',visibility:'Visibilité',name:'Nom',kind:'Type',etabli:'Établi',etablie:'Établie',suppose:'Supposé',supposee:'Supposée',secret:'Secret',secrete:'Secrète',moderee:'Modérée',elevee:'Élevée',faible:'Faible',extreme:'Extrême'};
  const summary = read ? content.summary : core.contentSummary(content);
  const skillPages = new Map(Object.entries(summary.skillPages));
  for (const [skill, page] of skillPages) {
    labels[skill] = page.label;
  }
  const label = value => labels[value] || String(value).replaceAll('_',' ');
  Object.assign(labels,{senses:'Sens',communication:'Communication',reglages:'Réglages',aventures:'Aventures',multijoueur:'Multijoueur','a-propos':'Sources et limites',forte:'Forte',critique:'Critique',majeure:'Majeure'});
  function lazySearch(read) {
    let value;
    return () => (value ??= norm(read()));
  }
  const publicCreature = core.publicCreature;
  function readGuide(part) {
    if (!Array.isArray(part?.guide) || !Array.isArray(part?.talents)) throw new Error('Invalid Codex guide');
    const pages = part.guide.map(page => ({...page, search:lazySearch(() => page.text), excerpt:clean(page.text.slice(page.title.length))}));
    talentIndex = part.talents.map(talent=>({...talent,search:lazySearch(() => flatten(talent)),excerpt:talent.effect,group:'Talents',kind:'talent'}));
    guideIndex = pages;
  }
  function readBestiary(part) {
    if (!Array.isArray(part?.creatures)) throw new Error('Invalid Codex bestiary');
    const creatures = part.creatures.map(creature => {
      let text;
      const publicText = () => (text ??= flatten(publicCreature(creature)));
      return {
        ...creature,
        publicText,
        search:lazySearch(() => family(creature)+' '+publicText()+' '+Object.keys(creature.rules.skills).map(label).join(' ')),
        excerpt:creature.ecology.behavior,
      };
    });
    families = [...new Set(creatures.map(family))];
    creaturesIndex = creatures;
  }
  if (!read) {
    readGuide(content);
    readBestiary(content);
  }
  function family(creature) { return core.family(creature); }
  const expansionIds = new Set(content.bestiaryExpansion?.entry_ids || []);
  const {plannedCount, plateCount} = summary;
  const illustrationSummary = content.illustrationsWithheld
    ? 'planches originales non diffusées'
    : plannedCount ? `${plateCount} planches et ${plannedCount} fiches à illustrer` : `${plateCount} planches — toutes les créatures sont illustrées`;
  const edition = `<p class="edition-note">Édition de conception · Guide v0.1 / Bestiaire v${escape(content.bestiaryVersion)}. Ces règles et créatures sont des propositions documentaires, pas une preuve de disponibilité dans le jeu.</p>`;
  function portrait(creature,hero=false) {
    const plate=creature.plates[0];
    if(plate) {
      const img=`<img width="1024" height="1536" src="assets/bestiary/${escape(plate.image)}" alt="${escape(plate.alt)}" ${hero?'':'loading="lazy"'}>`;
      return hero?`<figure><a href="assets/bestiary/${escape(plate.image)}" target="_blank" rel="noopener" aria-label="Voir le portrait complet">${img}</a></figure>`:img;
    }
    const status = content.illustrationsWithheld ? 'Illustration non diffusée' : 'Planche à illustrer';
    const subtitle = hero ? escape(creature.physique.silhouette) : 'Fiche de terrain';
    return `<div class="planned-portrait ${hero?'planned-hero':''}"><span class="plate-ornament" aria-hidden="true">◇</span><span class="plate-family">${escape(family(creature))}</span><strong>${status}</strong><span>${subtitle}</span></div>`;
  }
  function applyPreferences() {
    const paused = !preferences.motion || reducedMotion.matches;
    document.body.classList.toggle('paused', paused);
    if (motionButton) motionButton.textContent = paused ? 'Fond au repos' : 'Fond animé';
    motionButton?.setAttribute('aria-pressed', String(!paused));
    motionButton?.setAttribute('aria-label', reducedMotion.matches ? 'Animations réduites selon votre système' : paused ? 'Activer la légère animation du fond' : 'Mettre la légère animation du fond en pause');
    document.documentElement.dataset.readingScale = String(preferences.font);
    const size=document.getElementById('reading-size');if(size)size.textContent=preferences.font+' %';
    document.querySelectorAll('[data-font]').forEach(button=>button.disabled=Number(button.dataset.font)<0?preferences.font<=100:preferences.font>=120);
  }
  function parseRoute() {
    const fragment=location.hash.slice(1), separator=fragment.indexOf('?');
    const raw = separator<0?[fragment]:[fragment.slice(0,separator),fragment.slice(separator+1)];
    const [requestedPage, encoded = ''] = raw[0].split('/');
    const page = publicSite
      ? (['guide','bestiaire','a-propos'].includes(requestedPage) ? requestedPage : 'guide')
      : requestedPage || 'accueil';
    let id; try {id = decodeURIComponent(encoded);} catch {id = '';}
    const params=new URLSearchParams(raw[1] || '');
    if(params.has('q'))params.set('q',params.get('q').slice(0,searchLengthLimit));
    return {page,id,params};
  }
  function home() {
    return `<section class="home"><div><p class="eyebrow">L’Aube des royaumes</p><h1>Chaque monde<br>commence <em>ici.</em></h1><p class="intro">Préparez votre aventure. Découvrez les règles,<br>les créatures et les chemins qui s’offrent à vous.</p><div class="home-actions"><a class="button primary" href="#aventures">Choisir une aventure <span aria-hidden="true">→</span></a><a class="button secondary" href="#guide">Préparer mon personnage</a></div><p class="home-note">Le jeu sera accessible après raccordement du lanceur au moteur.</p></div><nav class="home-library" aria-label="Préparer l’aventure"><a class="library-link" href="#guide"><span class="number">01</span><span><strong>Guide du joueur</strong><small>Personnage, compétences, talents et règles</small></span><span aria-hidden="true">↗</span></a><a class="library-link" href="#bestiaire"><span class="number">02</span><span><strong>Le bestiaire</strong><small>${summary.creatureCount} créatures, leurs milieux et leurs secrets</small></span><span aria-hidden="true">↗</span></a></nav></section>`;
  }
  function sidebar(type) {
    const guide = type === 'guide';
    const categories = guide ? groups : families;
    const current = route.id ? (guide ? guideIndex.find(item=>item.id===route.id) : creaturesIndex.find(item=>item.creature_id===route.id)) : null;
    const selected = route.params.get('g') || (current ? (guide ? current.group : family(current)) : '');
    const view = route.params.get('view') || '';
    const query = route.params.get('q') || '';
    const title = guide ? 'Guide du joueur' : 'Le bestiaire';
    const wave = !guide && route.params.get('wave')==='new';
    const items = guide ? guideIndex : wave ? creaturesIndex.filter(item=>expansionIds.has(item.creature_id)) : creaturesIndex;
    const links = categories.map(category => {
      const count = items.filter(item => (guide ? item.group : family(item)) === category).length;
      if(wave&&!count)return '';
      return `<a href="${url(type,'',{g:category,...(query ? {q:query} : {}),...(wave?{wave:'new'}:{})})}" ${selected===category?'aria-current="page"':''}><span>${escape(category)}</span><small>${count}</small></a>`;
    }).join('');
    const shortcuts=guide?`<a href="#guide" ${!selected&&!view&&!query&&!route.id?'aria-current="page"':''}>Commencer ici</a><a href="${url(type,'',{view:'skills',...(query?{q:query}:{})})}" ${view==='skills'?'aria-current="page"':''}>Les compétences <small>42</small></a><a href="${url(type,'',{view:'talents',...(query?{q:query}:{})})}" ${view==='talents'?'aria-current="page"':''}>Catalogue des talents <small>100</small></a>`:`<a href="${url(type,'',{wave:'new',...(query?{q:query}:{})})}" ${wave&&!selected?'aria-current="page"':''}>Horizons sauvages <small>+${expansionIds.size}</small></a>`;
    const localItems=current?(guide?guideIndex.filter(item=>item.group===current.group):creaturesIndex.filter(item=>family(item)===family(current))):[];
    const local=localItems.length?`<details class="local-navigation" open><summary>${guide?'Dans ce chapitre':'Dans cette famille'}</summary><nav aria-label="${guide?'Rubriques du chapitre':'Créatures de la famille'}">${localItems.map(item=>`<a href="${url(type,item.id||item.creature_id)}" ${(item.id||item.creature_id)===route.id?'aria-current="page"':''}>${escape(item.displayTitle||item.title||item.name)}</a>`).join('')}</nav></details>`:'';
    return `<aside class="sidebar"><div class="sidebar-inner"><h2>${title}</h2><p class="caption">${guide?'Les règles, à portée de main.':'Observer. Comprendre. Survivre.'}</p><label class="search-label" for="codex-search">Rechercher dans ${guide?'le guide':'le bestiaire'}</label><div class="search-wrap"><input id="codex-search" type="search" maxlength="${searchLengthLimit}" autocomplete="off" placeholder="${guide?'Compétence, combat, repos…':'Nom, habitat, capacité…'}" value="${escape(query)}"><button class="clear-search" id="clear-search" aria-label="Effacer la recherche" ${query?'':'hidden'}>×</button></div><p id="result-count" class="result-count" role="status"></p><details class="navigation-fold" open><summary>Navigation du ${guide?'guide':'bestiaire'}</summary><nav class="category-nav" aria-label="${guide?'Chapitres du guide':'Familles du bestiaire'}">${shortcuts}<a href="${url(type,'',{...(guide?{view:'all'}:{}),...(query?{q:query}:{})})}" ${!selected&&!wave&&(!guide||view==='all')?'aria-current="page"':''}>${guide?'Toutes les rubriques':'Toutes les créatures'}<small>${guide?items.length:creaturesIndex.length}</small></a>${links}</nav></details>${local}<div class="sidebar-divider"></div><a class="cross-link" href="${guide?'#bestiaire':'#guide'}">${guide?'Consulter le bestiaire':'Consulter le guide du joueur'} →</a><a class="cross-link" href="${homeHref}">← ${publicSite ? 'Retour au site' : 'Retour à l’accueil'}</a></div></aside>`;
  }
  function breadcrumbs(type, title, direct = false) {
    const project = direct ? '../../../' : homeHref;
    const catalog = direct ? `../../fiches/#${type}` : `#${type}`;
    return `<nav class="breadcrumb" aria-label="Fil d’Ariane"><a href="${project}">${homeLabel}</a><span aria-hidden="true">/</span><a href="${catalog}">${type==='guide'?'Guide du joueur':'Bestiaire'}</a>${title?`<span aria-hidden="true">/</span><span>${escape(title)}</span>`:''}</nav>`;
  }
  function snippet(text, query) {
    const plain = clean(text);
    const position = core.ranges(plain,query)[0]?.[0] ?? -1;
    const start = Math.max(0, position - 50);
    return core.highlighted((start?'…':'') + plain.slice(start,start+190) + (plain.length>start+190?'…':''),query);
  }
  function matching() {
    const key = `${route.page}?${route.params}`;
    if (key === matchKey) return matchResult;
    const guide = route.page === 'guide', category=route.params.get('g'), query=route.params.get('q') || '';
    const view=route.params.get('view');
    let items=guide?(view==='talents'?talentIndex:guideIndex):creaturesIndex;
    if(!guide&&route.params.get('wave')==='new')items=items.filter(item=>expansionIds.has(item.creature_id));
    if(guide&&view==='skills')items=items.filter(item=>item.skillId);
    if(guide&&view!=='all'&&category!=='Annexes techniques')items=items.filter(item=>item.group!=='Annexes techniques');
    matchResult = core.rank(items.filter(item=>(!category||(guide?item.group:family(item))===category)&&(!route.params.get('threat')||item.classification?.threat===route.params.get('threat'))),query);
    matchKey = key;
    return matchResult;
  }
  function guideLink(title,text=title){const page=guideIndex.find(item=>item.title===title);return page?`<a href="${url('guide',page.id)}">${escape(text)} →</a>`:'';}
  function guideOverview(){
    const descriptions={'Premiers pas':'La promesse du jeu, les attributs et la règle commune.','Personnage et compétences':'Créer son personnage, progresser par la pratique et explorer les 42 compétences.','Talents':'Conditions, choix, doctrines et 100 talents sans classes imposées.','Règles de jeu':'Combat, magie, exploration, relations, équipement et repos.','Aides de jeu':'Feuille de personnage, références rapides et glossaire.'};
    return `${breadcrumbs('guide')}<p class="eyebrow">Le compagnon de vos aventures</p><h1>Apprendre. Essayer.<br>Devenir.</h1><p class="lede">Pas de classe à choisir pour toujours. Votre personnage se construit par sa pratique, ses rencontres et ses décisions. Commencez par l’essentiel, puis consultez les règles quand vous en avez besoin.</p><section class="learning-path" aria-label="Parcours de découverte"><h2>Votre première aventure</h2><ol><li><span>01</span><div><strong>Façonner votre personnage</strong><p>Attributs, compétences initiales et équipement.</p>${guideLink('Créer son personnage','Suivre la création')}</div></li><li><span>02</span><div><strong>Comprendre une action</strong><p>Quand un test est utile, ce qui s’ajoute au résultat.</p>${guideLink('La règle commune','Lire la règle commune')}</div></li><li><span>03</span><div><strong>Choisir une approche</strong><p>Observer, préparer, agir et accepter les conséquences.</p>${guideLink('La boucle de jeu','Découvrir la boucle de jeu')}</div></li></ol></section><div class="quick-links">${guideLink('Référence rapide','Pendant la partie')}${guideLink('Glossaire','Comprendre un terme')}<a href="#guide?view=skills">42 compétences →</a><a href="#guide?view=talents">100 talents →</a></div><h2 class="section-heading">Explorer le guide</h2><div class="article-grid">${Object.entries(descriptions).map(([name,description])=>`<a class="article-card" href="${url('guide','',{g:name})}"><span class="category">${guideIndex.filter(item=>item.group===name).length} rubriques</span><h2>${escape(name)}</h2><p>${escape(description)}</p><span class="read">Ouvrir le chapitre →</span></a>`).join('')}</div><aside class="editorial-note"><strong>Version de conception, pas tutoriel du runtime</strong><p>Les règles décrivent la cible du jeu. Les points ambigus relevés lors de la relecture sont signalés dans les rubriques concernées, sans changer leurs valeurs.</p><a href="${url('guide','',{g:'Annexes techniques'})}">Annexes d’implémentation et scénarios de référence →</a></aside>${edition}`;
  }
  function listing() {
    const guide=route.page==='guide', query=route.params.get('q')||'', category=route.params.get('g');
    const view=route.params.get('view');
    if(guide&&!query&&!category&&!view)return guideOverview();
    const results=matching();
    const heading=query?'Résultats de recherche':category || (guide?(view==='talents'?'Cent façons d’agir.':view==='skills'?'La pratique vous transforme.':'Toutes les rubriques.'):route.params.get('wave')==='new'?'Horizons sauvages.':'Les habitants de l’inconnu.');
    const noun=guide?(view==='talents'?'talent':view==='skills'?'compétence':'rubrique'):'créature';
    const intro=query?`${results.length} ${noun}${results.length>1?'s':''} ${noun==='talent'?'trouvé':'trouvée'}${results.length>1?'s':''}${category?' dans '+category:''}.`:guide?(view==='talents'?'Comparez les effets et les prérequis avant de choisir. Les valeurs séparées par des barres correspondent aux rangs successifs du talent.':'Un personnage sans classe, façonné par ses actes. Retrouvez ici le contenu du manuel, organisé pour une consultation pendant le jeu.'):`${creaturesIndex.length} créatures, ${illustrationSummary}. Habitudes, indices, réactions et possibilités de rencontre. Les secrets se révèlent uniquement à votre demande.`;
    const context=Object.fromEntries([...route.params].filter(([key])=>['g','q','view','threat','p','wave'].includes(key)));
    const pageCount=Math.max(1,Math.ceil(results.length/18));
    const pageNumber=Math.min(pageCount,Math.max(1,Number.parseInt(route.params.get('p'),10)||1));
    const cards = results.slice((pageNumber-1)*18,pageNumber*18).map(item => guide ? `<a class="article-card" href="${url('guide',item.pageId||item.id,{...context,...(item.kind==='talent'?{s:item.id}:{})})}"><span class="category">${escape(item.category||item.group)}${item.kind==='talent'?' · Talent':''}</span><h2>${core.highlighted(item.displayTitle||item.title,query)}</h2><p>${snippet(item.excerpt,query)}</p>${item.requirements?`<p class="requirements"><strong>Prérequis</strong> ${escape(item.requirements)}</p>`:''}<span class="read">${item.kind==='talent'?'Voir le talent':'Lire la rubrique'} →</span></a>` : `<a class="article-card creature-card" href="${url('bestiaire',item.creature_id,context)}">${portrait(item)}<div class="card-copy"><span class="category">${escape(family(item))}${item.major?' · Dossier majeur':''}${expansionIds.has(item.creature_id)?' · Nouvelle fiche':''}</span><h2>${core.highlighted(item.name,query)}</h2><p>${snippet(query?item.publicText():item.subtitle,query)}</p><span class="tag">Menace ${escape(label(item.classification.threat))}</span><span class="read">Ouvrir la fiche →</span></div></a>`).join('');
    const pagination=pageCount>1?`<nav class="pagination" aria-label="Pages des résultats">${pageNumber>1?`<a href="${url(route.page,'',{...context,p:pageNumber-1})}">← Page précédente</a>`:'<span></span>'}<span>Page ${pageNumber} sur ${pageCount} · ${results.length} entrées</span>${pageNumber<pageCount?`<a href="${url(route.page,'',{...context,p:pageNumber+1})}">Page suivante →</a>`:'<span></span>'}</nav>`:'';
    const threats=!guide?`<div class="catalog-tools"><label for="threat-filter">Niveau de menace</label><select id="threat-filter"><option value="">Tous les niveaux</option>${[...new Set(creaturesIndex.map(c=>c.classification.threat))].map(value=>`<option value="${escape(value)}" ${route.params.get('threat')===value?'selected':''}>${escape(label(value))}</option>`).join('')}</select><span>La menace ne signifie pas hostilité.</span></div>`:'';
    return `${breadcrumbs(route.page)}<p class="eyebrow">${guide?'Le savoir du voyageur':'Carnet de terrain · Volume I'}</p><h1>${escape(heading)}</h1><p class="lede">${escape(intro)}</p>${guide&&query&&!category&&view!=='all'?'<p class="search-scope">Recherche dans le guide joueur. Choisissez « Toutes les rubriques » pour inclure les annexes techniques.</p>':''}${!guide&&route.params.get('wave')!=='new'?`<aside class="expansion-note"><div><span class="eyebrow">Extension · ${expansionIds.size} nouvelles créatures</span><strong>Horizons sauvages</strong><p>Des dunes aux ossuaires, des sources aux cimes. Des créations Forge originales, avec leurs milieux, leurs intentions et leurs contre-jeux.</p></div><a href="${url('bestiaire','',route.params.get('wave')==='new'?{}:{wave:'new'})}">${route.params.get('wave')==='new'?'Tout le bestiaire':'Explorer les nouveautés'} →</a></aside>`:''}${threats}${results.length?`<div class="article-grid">${cards}</div>${pagination}`:'<div class="empty"><strong>Aucun résultat.</strong><br>Essayez un autre mot ou retirez le filtre de chapitre / famille.<br><button id="reset-search">Afficher tout</button></div>'}${edition}`;
  }
  function canPublishGuide(page) {
    return page.group !== 'Annexes techniques';
  }
  function directPath(type, id) {
    return `${type}/${encodeURIComponent(id)}/`;
  }
  function articleLink(type, id) {
    return `../../${directPath(type, id)}`;
  }
  function relatedView(type, id, direct) {
    if (direct) return `<a class="back-results" href="../../${url(type, id)}">Ouvrir dans le codex</a>`;
    if (directLinks) return `<a class="back-results" href="${directPath(type, id)}">Lien direct vers la fiche</a>`;
    return '';
  }
  function guideArticle(page, direct = false) {
    const readingOrder=guideIndex.filter(item=>canPublishGuide(item)===canPublishGuide(page));
    const index=readingOrder.findIndex(item=>item.id===page.id),prev=readingOrder[index-1],next=readingOrder[index+1];
    const params = direct ? {} : Object.fromEntries(route.params);
    const tocLink = item => direct ? `#${encodeURIComponent(item.id)}` : url('guide', page.id, {...params, s:item.id});
    const adjacent = direct ? articleLink : url;
    return `${breadcrumbs('guide',page.group,direct)}${direct ? '' : returnLink()}${canPublishGuide(page) ? relatedView('guide',page.id,direct) : ''}`+
      `<p class="eyebrow">${escape(page.domain||page.group)}</p><h1>${escape(page.displayTitle||page.title)}</h1>${direct ? '' : readerTools()}${editorialNotes(page.editorialNotes)}`+
      `${page.domainIntro?`<aside class="domain-intro"><strong>${escape(page.domain)}</strong><p>${escape(page.domainIntro)}</p></aside>`:''}`+
      `${page.toc.length?`<details class="page-toc"><summary>Dans cette rubrique · ${page.toc.length} sections</summary><ul>${page.toc.map(item=>`<li><a href="${tocLink(item)}">${escape(item.title)}</a></li>`).join('')}</ul></details>`:''}`+
      `<article class="article-body">${page.html}</article>`+
      `<nav class="article-nav" aria-label="Lecture du guide">${prev?`<a href="${adjacent('guide',prev.id)}">← ${escape(prev.displayTitle||prev.title)}</a>`:'<span></span>'}${next?`<a href="${adjacent('guide',next.id)}">${escape(next.displayTitle||next.title)} →</a>`:''}</nav>`+
      `<details class="source-details"><summary>Source documentaire et adaptation</summary><p>${escape(page.source)}</p>${page.skillId?`<p>Identifiant de référence : <code>${escape(page.skillId)}</code></p>`:''}<p>Découpage et présentation adaptés à l’écran. Les corrections éditoriales sont signalées au-dessus du texte ; les sources canoniques restent inchangées.</p></details>${edition}`;
  }
  function returnLink(){const params=Object.fromEntries([...route.params].filter(([key])=>['g','q','view','threat','p','wave'].includes(key)));return `<a class="back-results" href="${url(route.page,'',params)}">← ${Object.keys(params).length?'Retour aux résultats':'Retour au catalogue'}</a>`;}
  function readerTools(){return `<div class="reader-tools" aria-label="Taille de lecture"><button data-font="-10" aria-label="Réduire la taille du texte">A−</button><span id="reading-size" aria-live="polite">${preferences.font} %</span><button data-font="10" aria-label="Agrandir la taille du texte">A+</button></div>`;}
  function editorialNotes(notes){return notes?.length?`<aside class="editorial-note"><strong>Repères de cette édition</strong><ul>${notes.map(note=>`<li>${escape(note)}</li>`).join('')}</ul></aside>`:'';}
  function valueHTML(value) {
    if (Array.isArray(value)) return '<ul>'+value.map(item=>'<li>'+valueHTML(item)+'</li>').join('')+'</ul>';
    if (value && typeof value === 'object') return '<dl class="raw-tree">'+Object.entries(value).map(([key,val])=>`<dt>${escape(label(key))}</dt><dd>${valueHTML(val)}</dd>`).join('')+'</dl>';
    return escape(typeof value==='string'?label(value):value);
  }
  const section = (title, value) => value && (!Array.isArray(value)||value.length) ? `<section><h2>${escape(title)}</h2>${typeof value==='string'?'<p>'+escape(value)+'</p>':valueHTML(value)}</section>` : '';
  const facts = values => `<dl class="facts">${Object.entries(values).map(([key,value])=>`<div class="fact"><dt>${escape(label(key))}</dt><dd>${escape(Array.isArray(value)?value.join(' – '):label(value))}</dd></div>`).join('')}</dl>`;
  function statTable(values, href) {
    return '<div class="table-scroll"><table><thead><tr><th>Caractéristique</th><th>Valeur de référence</th></tr></thead><tbody>'+Object.entries(values).map(([key,val])=>`<tr><td>${skillPages.has(key)?`<a href="${href('guide',skillPages.get(key).id)}">${escape(label(key))} ↗</a>`:escape(label(key))}</td><td>${escape(val)}</td></tr>`).join('')+'</tbody></table></div>';
  }
  function ability(item,creature,href) {
    const rank=creature.rules.skills[item.skill_id];
    return `<section class="ability"><h3>${escape(item.name)}</h3><div class="tag-row"><span class="tag">${escape(label(item.visibility))}</span><span class="tag">${skillPages.has(item.skill_id)?`<a href="${href('guide',skillPages.get(item.skill_id).id)}">${escape(label(item.skill_id))} ↗</a>`:escape(label(item.skill_id))} · ${escape(label(item.attribute_id))}</span><span class="tag">${item.kind==='attack'?'Attaque':'Capacité'}</span></div><p class="stat-hint">Compétence : ${rank===undefined?'valeur non précisée dans la source':escape(rank)+' / 100'}.</p>${facts({impact:item.impact,reach:item.reach,stamina_cost:item.stamina_cost,preparation:item.preparation})}<p><strong>À observer :</strong> ${escape(item.telegraph)}</p><p>${escape(item.effect)}</p><p class="counter"><strong>Comment réagir :</strong> ${escape(item.counterplay)}</p></section>`;
  }
  function creatureBody(source, tab, href, direct = false) {
    const creature=publicCreature(source);
    if (tab==='portrait') return facts({activity:creature.classification.activity,social:creature.classification.social})+section('Comprendre la menace',creature.classification.threat_reason)+section('Milieux et traces',creature.habitats)+section('Reconnaître sa présence',creature.signs)+section('Écologie',creature.ecology)+section('Morphologie',{...creature.physique,mass_kg:creature.physique.mass_kg.join(' à ')+' kg'})+section('Perception et communication',{senses:creature.senses,communication:creature.communication});
    if (tab==='rencontre') return section('Comprendre ses intentions',creature.demeanor)+section('Rencontrer sans combattre',creature.encounter_use.noncombat_options)+section('Signes annonciateurs',creature.encounter_use.telegraphs)+section('Complications',creature.encounter_use.complications)+section('Rôles dans la rencontre',creature.encounter_use.roles)+section('Récupération',creature.salvage);
    if (tab==='combat') return `<p class="notice">Valeurs de conception : attributs sur 10, compétences sur 100, ressources maximales. « Supposée » indique une hypothèse documentaire, pas un savoir acquis en partie.</p><h2>Ressources et attributs</h2>${statTable(creature.rules.resources,href)}${statTable(creature.rules.attributes,href)}<h2>Compétences</h2>${statTable(creature.rules.skills,href)}${section('Mobilité',creature.rules.movement)}${section('Protections',creature.rules.protections)}<h2>Attaques et capacités observables</h2>${[...creature.rules.attacks,...creature.rules.abilities].map(item=>ability(item,source,href)).join('')}${section('Résistances',creature.rules.resistances)}${section('Vulnérabilités',creature.rules.vulnerabilities)}${section('Immunités',creature.rules.immunities)}${section('Interactions avec le milieu',creature.rules.environmental_interactions)}`;
    const knowledge=items=>items.map(item=>`<section class="ability"><div class="tag-row"><span class="tag">${escape(label(item.status))}</span><span class="tag">${escape(label(item.skill_id))} · Difficulté ${item.difficulty}</span></div><p>${escape(item.fact)}</p></section>`).join('');
    const known = `<h2>Ce que l’on sait</h2><p class="stat-hint">Établi : savoir confirmé dans la fiche. Supposé : piste à vérifier.</p>${knowledge(creature.field_knowledge)}`;
    if (direct) return known;
    const secrets=source.field_knowledge.filter(item=>item.status==='secret');
    return `${known}<details class="spoilers"><summary>Révéler les secrets et le dossier complet</summary><p>Attention : ces informations peuvent dévoiler les surprises d’une rencontre. Elles ne correspondent pas à des découvertes enregistrées dans une partie. Ce repli de lecture n’est pas un contrôle d’accès aux fichiers locaux.</p>${knowledge(secrets)}${[...source.rules.attacks,...source.rules.abilities].filter(item=>item.visibility==='secrete').map(item=>ability(item,source,href)).join('')}${core.secretSupplements(source).map(item=>section(item.label,item.value)).join('')}${source.major_dossier?section('Dossier majeur',source.major_dossier):''}${source.plates.slice(1).map(plate=>`<figure><a href="assets/bestiary/${escape(plate.image)}" target="_blank" rel="noopener" aria-label="Ouvrir la planche complète : ${escape(plate.alt)}"><img loading="lazy" width="1024" height="1536" src="assets/bestiary/${escape(plate.image)}" alt="${escape(plate.alt)}"></a><figcaption>${escape(plate.caption)} · Cliquez pour voir la planche complète.</figcaption></figure>`).join('')}</details>`;
  }
  function heroPortrait(creature) {
    const original = portrait(creature,true);
    if (publicSite || creature.creature_id !== 'creature.raie-des-dunes') return original;
    return `<div class="ray-portrait"><dune-ray></dune-ray>${creature.plates.length ? `<details><summary>Voir la planche originale</summary>${original}</details>` : original}</div>`;
  }
  function creatureIntro(creature) {
    const notes=[];
    if(creature.creature_id==='creature.brumaille')notes.push('Le terme « Balance » est harmonisé en « Équilibre ». La mobilité est conservée telle quelle : sa durée n’est pas précisée. Le terme source « Vigueur » reste à clarifier ; aucune dépense n’est recalculée.');
    if(creature.creature_id==='creature.sangsue-d-orage')notes.push('La récupération évoque une « solution saline non conductrice » : formulation incohérente à clarifier dans la conception, pas une consigne pratique validée.');
    if(/entries[\\/]((09|10|11|12)-)/.test(creature.source))notes.push('Cette fiche contient des traces de conception historiques (runtime, scripts ou blueprints). Elles ne constituent ni un pouvoir supplémentaire ni une preuve de disponibilité dans le jeu.');
    return `<div class="creature-hero">${heroPortrait(creature)}<div><p class="eyebrow">${creature.major?'Dossier majeur':expansionIds.has(creature.creature_id)?'Horizons sauvages · Nouvelle fiche':'Carnet de terrain'}</p><h1>${escape(creature.name)}</h1><p class="lede">${escape(creature.subtitle)}</p><div class="tag-row"><span class="tag">${escape(family(creature))}</span><span class="tag">Menace ${escape(label(creature.classification.threat)).toLowerCase()}</span></div><p class="lede">${escape(creature.classification.rarity)}</p></div></div>${creature.plates[0]?`<p class="lede">${escape(creature.plates[0].caption)}</p>`:''}${editorialNotes(notes)}`;
  }
  const creatureTabs = [['portrait','Portrait & habitat'],['rencontre','Rencontre'],['combat','Combat & capacités'],['savoir','Savoirs & secrets']];
  function creatureArticle(creature) {
    return `${breadcrumbs('bestiaire',family(creature))}${returnLink()}${relatedView('bestiaire',creature.creature_id,false)}${creatureIntro(creature)}${readerTools()}<nav class="reader-tabs" aria-label="Sections de la créature">${creatureTabs.map(([id,name])=>`<a href="${url('bestiaire',creature.creature_id,{...Object.fromEntries(route.params),tab:id})}" ${id===bestiaryTab?'aria-current="page"':''}>${name}</a>`).join('')}</nav><article id="creature-body" class="article-body">${creatureBody(creature,bestiaryTab,url)}</article><details class="source-details"><summary>Provenance historique — peut contenir des révélations</summary><p>${escape(creature.origin_notes)}</p><p>${escape(creature.source)}</p></details>${edition}`;
  }
  function publicPages(restoreOVH = false) {
    if (!content.illustrationsWithheld) {
      const restored = restoreOVH === true && creaturesIndex.length === 51 &&
        creaturesIndex.every(c => c.plates.length && c.plates.every(p => /^[a-z0-9-]+\.webp$/.test(p.image)));
      if (!restored) throw new Error('Review public Codex illustrations before rendering');
    }
    const guide = guideIndex.filter(canPublishGuide).map(page => ({
      type: 'guide',
      id: page.id,
      title: page.displayTitle || page.title,
      group: page.group,
      description: completeExcerpt(page.excerpt) || page.title,
      body: guideArticle(page, true),
    }));
    const sections = creatureTabs.map(([id,label]) => [id, id==='savoir' ? 'Savoirs' : label]);
    const links = sections.map(([id,label]) => `<a href="#${id}">${escape(label)}</a>`).join('');
    const bestiary = creaturesIndex.map(creature => ({
      type: 'bestiaire',
      id: creature.creature_id,
      title: creature.name,
      group: family(creature),
      description: completeExcerpt(creature.subtitle),
      body: `${breadcrumbs('bestiaire',family(creature),true)}${relatedView('bestiaire',creature.creature_id,true)}${creatureIntro(creature)}`+
        `<nav class="reader-tabs" aria-label="Sections de la créature">${links}</nav>`+
        `<article class="article-body">${sections.map(([id,label])=>`<section id="${id}" aria-label="${escape(label)}">${creatureBody(creature,id,articleLink,true)}</section>`).join('')}</article>${edition}`,
    }));
    return [...guide, ...bestiary].map(page => ({...page, path: directPath(page.type,page.id)}));
  }
  function completeExcerpt(text) {
    if (text.length <= 160) return text;
    const excerpt = text.slice(0,157);
    const space = excerpt.lastIndexOf(' ');
    return (space > 0 ? excerpt.slice(0,space) : excerpt) + '…';
  }
  function notFound(type) {return `${breadcrumbs(type)}<h1>Cette fiche est introuvable.</h1><p class="lede">Le lien ne correspond pas à une entrée de cette édition.</p><a class="button" href="#${type}">Revenir au catalogue</a>`;}
  function library() {
    const type=route.page;
    let inner;
    if (route.id) {
      const page=(type==='guide'?guideIndex:creaturesIndex).find(item=>(item.id||item.creature_id)===route.id);
      inner=page?(type==='guide'?guideArticle(page):creatureArticle(page)):notFound(type);
    } else inner=listing();
    return `<section class="codex">${sidebar(type)}<div id="codex-content" class="codex-main">${inner}</div></section>`;
  }
  function utility() {
    let body;
    if (route.page==='a-propos' && publicSite) body=`
      <h1>Sources du jeu</h1>
      <p>Le guide et le bestiaire présentent les propositions de conception d’OpenRPG Forge.</p>
      <ul class="utility-list">
        <li><strong>Guide du joueur</strong><br>${summary.guideCount} rubriques, ${summary.skillCount} compétences et ${summary.talentCount} talents.</li>
        <li><strong>Bestiaire</strong><br>${summary.creatureCount} fiches, ${illustrationSummary}. <a href="sources/bestiary-research.md">Recherche et parti pris de création</a>.</li>
        <li><strong>Provenance</strong><br><a href="sources/manifest.json">Sources et empreintes SHA-256</a> · <a href="sources/web-derivatives.json">Inventaire des illustrations</a>.</li>
      </ul>`;
    else if (route.page==='reglages') body=`
      <h1>Préférences de lecture</h1>
      <form id="settings">
        <div class="setting">
          <label for="font">Taille du texte</label>
          <select id="font" name="font">${[100,110,120].map(value=>
            `<option value="${value}" ${preferences.font===value?'selected':''}>${value} %</option>`).join('')}</select>
        </div>
        <label class="check"><input id="ambient" type="checkbox" ${preferences.motion?'checked':''}> Animation du fond</label>
        <p class="notice">La préférence système de réduction des animations reste prioritaire.</p>
        <button class="button primary" type="submit">Enregistrer</button>
      <p id="settings-status" role="status"></p>
      </form>`;
    else if (route.page==='aventures') body=`<p class="eyebrow">Vos aventures</p><h1>Le départ se prépare.</h1><p>Aucun module jouable ni sauvegarde n’est raccordé à cette interface. Le décor d’accueil est une illustration, pas une campagne installée.</p><ul class="utility-list"><li><strong>Nouvelle partie</strong><br>La sélection d’un module et la création du personnage seront activées avec le moteur.</li><li><strong>Continuer / Charger une partie</strong><br>Aucune sauvegarde disponible dans cette interface.</li></ul><a class="button primary" href="${url('guide',summary.characterPage || '')}">Découvrir la création du personnage →</a>`;
    else if (route.page==='multijoueur') body=`
      <h1>Jouer en coopération</h1>
      <p>Pour héberger ou rejoindre une partie, ouvrez le launcher d’un jeu qui propose la coopération.</p>
      <a class="button primary" href="${url('guide',summary.groupPage || '')}">Lire les règles du groupe</a>`;
    else if (route.page==='a-propos') body=`<p class="eyebrow">Une bibliothèque fidèle aux sources</p><h1>Sources & limites</h1><p>Accueil issu de la première direction « L’Aube des royaumes ». Le fond est immobile ; seule une brume lumineuse très discrète varie en opacité.</p><ul class="utility-list"><li><strong>Guide du joueur v0.1</strong><br>Les six parties Markdown canoniques sont transformées en ${summary.guideCount} rubriques web, avec conservation des règles, formules, tableaux, talents et 42 compétences. Les annexes techniques sont conservées à part.</li><li><strong>Bestiaire v${escape(content.bestiaryVersion)}</strong><br>${summary.creatureCount} fiches JSON, ${illustrationSummary}. <a href="sources/bestiary-research.md" target="_blank" rel="noopener">Recherche et parti pris de création ↗</a>. Navigation par familles, recherche dans les informations publiques et secrets repliés par défaut.</li><li><strong>Statut des contenus</strong><br>Les sources portent le statut de proposition de conception. Leur présence ici ne qualifie aucune règle dans le runtime Rust.</li><li><strong>Usage local</strong><br>Aucun service externe, aucune télémétrie, aucune connexion multijoueur. Les préférences sont locales. Les 30 nouvelles fiches sont enregistrées dans le bestiaire canonique ; les 21 fiches antérieures restent inchangées.<br><a href="sources/manifest.json" target="_blank" rel="noopener">Manifeste des sources et empreintes SHA-256 ↗</a></li><li><strong>Illustrations</strong><br>Illustrations originales existantes, copiées sans retouche. Leur provenance est conservée ; la revue de distribution externe reste requise avant publication.</li></ul>`;
    else body='<h1>Page introuvable</h1><a class="button" href="#accueil">Retour à l’accueil</a>';
    return `<section class="utility">${body}</section>`;
  }
  function highlight(container, query) {
    if(!query.trim()) return;
    const walker=document.createTreeWalker(container,NodeFilter.SHOW_TEXT);
    const nodes=[];
    while(walker.nextNode()) if (!walker.currentNode.parentElement.closest('button,input,script,style')) nodes.push(walker.currentNode);
    for(const node of nodes){
      const text=node.textContent, matches=core.ranges(text,query);if(!matches.length)continue;
      const pieces=[];let offset=0;
      for(const [start,end] of matches){pieces.push(document.createTextNode(text.slice(offset,start)));const mark=document.createElement('mark');mark.textContent=text.slice(start,end);pieces.push(mark);offset=end;}
      pieces.push(document.createTextNode(text.slice(offset)));node.replaceWith(...pieces);
    }
  }
  function showSearchStatus(text) {
    const atLimit = route.params.get('q')?.length === searchLengthLimit;
    document.getElementById('result-count').textContent = atLimit
      ? `${text} · Recherche limitée à ${searchLengthLimit} caractères`
      : text;
  }
  function updateResults() {
    const region=document.getElementById('codex-content');
    if (!region) return;
    region.innerHTML=listing();
    showSearchStatus(matching().length+' résultat(s)');
    document.getElementById('clear-search').hidden=!route.params.get('q');
    // Search remains local; synchronize chapter links with the current query.
    document.querySelector('.local-navigation')?.remove();
    document.querySelectorAll('.category-nav a').forEach(link=>{
      if(link.textContent==='Commencer ici'){link.href='#guide';link.removeAttribute('aria-current');return;}
      const target=new URLSearchParams(link.hash.split('?')[1]||'');
      const q=route.params.get('q');q?target.set('q',q):target.delete('q');
      link.href=url(route.page,'',Object.fromEntries(target));
      const selected=target.get('g')===route.params.get('g')&&target.get('view')===route.params.get('view')&&target.get('wave')===route.params.get('wave');
      selected?link.setAttribute('aria-current','page'):link.removeAttribute('aria-current');
    });
  }
  function render() {
    clearTimeout(searchTimer);
    const generation = ++renderGeneration;
    route=parseRoute();
    const page = route.page;
    const reading = page === 'guide' || page === 'bestiaire';
    if (standalone && !reading) return;
    document.body.classList.toggle('reading',reading);
    document.querySelectorAll('.main-nav a').forEach(link=>link.hash==='#'+page?link.setAttribute('aria-current','page'):link.removeAttribute('aria-current'));
    const title = page==='guide'?'Guide du joueur':page==='bestiaire'?'Bestiaire':page==='accueil'?'L’Aube des royaumes':label(page);
    document.title=`${title} — OpenRPG Forge`;
    if ((page === 'guide' && !guideIndex) || (page === 'bestiaire' && !creaturesIndex)) {
      const requestedHash = location.hash;
      const isCurrent = () => generation === renderGeneration && requestedHash === location.hash;
      main.innerHTML = `<section class="utility" aria-busy="true"><h1>${title}</h1><p role="status">Chargement…</p></section>`;
      applyPreferences();
      const load = loading.get(page) || read(page).then(page==='guide' ? readGuide : readBestiary)
        .finally(() => loading.delete(page));
      loading.set(page, load);
      load.then(() => {
        if (isCurrent()) paint(reading);
      }, error => {
        if (!isCurrent()) return;
        console.warn('Codex loading failed', error);
        main.innerHTML = `<section class="utility"><h1>${title}</h1><p role="alert">Le contenu est indisponible.</p><button class="button primary" id="retry-codex" type="button">Réessayer</button></section>`;
      });
      return;
    }
    paint(reading);
  }
  function paint(reading) {
    bestiaryTab=['portrait','rencontre','combat','savoir'].includes(route.params.get('tab'))?route.params.get('tab'):'portrait';
    main.innerHTML=route.page==='accueil'?home():reading?library():utility();
    main.classList.add('page-fade');
    main.classList.toggle('page-fade-alternate');
    if(reading){
      showSearchStatus(route.id?'Rechercher une autre fiche':route.page==='guide'&&!route.params.size?`${summary.guideCount} rubriques · ${summary.skillCount} compétences`:matching().length+' résultat(s)');
      if(route.id&&route.page==='guide')highlight(document.querySelector('.article-body')||main,route.params.get('q')||'');
      if(matchMedia('(max-width:700px)').matches)document.querySelectorAll('.navigation-fold,.local-navigation').forEach(el=>el.open=false);
    }
    applyPreferences();
    window.scrollTo({top:0,behavior:'instant'});
    const anchor=route.params.get('s');
    const destination=anchor?document.querySelector('.article-body')?.querySelector('[id="'+CSS.escape(anchor)+'"]'):null;
    if(destination){destination.tabIndex=-1;destination.scrollIntoView({block:'start',behavior:'instant'});destination.focus({preventScroll:true});}
    else if(route.id&&route.page==='bestiaire'&&route.params.has('tab'))document.querySelector('.reader-tabs')?.scrollIntoView({block:'start',behavior:'instant'});
    announcer.textContent=main.querySelector('h1')?.textContent||'Page ouverte';
  }
  function mount() {
    main = document.getElementById('main');
    announcer = document.getElementById('announcer');
    motionButton = document.getElementById('motion');
    reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
    preferences = core.preferences(readStored());
    directLinks = publicSite && document.documentElement.dataset.codexPages === '1';
    motionButton?.addEventListener('click', () => {preferences.motion = !preferences.motion;persist();applyPreferences();});
    reducedMotion.addEventListener('change', applyPreferences);
    document.querySelector('.skip-link').addEventListener('click',event=>{event.preventDefault();main.focus();main.scrollIntoView({behavior:'instant'});});
    document.addEventListener('visibilitychange', () => document.body.classList.toggle('background-hidden',document.hidden));
    main.addEventListener('input',event=>{
      if(event.target.id!=='codex-search')return;
      const query=event.target.value;
      clearTimeout(searchTimer);
      searchTimer=setTimeout(()=>{
        route.id='';['s','tab','p'].forEach(key=>route.params.delete(key));query?route.params.set('q',query):route.params.delete('q');
        history.replaceState(null,'',url(route.page,'',Object.fromEntries(route.params)));
        updateResults();
      },140);
    });
    main.addEventListener('click',event=>{
      const button=event.target.closest('button');if(!button)return;
      if(button.id==='retry-codex'){
        render();
        main.focus({preventScroll:true});
        return;
      }
      if(button.id==='clear-search'){
        clearTimeout(searchTimer);const input=document.getElementById('codex-search');input.value='';route.id='';['q','s','tab','p'].forEach(key=>route.params.delete(key));history.replaceState(null,'',url(route.page,'',Object.fromEntries(route.params)));updateResults();input.focus();
      }
      if(button.id==='reset-search')location.hash=route.page;
      if(button.dataset.font){preferences.font=Math.max(100,Math.min(120,preferences.font+Number(button.dataset.font)));persist();applyPreferences();}
    });
    main.addEventListener('change',event=>{
      if(event.target.id!=='threat-filter')return;
      const params=new URLSearchParams(route.params);params.delete('p');event.target.value?params.set('threat',event.target.value):params.delete('threat');
      location.hash=url('bestiaire','',Object.fromEntries(params));
    });
    main.addEventListener('submit',event=>{
      if(event.target.id!=='settings')return;event.preventDefault();
      preferences.motion=document.getElementById('ambient').checked;
      preferences.font=Number(document.getElementById('font').value);
      const stored=persist();applyPreferences();document.getElementById('settings-status').textContent=stored?'Préférences enregistrées.':'Préférences appliquées pour cette session ; le navigateur refuse le stockage local.';
    });
    if (standalone) {
      window.ForgeCodexView = render;
    } else {
      window.addEventListener('hashchange',()=>{render();if(!route.params.has('s'))main.focus({preventScroll:true});});
      render();
    }
  }
  return {mount, publicPages};
});

// Local, procedural portrait. Each section of the disc follows the previous
// one with a delay, with greater displacement at the tips.
if (typeof window !== 'undefined') customElements.define('dune-ray',class extends HTMLElement {
  connectedCallback() {
    const canvas=document.createElement('canvas'), c=canvas.getContext('2d');
    if (!c) return;
    canvas.setAttribute('role','img');
    canvas.setAttribute('aria-label','Raie des dunes aux nageoires lumineuses, ambre et turquoise');
    const button=document.createElement('button');
    button.type='button';
    this.replaceChildren(canvas,button);
    const motion=matchMedia('(prefers-reduced-motion: reduce)');
    let paused=motion.matches, visible=false, frame, last, time=0;
    const tick=now=>{
      if(now-last>=32){
        time+=Math.min(60,now-last)/1000;
        last=now;
        drawRay(c,time);
      }
      frame=requestAnimationFrame(tick);
    };
    const sync=()=>{
      cancelAnimationFrame(frame);
      button.textContent=paused?'Animer':'Pause';
      if(visible && !paused && !document.hidden){
        last=performance.now();
        frame=requestAnimationFrame(tick);
      }
    };
    button.onclick=()=>{paused=!paused;sync();};
    const preference=()=>{paused=motion.matches;sync();};
    const view=new IntersectionObserver(([entry])=>{visible=entry.isIntersecting;sync();});
    const size=new ResizeObserver(()=>{
      canvas.width=Math.min(1440,Math.round(canvas.clientWidth*devicePixelRatio));
      canvas.height=Math.round(canvas.width*.8);
      if(canvas.width) drawRay(c,time);
    });
    view.observe(this);
    size.observe(canvas);
    motion.addEventListener('change',preference);
    document.addEventListener('visibilitychange',sync);
    this.dispose=()=>{
      visible=false;
      cancelAnimationFrame(frame);
      view.disconnect();
      size.disconnect();
      motion.removeEventListener('change',preference);
      document.removeEventListener('visibilitychange',sync);
    };
  }
  disconnectedCallback(){this.dispose?.();}
});

function drawRay(c,t){
  const {sin,cos,abs,PI}=Math, scale=c.canvas.width/600;
  c.setTransform(scale,0,0,scale,0,0);
  c.globalCompositeOperation='source-over';
  const sea=c.createRadialGradient(225,0,5,280,140,410);
  sea.addColorStop(0,'#155063');
  sea.addColorStop(.52,'#072338');
  sea.addColorStop(1,'#030915');
  c.fillStyle=sea;
  c.fillRect(0,0,600,480);
  c.globalCompositeOperation='lighter';
  function glow(x,y,r,color){
    const g=c.createRadialGradient(x,y,0,x,y,r);
    g.addColorStop(0,color);
    g.addColorStop(1,'transparent');
    c.fillStyle=g;
    c.fillRect(x-r,y-r,2*r,2*r);
  }
  for(let i=0;i<8;i++){
    c.save();
    c.transform(1,0,-.46+.1*sin(t*.4+i),1,100+i*43,0);
    const beam=c.createLinearGradient(0,0,0,350);
    beam.addColorStop(0,'#52dfff0b');
    beam.addColorStop(1,'transparent');
    c.fillStyle=beam;
    c.fillRect(0,0,8+i*i,350);
    c.restore();
  }
  for(let i=1;i<200;i++){
    const x=(i*373.3)%600+9*sin(i+t*.42), y=480-(i*79.7+t*(3+i%9))%480;
    c.fillStyle='rgba(177,239,255,'+(.34+.27*sin(i*7+t))+')';
    c.fillRect(x,y,i%3*.65+.4,1.3);
    if(i%13===0) glow(x,y,5,'#91ffff60');
  }
  c.save();
  c.translate(295+9*sin(t*.7),219+12*sin(t*1.35));
  c.rotate(-.25+.07*sin(t*.8));
  const phase=t*1.85;
  function disc(u,v){
    const wing=abs(u), span=14+230*sin(PI*v)**1.65;
    const lift=sin(phase-3.5*v-1.6*wing);
    return [span*u*(1-.12*wing*lift*lift),
      -110+217*v+wing*wing*sin(PI*v)*(66*lift+21*cos(4*v))-24*(1-wing)**3*sin(PI*v)-5*cos(u*PI)*(1-v)];
  }
  function thread(point,color,width,count=54){
    c.beginPath();
    for(let i=0;i<=count;i++) c.lineTo(...point(i/count));
    c.lineWidth=width;
    c.strokeStyle=color;
    c.stroke();
  }
  glow(0,-12,146,'#ff912a42');
  for(let i=-8;i<=8;i++){
    thread(v=>[i*(1-v*.85)+v*(102*sin(phase*.6-5*v)+61),
      100+v*113+12*v*sin(phase-7*v)],'#ffb25958',.85);
  }
  for(let i=-54;i<=54;i++){
    const u=i/54, color=abs(u)>.76?'#45eaff':'#ffae46';
    thread(v=>disc(u,v),color+'09',7);
    thread(v=>disc(u,v),color+(i%6?'42':'ad'),i%6 ? .65 : 1.15);
    const [x,y]=disc(u,(t*.19+(i+55)*.618)%1);
    glow(x,y,6,'#ffd67a66');
    c.fillStyle='#ffedbd';
    c.fillRect(x,y,1.45,1.45);
  }
  for(let i=0;i<=56;i++) thread(u=>disc(2*u-1,i/56),i%7?'#ffc57928':'#ffe6b666',.7);
  for(const side of [-1,1]){
    const edge=v=>disc(side,v);
    for(const [w,color] of [[16,'#27ddff12'],[6,'#4defff32'],[1.6,'#a9ffffdf']])
      thread(edge,color,w,100);
    for(let i=0;i<135;i++){
      const [x,y]=edge((i*.618+t*.13)%1);
      c.fillStyle='#afffffaa';
      c.fillRect(x+5*sin(i*17+t),y+5*cos(i*23+t),1.6,1.6);
    }
    const [x,y]=disc(.23*side,.22);
    glow(x,y,16,'#ffac29');
    glow(x,y,6,'#fffacf');
    c.fillStyle='#fff9df';
    c.beginPath();
    c.ellipse(x,y,3,5,side*.4,0,PI*2);
    c.fill();
  }
  c.restore();
}
