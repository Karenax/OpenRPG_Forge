import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const script = readFileSync(new URL('./desktop.js', import.meta.url), 'utf8');
class Element {
  constructor(tag, doc) { this.tagName = tag.toUpperCase(); this.doc = doc; this.children = []; this.parent = null; this.listeners = {}; this.attrs = {}; this._text = ''; this._html = ''; this.value = ''; this.disabled = false; this.selected = false; this.dataset = {}; this.style = {setProperty(name,value){this[name]=value;}}; this.classList = {remove() {}}; }
  set disabled(value) {
    this._disabled = value;
    if (value && this.doc.activeElement === this) this.doc.activeElement = this.doc.body;
  }
  get disabled() { return this._disabled; }
  set textContent(value) { this.textWrites = (this.textWrites ?? 0) + 1; this._text = String(value); this.children = []; }
  get textContent() { return this._text + this.children.map(child => child.textContent).join(''); }
  set innerHTML(value) {
    this._html = String(value);
    if (this.tagName === 'DIALOG') {
      for (const name of ['launcher-exit-cancel','launcher-exit-confirm','launcher-exit-error']) { const child = new Element('button', this.doc); child.id = name; this.append(child); }
    }
  }
  get innerHTML() { return this._html; }
  setAttribute(name,value) { this.attrs[name] = String(value); }
  removeAttribute(name) { delete this.attrs[name]; }
  append(...children) { for (const child of children) { child.parent = this; this.children.push(child); } }
  prepend(child) { child.parent = this; this.children.unshift(child); }
  replaceChildren(...children) {
    const active = this.doc.activeElement;
    for (const child of this.children) child.parent = null;
    this.children = []; this._text = '';
    this.append(...children);
    // A browser moves the focus to the body when the focused subtree is removed.
    if (active && active !== this.doc.body && !active.isConnected) this.doc.activeElement = this.doc.body;
  }
  addEventListener(name, fn) { (this.listeners[name] ||= []).push(fn); }
  fire(name, event = {}) { for (const fn of this.listeners[name] || []) fn({target:this, ...event}); }
  querySelectorAll(selector) { const found=[]; const visit=node=>{ for (const child of node.children) { if (selector === 'button' && child.tagName === 'BUTTON') found.push(child); visit(child); } }; visit(this); return found; }
  querySelector(selector) { const id=selector.startsWith('#') ? selector.slice(1) : ''; return this.find(node=>node.id===id); }
  find(predicate) { if (predicate(this)) return this; for (const child of this.children) { const match=child.find(predicate); if(match) return match; } return null; }
  closest(tag) { return this.tagName === tag.toUpperCase() ? this : this.parent?.closest(tag) || null; }
  get isConnected() { let node=this; while(node.parent) node=node.parent; return node===this.doc.body || node===this.doc.head; }
  get options() { return this.children.filter(child => child.tagName === 'OPTION'); }
  get selectedIndex() { const chosen=this.children.findIndex(child=>child.selected); return chosen < 0 ? 0 : chosen; }
  set selectedIndex(value) { this.children.forEach((child,index)=>child.selected=index===value); }
  focus() { this.doc.activeElement=this; } showModal() { this.open=true; } close() { this.open=false; }
}
function environment(invoke, standalone=true, installer=false) {
  const doc={ documentElement:{dataset:{forgeLauncher:standalone?'standalone':undefined}}, listeners:{}, activeElement:null, title:'Jeu' };
  doc.hasFocus=()=>true;
  doc.createElement=tag=>new Element(tag,doc); doc.head=doc.createElement('head'); doc.body=doc.createElement('body');
  doc.addEventListener=(name,fn)=>(doc.listeners[name] ||= []).push(fn);
  doc.getElementById=id=>doc.body.find(node=>node.id===id);
  doc.querySelector=selector=>selector==='#main [role="status"]'?doc.getElementById('initial-status'):null;
  const nav=doc.createElement('nav'); nav.className='main-nav';
  for(const hash of ['#accueil','#aventures','#multijoueur','#reglages']) { const link=doc.createElement('a'); link.hash=hash; nav.append(link); }
  doc.querySelectorAll=selector=>selector==='.main-nav a'?nav.children:[];
  const brand=doc.createElement('span'); brand.id='launcher-brand';
  const main=doc.createElement('main'); main.id='main';
  const footer=doc.createElement('span'); footer.id='launcher-footer';
  const announcer=doc.createElement('div'); announcer.id='announcer';
  doc.body.append(brand,nav,main,footer,announcer);
  const location={hash:''}; const events={}; const timers=[];
  const dispatch=(name,args)=> !installer && args?.command?.kind==='installer-status'
    ? Promise.resolve({kind:'not-installer'}) : invoke(name,args);
  const window={__TAURI__:{core:{invoke:dispatch}}, addEventListener:(name,fn)=>(events[name] ||= []).push(fn)};
  const context={window,document:doc,location,console,queueMicrotask,WeakMap,WeakSet,Object,String,Error,
    setTimeout:(fn,delay)=>{timers.push({fn,delay}); return timers.length;}};
  runInNewContext(script,context);
  return {doc,window,location,main,timers,fireHash(){for(const fn of events.hashchange||[])fn();},
    runTimer(delay){
      const index=delay===undefined?0:timers.findIndex(timer=>timer.delay===delay);
      assert.ok(index>=0,'expected a scheduled observation');
      const [timer]=timers.splice(index,1); timer.fn();
    }};
}
const flush=()=>new Promise(resolve=>setImmediate(resolve));
const unsafeText='<img src=x onerror=alert(1)>';
const first={module_id:'module-1',area_id:'area-1'};
const second={module_id:'module-1',area_id:'area-2'};
const saveHash='a'.repeat(64);
const game={game_id:'project-1',title:unsafeText,summary:'Deux cartes',entry:first,modules:[{name:'Module',version:'1',zones:[{name:'Port',selection:first,resume:{status:'absent'},pending_resume:false},{name:'Crique',selection:second,resume:{status:'absent'},pending_resume:false}]}]};
const styled=environment(async (_name,{command})=>command.kind==='game-view'
  ? {kind:'game-view',runtime_connected:true,game:{...game,menu_design:{
      title:'',accent:[244,194,71],width_percent:100,show_art:true,
      parts:{new:{version:1,offset:[-12,31],size:[120,85],layer:3,tint:[37,126,180]}}
    }}}
  : {kind:'not-installer'});
await flush();
const actionStyle=styled.doc.getElementById('launcher-new-game').style;
assert.equal(actionStyle.transform,'translate(-1.2vw,3.1vh) scale(1.2,0.85)');
assert.equal(actionStyle.zIndex,'3');
assert.equal(actionStyle.color,'rgb(37,126,180)');
assert.equal(styled.doc.getElementById('launcher-continue').style.transform,undefined);
const part2 = details => ({version:2, offset:[0,0], size:[100,100], layer:0, ...details});
const menuV2 = {title:'', accent:[244,194,71], width_percent:100, show_art:true, parts:{
  title:part2({caption:'La traversée', rotation:-5}),
  summary:part2({caption:unsafeText, opacity:78}),
  refresh:part2({caption:'Réexaminer', font_percent:115}),
  compass:part2({rotation:15, opacity:42, shadow:true, tint:[200,150,20], layer:2}),
  'new-caption':part2({caption:'Embarquer', rotation:4, opacity:85, shadow:true, font_percent:125}),
  'new-icon':part2({icon:0, offset:[13,-24], rotation:-25, opacity:55, font_percent:140}),
  'resume-caption':part2({caption:'Poursuivre'}),
  'resume-icon':part2({icon:15}),
  'load-caption':part2({caption:'Ouvrir une sauvegarde'}),
  'multiplayer-caption':part2({caption:'Équipage'}),
  'settings-caption':part2({caption:'Préférences'}),
  'quit-caption':part2({caption:'Partir'}),
  'settings-icon':{version:1, offset:[5,0], size:[120,120], layer:3, tint:[10,90,120]},
}};
const v2Requests=[];
const v2=environment(async (_name,{command})=>{
  v2Requests.push(command.kind);
  if(command.kind==='game-view') return {kind:'game-view',runtime_connected:true,
    game:{...game,summary:'',local_cooperative:true,menu_design:menuV2}};
  return {kind:'launch-started',process_id:7,launch_id:1};
});
await flush();
const homeControl = id => v2.doc.getElementById('launcher-' + id);
const panelV2 = v2.main.find(node=>node.className?.includes('voyage-home'));
assert.equal(panelV2.style['--rose-transform'],'translate(0vw,0vh) rotate(15deg) scale(1,1)');
assert.equal(panelV2.style['--rose-layer'],'2');
assert.equal(panelV2.style['--rose-opacity'],'0.42');
assert.equal(panelV2.style['--rose-color'],'rgb(200,150,20)');
assert.ok(panelV2.style['--rose-shadow']);
assert.equal(panelV2.find(node=>node.tagName==='H1').textContent,'La traversée');
const summaryV2 = panelV2.find(node=>node.className==='game-summary');
assert.equal(summaryV2.textContent,unsafeText);
assert.equal(summaryV2.innerHTML,'');
assert.equal(summaryV2.style.opacity,'0.78');
assert.equal(v2.doc.getElementById('refresh-game').textContent,'Réexaminer');
for (const [id,label] of Object.entries({'new-game':'Embarquer',continue:'Poursuivre',
  load:'Ouvrir une sauvegarde',multiplayer:'Équipage',settings:'Préférences',quit:'Partir'})) {
  const command = homeControl(id);
  assert.equal(command.textContent,label);
  assert.equal(command.children.length,2);
  assert.ok(command.children.every(child=>child.tagName==='SPAN' && !('tabindex' in child.attrs)));
  assert.equal(command.children[0].attrs['aria-hidden'],'true');
}
assert.equal(homeControl('continue').hidden,true);
assert.equal(homeControl('continue').children[0].attrs['data-glyph'],'✉');
assert.equal(homeControl('settings').children[0].style.color,'rgb(10,90,120)');
const [actionIcon,actionCaption] = homeControl('new-game').children;
assert.equal(actionIcon.attrs['data-glyph'],'➤');
assert.equal(actionIcon.style.transform,'translate(1.3vw,-2.4vh) rotate(-25deg) scale(1,1)');
assert.equal(actionIcon.style.opacity,'0.55');
assert.equal(actionIcon.style['--part-font'],'1.4');
assert.equal(actionCaption.style.opacity,'0.85');
assert.equal(actionCaption.style['--part-font'],'1.25');
assert.ok(actionCaption.style.textShadow);
assert.equal(homeControl('new-game').style.transform,undefined);
v2.main.fire('click',{target:actionIcon});
await flush();
assert.equal(v2Requests.filter(kind=>kind==='request-entry-launch').length,1);
const plainMenu = environment(async()=>({kind:'game-view',runtime_connected:true,
  game:{...game,menu_design:{...menuV2,show_art:false}}}));
await flush();
assert.equal(plainMenu.main.find(node=>node.className==='menu-symbol'),null);
assert.equal(plainMenu.doc.getElementById('launcher-new-game').textContent,'Embarquer');
console.log('PASS menu V1/V2: independent captions, icons, compass and single action targets');
const png = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=';
const part3 = details => part2({version:3, ...details});
const menuV3 = {...menuV2, parts:{
  logo:part3({picture:png}),
  compass:part3({picture:png, motion:3, amplitude:22, period_ms:1920}),
  summary:part3({hidden:true}),
  new:part3({hover:[23,198,45],motion:1,amplitude:5,period_ms:600}),
  'new-caption':part3({caption:'Explorer',font:3,font_percent:110,rotation:3}),
  'new-icon':part3({picture:png,hover:[10,20,30]}),
  'load-icon':part3({hidden:true}),
  'quit-icon':part3({icon:13}),
  'custom-1':part3({custom:1,caption:unsafeText,offset:[200,-17],font:2,group:12}),
  'custom-64':part3({custom:2,picture:png,motion:2,amplitude:18,period_ms:800,group:12}),
  'custom-9':part3({custom:1,caption:'Masqué',hidden:true}),
  'custom-10':part3({custom:2,picture:'https://example.invalid/icon.png'}),
  'custom-11':part3({custom:2,picture:'data:image/svg+xml;base64,AAAA'}),
  'custom-65':part3({custom:1,caption:'Hors limite'}),
}};
const v3 = environment(async()=>({kind:'game-view',runtime_connected:true,game:{...game,menu_design:menuV3}}));
await flush();
const mainV3 = v3.main.find(node=>node.className?.includes('voyage-home'));
assert.equal(mainV3.find(node=>node.className==='game-summary'),null);
assert.equal(mainV3.find(node=>node.className==='game-presentation-logo').src,png);
assert.equal(mainV3.style['--rose-picture'],`url("${png}")`);
assert.equal(mainV3.style['--rose-motion'],'menu-sway');
assert.equal(mainV3.style['--rose-period'],'1920ms');
const newV3 = v3.doc.getElementById('launcher-new-game');
assert.equal(newV3.textContent,'Explorer');
assert.equal(newV3.style['--part-motion'],'menu-breathe');
assert.equal(newV3.style['--part-hover'],'rgb(23,198,45)');
assert.equal(newV3.children[0].children[0].src,png);
assert.equal(newV3.children[1].style.fontFamily,'Consolas, monospace');
assert.equal(v3.doc.getElementById('launcher-load').children.length,1);
assert.equal(v3.doc.getElementById('launcher-quit').children[0].attrs['data-glyph'],'⚔');
const layers = v3.main.children.filter(node=>node.className==='menu-decoration');
assert.equal(layers.length,2);
assert.equal(layers[0].textContent,unsafeText);
assert.equal(layers[0].innerHTML,'');
assert.equal(layers[0].style.position,'fixed');
assert.equal(layers[0].style.transform,'translate(-50%,-50%) translate(20vw,-1.7vh) scale(1,1)');
assert.equal(layers[1].tagName,'IMG');
assert.equal(layers[1].src,png);
assert.equal(layers[1].style['--part-motion'],'menu-float');
assert.equal(layers[1].style['--part-amplitude'],'18');
v3.location.hash='#reglages'; v3.fireHash();
assert.equal(v3.main.find(node=>node.className==='menu-decoration'),null);
console.log('PASS menu V3: visibility, fonts, motion, hover, local PNG and custom layers');
const requests=[];
let launchId=0;
const env=environment(async (_name,{command})=>{
  requests.push(command);
  if (command.kind==='game-view') return {kind:'game-view',runtime_connected:true,game};
  if (command.kind==='game-status') return {kind:'game-status',launch_id:command.launch_id,status:{state:'exited',success:true,exit_code:0}};
  return {kind:'launch-started',process_id:7,launch_id:++launchId};
});
await flush();
assert.equal(env.doc.getElementById('launcher-brand').textContent,unsafeText);
assert.equal(env.main.find(node=>node.tagName==='H1').textContent,unsafeText);
assert.equal(env.main.find(node=>node.tagName==='H1').innerHTML,'');
assert.ok(env.doc.querySelectorAll('.main-nav a').find(link=>link.hash==='#multijoueur').hidden);
assert.equal(env.doc.getElementById('launcher-continue').disabled, true);
assert.equal(env.doc.getElementById('launcher-load').href, '#aventures');
assert.equal(env.doc.getElementById('launcher-quit').attrs['aria-controls'], 'launcher-exit-dialog');
assert.ok(!env.doc.getElementById('launcher-multiplayer'));
let buttons=env.main.querySelectorAll('button'); assert.equal(buttons.length,3);
env.main.fire('click',{target:buttons[0]}); await flush();
assert.equal(requests.at(-1).kind,'request-entry-launch');
assert.equal(requests.at(-1).selection.area_id,'area-1');
env.runTimer(); await flush();
env.location.hash='#aventures'; env.fireHash();
const select=env.main.find(node=>node.tagName==='SELECT'); assert.equal(select.children[1].textContent,'Crique'); select.selectedIndex=1;
buttons=env.main.querySelectorAll('button'); env.main.fire('click',{target:buttons.find(button=>button.textContent==='Jouer cette carte')}); await flush();
assert.equal(requests.at(-1).kind,'request-module-launch'); assert.equal(requests.at(-1).selection.area_id,'area-2');
env.location.hash='#reglages'; env.fireHash();
assert.match(env.main.textContent,/réglages graphiques avec F2/);
assert.match(env.main.textContent,/F11 change le mode d’affichage/);
assert.match(env.main.textContent,/F3 ouvre les préférences de son, de sous-titres, de caméra et de commandes/);
assert.doesNotMatch(env.main.textContent,/ne sont pas encore appliqués/);
const failures=environment(async()=>({kind:'rejected',reason:'archive endommagée'})); await flush();
assert.match(failures.main.textContent,/indisponible/); assert.match(failures.main.textContent,/archive endommagée/);
assert.equal(failures.main.find(node=>node.tagName==='P' && node.attrs.role==='alert')!==null,true);
const legacy=environment(async()=>{throw new Error('unexpected');},false); assert.ok(legacy.window.ForgeDesktop);
const rollbackCommands=[];
let rollbackResult={kind:'rollback-prepared',available:true};
let rollbackApply={kind:'rejected',reason:'installation modifiée'};
const rollback=environment(async (_name,{command})=>{
  rollbackCommands.push(command.kind);
  if(command.kind==='game-view') return {kind:'game-view',runtime_connected:true,game:structuredClone(game)};
  if(command.kind==='prepare-rollback') return rollbackResult;
  if(command.kind==='apply-rollback') return rollbackApply;
  throw new Error('unexpected');
});
await flush(); rollback.location.hash='#reglages'; rollback.fireHash();
const clickRollback=label=>rollback.main.querySelectorAll('button').find(node=>node.textContent===label).fire('click');
clickRollback('Restaurer la version précédente'); await flush();
assert.match(rollback.main.textContent,/sauvegardes seront conservées/);
assert.equal(rollback.doc.activeElement.textContent,'Annuler');
assert.equal(rollbackCommands.includes('apply-rollback'),false);
clickRollback('Annuler');
assert.equal(rollback.doc.activeElement.id,'restore-previous');
assert.equal(rollbackCommands.includes('apply-rollback'),false);
clickRollback('Restaurer la version précédente'); await flush();
clickRollback('Restaurer'); await flush();
assert.match(rollback.main.textContent,/installation modifiée/);
assert.ok(rollback.main.find(node=>node.attrs.role==='alert'));
assert.equal(rollback.doc.activeElement.attrs.role,'alert');
rollbackResult={kind:'rollback-prepared',available:false};
clickRollback('Restaurer la version précédente'); await flush();
assert.match(rollback.main.textContent,/Aucune version précédente/);
rollbackResult={kind:'rollback-prepared',available:true}; rollbackApply={kind:'rollback-completed'};
clickRollback('Restaurer la version précédente'); await flush(); clickRollback('Restaurer'); await flush();
assert.match(rollback.main.textContent,/Fermez et rouvrez le lanceur/);
assert.equal(rollback.doc.activeElement.tagName,'H1');
assert.equal(rollback.main.querySelectorAll('button').length,0);
const cooperativeCalls = [];
const invite = '127.0.0.1:4100~1234567890abcdef1234567890abcdef';
const server = {
  simulation: {
    online: [true, false],
    uptime_seconds: 66,
    ticks_per_second: 60,
    step_p95_us: 1200,
    step_p99_us: 1700,
    missed_deadlines: 2,
    saving: false,
    last_save_ago_seconds: 5,
  },
  resources: {cpu_percent_one_core: 4.2, resident_bytes: 39_000_000, campaign_free_bytes: null},
};
let cooperativeClosed = false;
const cooperative = environment(async (_name, {command}) => {
  cooperativeCalls.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false, stopping:false, message:cooperativeClosed ? 'Partie fermée. Campagne enregistrée.' : ''};
  if (command.kind === 'host-local-cooperative') return {kind:'cooperative-status', hosted:true, stopping:false, message:'Partie ouverte sur ce PC.', invitation:invite, server};
  if (command.kind === 'join-local-cooperative') return {kind:'rejected', reason:'Code invalide.'};
  if (command.kind === 'play-local-cooperative') return {kind:'launch-started', launch_id:1};
  if (command.kind === 'stop-local-cooperative') {
    cooperativeClosed = true;
    return {kind:'cooperative-status', hosted:true, stopping:true, message:'Enregistrement…'};
  }
  throw new Error('unexpected');
});
await flush();
assert.equal(cooperative.doc.querySelectorAll('.main-nav a').find(link=>link.hash==='#multijoueur').hidden,false);
assert.ok(cooperative.main.querySelectorAll('button').some(button=>button.textContent==='Jouer en solo'));
cooperative.location.hash='#multijoueur'; cooperative.fireHash(); await flush();
const coopControl = label => cooperative.main.querySelectorAll('button').find(control=>control.textContent===label);
const serverPanel = cooperative.doc.getElementById('cooperative-server-heading').parent;
assert.equal(serverPanel.hidden,true);
assert.equal(coopControl('Héberger').disabled,false);
coopControl('Héberger').fire('click'); await flush();
assert.equal(serverPanel.hidden,false);
assert.equal(cooperative.doc.getElementById('cooperative-players').textContent,'1 / 2');
assert.equal(cooperative.doc.getElementById('cooperative-cpu').textContent,'4,2 % d’un cœur logique');
assert.equal(cooperative.doc.getElementById('cooperative-step').textContent,'1,2 / 1,7 ms');
assert.equal(cooperative.doc.getElementById('cooperative-disk').textContent,'Indisponible');
assert.equal(cooperative.doc.getElementById('cooperative-rtt').textContent,'Indisponible');
assert.equal(cooperative.doc.getElementById('cooperative-save').textContent,'Il y a 5 s');
assert.equal(cooperative.doc.getElementById('cooperative-uptime').textContent,'1 min 6 s');
assert.deepEqual(serverPanel.dataset,{});
assert.equal(serverPanel.attrs['aria-description'],undefined);
assert.equal(cooperative.doc.getElementById('cooperative-timing-diagnostic').hidden,true);
assert.equal(cooperative.doc.getElementById('cooperative-host-code').value,invite);
assert.equal(coopControl('Jouer dans ma partie').hidden,false);
const guestInput = cooperative.doc.getElementById('cooperative-join-address');
assert.equal(cooperative.doc.getElementById('cooperative-join-code').type,'password');
guestInput.value='mauvais code';
cooperative.main.find(node=>node.tagName==='FORM').fire('submit',{preventDefault(){}});
await flush();
assert.equal(cooperativeCalls.at(-1).kind,'join-local-cooperative');
assert.equal(cooperative.doc.getElementById('cooperative-join-error').textContent,'Code invalide.');
assert.equal(cooperative.doc.getElementById('cooperative-host-error').textContent,'');
coopControl('Jouer dans ma partie').fire('click'); await flush();
coopControl('Fermer la partie').fire('click'); await flush();
assert.equal(coopControl('Fermer la partie').disabled,true);
assert.equal(cooperative.doc.getElementById('cooperative-host-code').value,'');
assert.equal(cooperative.doc.getElementById('cooperative-status').textContent,'Enregistrement… Lancement demandé.');
assert.equal(cooperative.doc.getElementById('cooperative-players').textContent,'Indisponible');
assert.deepEqual(serverPanel.dataset,{});
assert.equal(serverPanel.attrs['aria-description'],undefined);
cooperative.runTimer(); await flush();
assert.equal(serverPanel.hidden,true);
assert.equal(cooperative.doc.getElementById('cooperative-status').textContent,'Partie fermée. Campagne enregistrée. Lancement demandé.');

const lanCode = 'fq1~192.168.1.20:4100~1234567890abcdef1234567890abcdef~' + '30'.repeat(300);
const shortAddress = '192.168.1.20:4100#' + 'x'.repeat(44);
const chosenCode = '  Rivage # marée 🐟  ';
const lanCalls = [];
let refuseGuest;
const lanServer = {
  ...server,
  simulation_sampled_at_ms: 1_766_450_000_123,
  timing_diagnostics: true,
  simulation: {...server.simulation, network: {
    worst_rtt_us:26_400, receive_bits_per_second:45_200, send_bits_per_second:null, loss_percent:0,
  }},
  resources: {...server.resources, cpu_interval:{start_ms:1_766_449_999_900, end_ms:1_766_450_000_900}},
};
const lan = environment(async (_name, {command}) => {
  lanCalls.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false};
  if (command.kind === 'host-network-cooperative') return {kind:'cooperative-status', hosted:true, invitation:shortAddress, custom_code:true, server:lanServer};
  if (command.kind === 'join-local-cooperative' && command.invitation === 'adresse-invalide-essai') {
    return {kind:'rejected', reason:'Code d’invitation invalide.'};
  }
  if (command.kind === 'join-local-cooperative' && command.invitation === shortAddress && command.code !== chosenCode) {
    return new Promise(resolve => { refuseGuest = () => resolve({kind:'rejected', reason:'Invitation refusée.'}); });
  }
  if (command.kind === 'join-local-cooperative') return {kind:'launch-started', launch_id:2};
  throw new Error('unexpected');
});
await flush();
lan.location.hash='#multijoueur'; lan.fireHash(); await flush();
const lanScope = lan.doc.getElementById('cooperative-host-scope');
const lanAddress = lan.doc.getElementById('cooperative-host-address');
assert.equal(lanAddress.parent.hidden,true);
lanScope.value='lan'; lanScope.fire('change');
assert.equal(lanAddress.parent.hidden,false);
lan.main.querySelectorAll('button').find(control=>control.textContent==='Héberger').fire('click');
assert.equal(lan.doc.activeElement,lanAddress);
const hostError = lan.doc.getElementById('cooperative-host-error');
const joinError = lan.doc.getElementById('cooperative-join-error');
assert.equal(hostError.attrs.role,'alert');
assert.match(hostError.textContent,/Indiquez l’adresse IPv4/);
assert.match(lanAddress.attrs['aria-describedby'],/cooperative-host-error/);
assert.equal(joinError.textContent,'');
lan.doc.getElementById('cooperative-chosen-code').value=chosenCode;
lanAddress.value='192.168.1.20'; lanAddress.fire('keydown',{key:'Enter'}); await flush();
assert.equal(lanCalls.at(-1).kind,'host-network-cooperative');
assert.equal(lan.doc.activeElement.textContent,'Jouer dans ma partie');
assert.equal(lanCalls.at(-1).address,'192.168.1.20');
assert.equal(lanCalls.at(-1).code,chosenCode);
assert.equal(lan.doc.getElementById('cooperative-host-code').value,shortAddress);
const lanPanel = lan.doc.getElementById('cooperative-server');
assert.equal(lanPanel.dataset.simulationSampledAtMs,'1766450000123');
assert.equal(lanPanel.dataset.cpuIntervalStartMs,'1766449999900');
assert.equal(lanPanel.dataset.cpuIntervalEndMs,'1766450000900');
assert.equal(lanPanel.attrs['aria-description'],
  'simulation_sampled_at_ms=1766450000123;cpu_interval_start_ms=1766449999900;cpu_interval_end_ms=1766450000900');
const timingDiagnostic = lan.doc.getElementById('cooperative-timing-diagnostic');
assert.equal(timingDiagnostic.hidden,false);
assert.equal(timingDiagnostic.textContent,lanPanel.attrs['aria-description']);
assert.ok(lan.main.querySelectorAll('button').some(control=>control.textContent==='Copier l’adresse'));
assert.equal(lan.doc.getElementById('cooperative-rtt').textContent,'26,4 ms');
assert.equal(lan.doc.getElementById('cooperative-receive').textContent,'45,2 kbit/s');
assert.equal(lan.doc.getElementById('cooperative-send').textContent,'Indisponible');
assert.equal(lan.doc.getElementById('cooperative-loss').textContent,'0 %');
const lanInvite = lan.doc.getElementById('cooperative-join-address');
assert.ok(lanInvite.maxLength > lanCode.length);
assert.equal(joinError.attrs.role,'alert');
assert.equal(joinError.parent,lanInvite.parent);
assert.equal(lanInvite.attrs['aria-describedby'],joinError.id);
const lanJoinForm = lan.main.find(node=>node.tagName==='FORM');
const lanGuestCode = lan.doc.getElementById('cooperative-join-code');
const joinButton = lanJoinForm.querySelectorAll('button').find(control=>control.textContent==='Rejoindre');
assert.equal(lanGuestCode.attrs['aria-describedby'],joinError.id);
lanInvite.value='adresse-invalide-essai';
lanGuestCode.focus();
lanJoinForm.fire('submit',{preventDefault(){}});
await flush();
assert.equal(joinError.textContent,'Code d’invitation invalide.');
assert.equal(hostError.textContent,'');
assert.equal(joinButton.disabled,false);
assert.ok(lan.doc.activeElement === lanInvite);

async function refuseFromButton(duringRequest = () => {}, keptCode = 'essai-invalide') {
  lanInvite.value = shortAddress;
  lanGuestCode.value = 'essai-invalide';
  joinButton.focus();
  lanJoinForm.fire('submit',{preventDefault(){}});
  assert.ok(joinButton.disabled && lan.doc.activeElement === lan.doc.body);
  duringRequest();
  refuseGuest();
  refuseGuest = null;
  await flush();
  assert.equal(joinButton.disabled,false);
  assert.equal(joinError.textContent,'Invitation refusée.');
  assert.equal(lanInvite.value,shortAddress);
  assert.equal(lanGuestCode.value,keptCode);
}
await refuseFromButton();
assert.ok(lan.doc.activeElement === lanGuestCode);
assert.equal(lanInvite.value,shortAddress);
await refuseFromButton(() => lanInvite.focus());
assert.ok(lan.doc.activeElement === lanInvite);
await refuseFromButton(() => { lanGuestCode.value = 'nouvelle saisie'; }, 'nouvelle saisie');
assert.ok(lan.doc.activeElement === lan.doc.body);
const lanExit = lan.doc.getElementById('launcher-exit-dialog');
await refuseFromButton(() => lanExit.showModal());
assert.ok(lan.doc.activeElement === lan.doc.body);
lanExit.close();
await refuseFromButton(() => { lan.doc.hasFocus = () => false; });
assert.ok(lan.doc.activeElement === lan.doc.body);
lan.doc.hasFocus = () => true;
lanGuestCode.value=chosenCode;
lanJoinForm.fire('submit',{preventDefault(){}});
await flush();
assert.equal(lanCalls.at(-1).invitation,shortAddress);
assert.equal(lanCalls.at(-1).code,chosenCode);
assert.equal(joinError.textContent,'');

// A successful reply for a detached panel must not move focus into its replacement.
const staleHost = environment(async (_name, {command}) => {
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false};
  if (command.kind === 'host-local-cooperative') return {kind:'cooperative-status', hosted:true};
  throw new Error('unexpected');
});
await flush();
staleHost.location.hash='#multijoueur'; staleHost.fireHash(); await flush();
const oldHost = staleHost.main.querySelectorAll('button').find(control=>control.textContent==='Héberger');
oldHost.focus(); oldHost.fire('click');
staleHost.location.hash='#accueil'; staleHost.fireHash();
staleHost.location.hash='#multijoueur'; staleHost.fireHash(); await flush();
assert.ok(!oldHost.isConnected && staleHost.doc.activeElement === staleHost.main);
assert.ok(staleHost.main.querySelectorAll('button').some(control=>control.textContent==='Jouer dans ma partie' && !control.hidden));

// After the guest's own client exits, the useful address comes back in the
// rebuilt form and receives the focus; the chosen code never stays on screen.
const returnAddress = '192.168.1.20:4100#' + 'y'.repeat(44);
const returnCalls = [];
let returnLaunch = 20;
const returning = environment(async (_name, {command}) => {
  returnCalls.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false};
  if (command.kind === 'game-status') return {kind:'game-status', launch_id:command.launch_id, status:{state:'exited', success:true, exit_code:0}};
  return {kind:'launch-started', launch_id:++returnLaunch};
});
await flush();
returning.location.hash='#multijoueur'; returning.fireHash(); await flush();
const submitGuest = address => {
  returning.doc.getElementById('cooperative-join-address').value = address;
  returning.doc.getElementById('cooperative-join-code').value = chosenCode;
  returning.main.querySelectorAll('button').find(control => control.textContent === 'Rejoindre').focus();
  returning.main.find(node => node.tagName === 'FORM').fire('submit', {preventDefault(){}});
};
submitGuest(returnAddress); await flush();
assert.equal(returnCalls.at(-1).kind, 'join-local-cooperative');
assert.equal(returning.doc.getElementById('cooperative-join-code').value, '');
assert.equal(returning.doc.getElementById('cooperative-join-address').value, returnAddress);
assert.ok(returning.doc.activeElement === returning.doc.body);
returning.runTimer(2000); await flush();
const rebuiltAddress = returning.doc.getElementById('cooperative-join-address');
assert.ok(rebuiltAddress);
assert.equal(rebuiltAddress.value, returnAddress);
assert.equal(returning.doc.getElementById('cooperative-join-code').value, '');
assert.ok(returning.doc.activeElement === rebuiltAddress);
assert.equal(returnCalls.filter(command => command.kind === 'game-view').length, 2);

// Leaving the page during the game must not pull the focus back.
submitGuest(returnAddress); await flush();
returning.location.hash='#accueil'; returning.fireHash();
returning.runTimer(2000); await flush();
assert.equal(returning.doc.getElementById('cooperative-join-address'), null);
assert.ok(returning.doc.activeElement === returning.main);
returning.location.hash='#multijoueur'; returning.fireHash(); await flush();
assert.equal(returning.doc.getElementById('cooperative-join-address').value, returnAddress);

// A pasted full code carries the admission key: it is erased, never restored.
submitGuest(lanCode); await flush();
assert.equal(returning.doc.getElementById('cooperative-join-address').value, '');
assert.equal(returning.doc.getElementById('cooperative-join-code').value, '');
returning.runTimer(2000); await flush();
assert.equal(returning.doc.getElementById('cooperative-join-address').value, '');
assert.ok(returning.doc.activeElement === returning.doc.getElementById('cooperative-join-address'));
console.log('PASS UX-24 simulated DOM: host, guest refusal, retry, focus guards, return address');

// LIV-14: a failed host start or guest join must not expose the native
// diagnostic, the English store lock, or a guessed cause.
const rawFailure = 'Error: Os { code: 10048, kind: AddrInUse, message: "Only one usage of each socket address" } marqueur-prive-essai';
const lockFailure = 'document is open for editing in another session';
const lockMessage = 'Cette campagne est déjà ouverte dans une autre session. Fermez l’autre partie ou attendez qu’elle ait fini de s’ouvrir, puis réessayez.';
const exposedDiagnostic = text => /Error:|AddrInUse|Os \{|10048|marqueur-prive-essai/.test(text);
const failedHostCalls = [];
const failedHost = environment(async (_name, {command}) => {
  failedHostCalls.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false, stopping:false};
  if (command.kind.startsWith('host-')) return {kind:'rejected', reason:rawFailure};
  throw new Error('unexpected');
});
await flush();
failedHost.location.hash='#multijoueur'; failedHost.fireHash(); await flush();
const failedScope = failedHost.doc.getElementById('cooperative-host-scope');
const failedAddress = failedHost.doc.getElementById('cooperative-host-address');
const failedPublic = failedHost.doc.getElementById('cooperative-public-address');
const failedPort = failedHost.doc.getElementById('cooperative-host-port');
const failedHostError = failedHost.doc.getElementById('cooperative-host-error');
const openFailedHost = () => failedHost.main.querySelectorAll('button').find(control => control.textContent === 'Héberger');
failedScope.value='internet'; failedScope.fire('change');
failedAddress.value='192.168.1.20';
failedPublic.value='93.184.216.34';
failedPort.value='46080';
openFailedHost().fire('click'); await flush();
assert.equal(failedHostCalls.at(-1).kind,'host-internet-cooperative');
assert.equal(failedHostError.textContent,'La partie n’a pas pu s’ouvrir. Vérifiez l’adresse de ce PC et la connexion réseau, puis réessayez avec un autre port UDP.');
assert.equal(exposedDiagnostic(failedHostError.textContent),false);
assert.equal(failedHostError.textContent.includes('192.168.1.20'),false);
assert.equal(failedHostError.textContent.includes('46080'),false);
failedScope.value='lan'; failedScope.fire('change');
openFailedHost().fire('click'); await flush();
assert.equal(failedHostCalls.at(-1).kind,'host-network-cooperative');
assert.equal(failedHostError.textContent,'La partie n’a pas pu s’ouvrir. Vérifiez l’adresse de ce PC et la connexion au réseau local, puis réessayez.');
assert.equal(exposedDiagnostic(failedHostError.textContent),false);
failedScope.value='computer'; failedScope.fire('change');
openFailedHost().fire('click'); await flush();
assert.equal(failedHostCalls.at(-1).kind,'host-local-cooperative');
assert.equal(failedHostError.textContent,'La partie n’a pas pu s’ouvrir. Vérifiez la version du jeu installé, puis rouvrez le lanceur et réessayez.');
assert.equal(exposedDiagnostic(failedHostError.textContent),false);

let lockAttempts = 0;
const lockedHost = environment(async (_name, {command}) => {
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false, stopping:false};
  if (command.kind === 'host-local-cooperative') {
    lockAttempts += 1;
    return {kind:'rejected',
      reason:lockAttempts === 1 ? lockFailure : `Error: "${lockFailure}"`};
  }
  throw new Error('unexpected');
});
await flush();
lockedHost.location.hash='#multijoueur'; lockedHost.fireHash(); await flush();
const lockedHostError = lockedHost.doc.getElementById('cooperative-host-error');
const openLockedHost = () => lockedHost.main.querySelectorAll('button').find(control => control.textContent === 'Héberger');
openLockedHost().fire('click'); await flush();
assert.equal(lockedHostError.textContent,lockMessage);
assert.doesNotMatch(lockedHostError.textContent,/document is open/);
openLockedHost().fire('click'); await flush();
assert.equal(lockAttempts,2);
assert.equal(lockedHostError.textContent,lockMessage);
assert.doesNotMatch(lockedHostError.textContent,/document is open|Error:/);

// A known French compatibility refusal stays exact; only diagnostics change.
const frenchRefusal = 'Le registre de la partie ouverte est indisponible. Vérifiez la version du jeu installé.';
const frenchHost = environment(async (_name, {command}) => {
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false, stopping:false};
  if (command.kind === 'host-local-cooperative') return {kind:'rejected', reason:frenchRefusal};
  throw new Error('unexpected');
});
await flush();
frenchHost.location.hash='#multijoueur'; frenchHost.fireHash(); await flush();
frenchHost.main.querySelectorAll('button').find(control => control.textContent === 'Héberger').fire('click'); await flush();
assert.equal(frenchHost.doc.getElementById('cooperative-host-error').textContent,frenchRefusal);

const failedJoinCalls = [];
const failedJoin = environment(async (_name, {command}) => {
  failedJoinCalls.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false, stopping:false};
  if (command.kind === 'join-local-cooperative') return {
    kind:'launch-blocked', code:'cooperative-launch-failed',
    reason:failedJoinCalls.filter(call => call.kind === 'join-local-cooperative').length === 1
      ? rawFailure : `Connexion refusée pour ${command.invitation} avec ${command.code}`,
  };
  throw new Error('unexpected');
});
await flush();
failedJoin.location.hash='#multijoueur'; failedJoin.fireHash(); await flush();
const failedInvite = failedJoin.doc.getElementById('cooperative-join-address');
const failedCode = failedJoin.doc.getElementById('cooperative-join-code');
const failedJoinError = failedJoin.doc.getElementById('cooperative-join-error');
const failedJoinButton = failedJoin.main.querySelectorAll('button').find(control => control.textContent === 'Rejoindre');
failedInvite.value=shortAddress;
failedCode.value='essai-invalide';
failedJoinButton.focus();
failedJoin.main.find(node => node.tagName === 'FORM').fire('submit',{preventDefault(){}});
await flush();
assert.equal(failedJoinCalls.at(-1).kind,'join-local-cooperative');
assert.equal(failedJoinError.textContent,'La partie n’a pas pu être rejointe. Vérifiez l’adresse d’invitation et la connexion réseau, puis réessayez.');
assert.equal(exposedDiagnostic(failedJoinError.textContent),false);
assert.equal(failedJoinError.textContent.includes(shortAddress),false);
assert.equal(failedJoinError.textContent.includes('essai-invalide'),false);
assert.equal(failedJoin.doc.getElementById('cooperative-host-error').textContent,'');
assert.equal(failedInvite.value,shortAddress);
assert.ok(failedJoin.doc.activeElement === failedCode);
failedJoin.main.find(node => node.tagName === 'FORM').fire('submit',{preventDefault(){}});
await flush();
assert.equal(failedJoinError.textContent,'La partie n’a pas pu être rejointe. Vérifiez l’adresse d’invitation et la connexion réseau, puis réessayez.');
assert.equal(failedJoinError.textContent.includes(shortAddress),false);
assert.equal(failedJoinError.textContent.includes('essai-invalide'),false);
console.log('PASS LIV-14 simulated DOM: French connection recourses, lock translation, no raw diagnostic');

const internetCalls = [];
const internetCode = `fi1~93.184.216.34:46080~${'a'.repeat(32)}~3042`;
const internet = environment(async (_name, {command}) => {
  internetCalls.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false};
  if (command.kind === 'host-internet-cooperative') return {kind:'cooperative-status', hosted:true, invitation:internetCode, server};
  throw new Error('unexpected');
});
await flush();
internet.location.hash='#multijoueur'; internet.fireHash(); await flush();
const internetScope = internet.doc.getElementById('cooperative-host-scope');
const internetAddress = internet.doc.getElementById('cooperative-host-address');
const internetPublic = internet.doc.getElementById('cooperative-public-address');
const internetPort = internet.doc.getElementById('cooperative-host-port');
const internetHost = internet.main.querySelectorAll('button').find(control=>control.textContent==='Héberger');
assert.equal(internetPublic.parent.hidden, true);
internetScope.value = 'internet'; internetScope.fire('change');
assert.equal(internetAddress.parent.hidden, false);
assert.equal(internetPublic.parent.hidden, false);
assert.equal(internetPort.parent.hidden, false);
internetAddress.value = '192.168.1.20';
internetHost.fire('click');
assert.equal(internet.doc.activeElement, internetPublic);
internetPublic.value = '93.184.216.34';
internetPort.value = '65536'; internetPort.fire('keydown',{key:'Enter'});
assert.equal(internet.doc.activeElement, internetPort);
assert.equal(internetCalls.at(-1).kind, 'cooperative-status');
internetPort.value = '46080'; internetPort.fire('keydown',{key:'Enter'}); await flush();
assert.equal(JSON.stringify(internetCalls.at(-1)), JSON.stringify({
  kind:'host-internet-cooperative', address:'192.168.1.20', internet:{public_address:'93.184.216.34',port:46080}, player_count:2, code:'',
}));
assert.equal(internet.doc.getElementById('cooperative-host-code').value, internetCode);

const recoveryPins = {committed: 'a'.repeat(64), interrupted: 'b'.repeat(64)};
const recoveryCalls = [];
const recovering = environment(async (_name, {command}) => {
  recoveryCalls.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false, recovery: recoveryPins};
  if (command.kind === 'recover-cooperative') return {kind:'cooperative-status', hosted:true, invitation:lanCode,
    message:'Sauvegarde reprise. Partie ouverte sur le réseau local.', server};
  throw new Error('unexpected');
});
await flush();
recovering.location.hash='#multijoueur'; recovering.fireHash(); await flush();
const recoveryNote = recovering.doc.getElementById('cooperative-recovery');
const resumeCampaign = recovering.main.querySelectorAll('button').find(control=>control.textContent==='Reprendre la sauvegarde');
assert.equal(recoveryNote.hidden,false);
assert.equal(resumeCampaign.attrs['aria-describedby'],recoveryNote.id);
const recoveryScope = recovering.doc.getElementById('cooperative-host-scope');
const recoveryAddress = recovering.doc.getElementById('cooperative-host-address');
recoveryScope.value='lan';
recoveryScope.fire('change');
recoveryAddress.value='192.168.1.20';
recoveryAddress.fire('keydown',{key:'Enter'});
assert.equal(recoveryCalls.at(-1).kind,'cooperative-status');
resumeCampaign.fire('click');
await flush();
assert.equal(recoveryCalls.at(-1).kind,'recover-cooperative');
assert.equal(recoveryCalls.at(-1).address,'192.168.1.20');
assert.equal(recoveryCalls.at(-1).recovery,recoveryPins);
assert.equal(recoveryNote.hidden,true);
assert.equal(recovering.doc.getElementById('cooperative-status').textContent,'Sauvegarde reprise. Partie ouverte sur le réseau local.');

const interruptedPins = {committed: 'c'.repeat(64), interrupted: 'd'.repeat(64)};
let currentInterruptedPins = interruptedPins;
const interruptedCalls = [];
const interrupted = environment(async (_name, {command}) => {
  interruptedCalls.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false, recovery: currentInterruptedPins};
  if (command.kind === 'recover-cooperative') return {kind:'cooperative-status', hosted:true, invitation:lanCode,
    message:'Copie interrompue restaurée. Elle peut contenir des modifications non confirmées ; vérifiez la partie. Partie ouverte sur le réseau local.', server};
  throw new Error('unexpected');
});
await flush();
interrupted.location.hash='#multijoueur'; interrupted.fireHash(); await flush();
const recoveryChoiceBox = interrupted.doc.getElementById('cooperative-recovery-choice');
const chooseInterrupted = interrupted.doc.getElementById('cooperative-recovery-interrupted');
const chooseValidated = interrupted.doc.getElementById('cooperative-recovery-committed');
const confirmInterrupted = interrupted.doc.getElementById('cooperative-recovery-confirm');
const confirmField = confirmInterrupted.parent;
const campaignButton = interrupted.main.querySelectorAll('button').find(control=>control.textContent==='Reprendre la sauvegarde');
assert.equal(recoveryChoiceBox.hidden,false);
assert.equal(confirmField.hidden,true);
assert.equal(interrupted.doc.getElementById('cooperative-recovery-committed-hash').textContent,`Empreinte ${'c'.repeat(16)}`);
assert.equal(interrupted.doc.getElementById('cooperative-recovery-interrupted-hash').textContent,`Empreinte ${'d'.repeat(16)}`);
chooseInterrupted.checked = true; chooseInterrupted.fire('change');
assert.equal(campaignButton.textContent,'Restaurer la copie interrompue');
assert.equal(confirmField.hidden,false);
assert.equal(campaignButton.disabled,true);
campaignButton.fire('click'); await flush();
assert.equal(interruptedCalls.some(call=>call.kind==='recover-cooperative'),false);
confirmInterrupted.checked = true; confirmInterrupted.fire('change');
assert.equal(campaignButton.disabled,false);
chooseValidated.checked = true; chooseValidated.fire('change');
assert.equal(campaignButton.textContent,'Reprendre la sauvegarde');
assert.equal(confirmField.hidden,true);
chooseInterrupted.checked = true; chooseInterrupted.fire('change');
assert.equal(campaignButton.disabled,true);
confirmInterrupted.checked = true; confirmInterrupted.fire('change');
assert.equal(campaignButton.disabled,false);

// A copy that changed since the inspection invalidates the confirmation and the choice.
const changedInterruptedPins = {committed: 'e'.repeat(64), interrupted: 'f'.repeat(64)};
currentInterruptedPins = changedInterruptedPins;
interrupted.runTimer(); await flush();
assert.equal(campaignButton.textContent,'Reprendre la sauvegarde');
assert.equal(confirmField.hidden,true);
assert.equal(confirmInterrupted.checked,false);
assert.equal(interruptedCalls.some(call=>call.kind==='recover-cooperative'),false);
assert.equal(interrupted.doc.getElementById('cooperative-recovery-committed-hash').textContent,`Empreinte ${'e'.repeat(16)}`);
chooseInterrupted.checked = true; chooseInterrupted.fire('change');
confirmInterrupted.checked = true; confirmInterrupted.fire('change');
campaignButton.fire('click'); await flush();
assert.equal(interruptedCalls.at(-1).kind,'recover-cooperative');
assert.equal(interruptedCalls.at(-1).restore,'interrupted');
assert.equal(interruptedCalls.at(-1).recovery,changedInterruptedPins);
assert.equal(interruptedCalls.at(-1).address,null);
assert.equal(recoveryChoiceBox.hidden,true);
assert.equal(confirmField.hidden,true);
assert.equal(interrupted.doc.getElementById('cooperative-status').textContent,'Copie interrompue restaurée. Elle peut contenir des modifications non confirmées ; vérifiez la partie. Partie ouverte sur le réseau local.');

const groupInvites = ['first-invite','second-invite','third-invite'];
const partyCalls = [];
const party = environment(async (_name, {command}) => {
  partyCalls.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true}};
  if (command.kind === 'cooperative-status') return {kind:'cooperative-status', hosted:false, player_count:command.player_count};
  if (command.kind === 'host-cooperative-party') return {kind:'cooperative-status', hosted:true, player_count:4,
    invitation:groupInvites[0], guest_invitations:[...groupInvites.slice(0,2),''], can_replace_invitation:true, can_disconnect_guest:true,
    server:{...server,simulation:{online:[true,true,false,false]}}};
  if (command.kind === 'replace-cooperative-invitation') return {kind:'cooperative-status', hosted:true, player_count:4,
    invitation:groupInvites[0], guest_invitations:groupInvites, can_replace_invitation:true, can_disconnect_guest:true,
    server:{...server,simulation:{online:[true,true,false,false]}}};
  if (command.kind === 'disconnect-cooperative-guest') return {kind:'cooperative-status', hosted:true, player_count:4,
    invitation:'code renouvelé', guest_invitations:['code renouvelé', ...groupInvites.slice(1)],
    can_replace_invitation:true, can_disconnect_guest:true, server:{...server,simulation:{online:[true,false,false,false]}}};
  throw new Error('unexpected');
});
await flush();
party.location.hash='#multijoueur'; party.fireHash(); await flush();
const partySize = party.doc.getElementById('cooperative-host-capacity');
const partyOpen = party.main.querySelectorAll('button').find(control=>control.textContent==='Héberger');
assert.equal(partySize.value,'2');
partySize.value='4'; partySize.fire('change');
assert.equal(partyOpen.disabled,true);
party.runTimer(); await flush();
assert.equal(partyOpen.disabled,false);
partyOpen.fire('click'); await flush();
assert.equal(partyCalls.at(-1).kind,'host-cooperative-party');
assert.equal(partyCalls.at(-1).player_count,4);
assert.equal(party.doc.getElementById('cooperative-players').textContent,'2 / 4');
const guestChoice = party.doc.getElementById('cooperative-host-guest');
assert.equal(guestChoice.children.length,3);
guestChoice.value='2'; guestChoice.fire('change');
const inviteField = party.doc.getElementById('cooperative-host-code');
const replaceCode = party.main.querySelectorAll('button').find(control=>control.textContent==='Remplacer le code');
const copyCode = party.main.querySelectorAll('button').find(control=>control.textContent==='Copier le code');
assert.equal(inviteField.value,'');
assert.equal(inviteField.placeholder,'Code expiré');
assert.equal(copyCode.disabled,true);
assert.equal(replaceCode.hidden,false);
replaceCode.fire('click'); await flush();
assert.equal(partyCalls.at(-1).kind,'replace-cooperative-invitation');
assert.equal(partyCalls.at(-1).seat,3);
assert.equal(copyCode.disabled,false);
assert.equal(party.doc.getElementById('cooperative-host-code').value,groupInvites[2]);
const disconnectGuest = party.main.querySelectorAll('button').find(control=>control.textContent==='Déconnecter l’invité');
assert.equal(disconnectGuest.disabled,true);
guestChoice.value='0'; guestChoice.fire('change');
assert.equal(disconnectGuest.disabled,false);
disconnectGuest.fire('click'); await flush();
assert.equal(partyCalls.at(-1).kind,'disconnect-cooperative-guest');
assert.equal(partyCalls.at(-1).seat,1);
assert.equal(disconnectGuest.disabled,true);
assert.equal(inviteField.value,'code renouvelé');

const rejectedClose=environment(async()=>({kind:'rejected',reason:'fermeture refusée'}),false);
const closeDialog=rejectedClose.doc.getElementById('launcher-exit-dialog');
const closeCancel=rejectedClose.doc.getElementById('launcher-exit-cancel');
const closeConfirm=rejectedClose.doc.getElementById('launcher-exit-confirm');
closeDialog.showModal(); closeConfirm.fire('click'); await flush();
assert.match(rejectedClose.doc.getElementById('launcher-exit-error').textContent,/fermeture refusée/);
assert.equal(closeCancel.disabled,false); assert.equal(closeConfirm.disabled,false);
closeCancel.fire('click'); assert.equal(closeDialog.open,false);
let completeLaunch;
const pending=environment(async (_name,{command})=> command.kind==='game-view'
  ? {kind:'game-view',runtime_connected:true,game}
  : new Promise(resolve=>{completeLaunch=resolve;}));
await flush();
pending.main.fire('click',{target:pending.main.querySelectorAll('button')[0]});
pending.location.hash='#aventures'; pending.fireHash();
assert.ok(pending.main.querySelectorAll('button').every(button=>button.disabled));
completeLaunch({kind:'launch-started',process_id:9,launch_id:1}); await flush();
assert.ok(pending.main.querySelectorAll('button').filter(button=>!button.hidden && button.id!=='refresh-game').every(button=>button.disabled));
assert.match(pending.main.textContent,/Lancement demandé/);
let rejectAfterNavigation;
const settingsPending=environment(async (_name,{command})=> command.kind==='game-view'
  ? {kind:'game-view',runtime_connected:true,game:structuredClone(game)}
  : new Promise(resolve=>{rejectAfterNavigation=resolve;}));
await flush();
settingsPending.main.fire('click',{target:settingsPending.main.querySelectorAll('button')[0]});
settingsPending.location.hash='#reglages'; settingsPending.fireHash();
assert.match(settingsPending.main.textContent,/Ouverture du jeu/);
rejectAfterNavigation({kind:'launch-blocked',reason:'sauvegarde modifiée'}); await flush();
assert.match(settingsPending.main.textContent,/sauvegarde modifiée/);
assert.equal(settingsPending.doc.getElementById('standalone-launch-status').attrs.role,'status');
assert.doesNotMatch(settingsPending.doc.getElementById('announcer').textContent, /sauvegarde modifiée/);
const failedLaunch=environment(async (_name,{command})=>command.kind==='game-view'
  ? {kind:'game-view',runtime_connected:true,game:structuredClone(game)}
  : {kind:'launch-blocked',reason:'installation modifiée'});
await flush(); failedLaunch.main.fire('click',{target:failedLaunch.main.querySelectorAll('button')[0]}); await flush();
assert.match(failedLaunch.main.textContent,/installation modifiée/);
assert.match(failedLaunch.main.textContent,/Actualisez avant de réessayer/);
assert.equal(failedLaunch.main.querySelectorAll('button')[0].disabled,true);
failedLaunch.doc.getElementById('refresh-game').fire('click'); await flush();
assert.equal(failedLaunch.main.querySelectorAll('button')[0].disabled,false);
assert.doesNotMatch(failedLaunch.main.textContent,/Actualisez avant de réessayer/);
const savedGame=structuredClone(game);
savedGame.modules[0].zones[0].resume={status:'ready',saved_hash:saveHash};
const savedRequests=[];
const savedEnv=environment(async (_name,{command})=>{ savedRequests.push(command); return command.kind==='game-view'?{kind:'game-view',runtime_connected:true,game:savedGame}:{kind:'launch-started',process_id:7,launch_id:1}; });
await flush();
const savedButtons=savedEnv.main.querySelectorAll('button');
assert.equal(savedButtons[0].disabled,true); assert.equal(savedButtons[1].disabled,false);
assert.match(savedEnv.main.textContent,/Une sauvegarde existe/);
savedEnv.main.fire('click',{target:savedButtons[1]}); await flush();
assert.equal(savedRequests.at(-1).kind,'request-resume'); assert.equal(savedRequests.at(-1).resume.saved_hash,saveHash);
const pendingGame=structuredClone(savedGame);
pendingGame.modules[0].zones[0].pending_resume=true;
const pendingSave=environment(async()=>({kind:'game-view',runtime_connected:true,game:pendingGame})); await flush();
const pendingButtons=pendingSave.main.querySelectorAll('button');
assert.equal(pendingButtons[0].disabled,true); assert.equal(pendingButtons[1].disabled,false);
assert.match(pendingSave.main.textContent,/reprise est en attente/);

const inaccessibleGame=structuredClone(game);
inaccessibleGame.modules[0].zones[0].pending_resume=null;
inaccessibleGame.modules[0].zones[0].resume={status:'unavailable',reason:'Sauvegardes de cette carte inaccessibles.'};
const inaccessible=environment(async()=>({kind:'game-view',runtime_connected:true,game:inaccessibleGame}));
await flush();
assert.match(inaccessible.main.textContent,/Sauvegardes de cette carte inaccessibles/);
assert.equal(inaccessible.main.querySelectorAll('button')[0].disabled,true);
inaccessible.location.hash='#aventures'; inaccessible.fireHash();
const accessibleSelect=inaccessible.main.find(node=>node.tagName==='SELECT');
accessibleSelect.selectedIndex=1; accessibleSelect.fire('change');
assert.equal(inaccessible.main.querySelectorAll('button').find(button=>button.textContent==='Jouer cette carte').disabled,false);

const failedResume=environment(async (_name,{command})=>command.kind==='game-view'
  ? {kind:'game-view',runtime_connected:true,game:structuredClone(savedGame)}
  : {kind:'launch-blocked',reason:'sauvegarde modifiée'});
await flush(); failedResume.main.fire('click',{target:failedResume.main.querySelectorAll('button')[1]}); await flush();
assert.match(failedResume.main.textContent,/Actualisez avant de réessayer/);
assert.equal(failedResume.main.querySelectorAll('button')[1].disabled,true);
failedResume.doc.getElementById('refresh-game').fire('click'); await flush();
assert.equal(failedResume.main.querySelectorAll('button')[1].disabled,false);
assert.doesNotMatch(failedResume.main.textContent,/Actualisez avant de réessayer/);

let activeEntry=first; const entryRequests=[];
const entryRace=environment(async (_name,{command})=>{
  if(command.kind==='game-view') {
    const current=structuredClone(game); current.entry=structuredClone(activeEntry);
    return {kind:'game-view',runtime_connected:true,game:current};
  }
  entryRequests.push(command);
  return command.selection.area_id===activeEntry.area_id
    ? {kind:'launch-started',process_id:8,launch_id:6}
    : {kind:'launch-blocked',reason:'Le point de départ du jeu a changé. Actualisez avant de jouer.'};
});
await flush(); activeEntry=second;
entryRace.main.fire('click',{target:entryRace.main.querySelectorAll('button')[0]}); await flush();
assert.equal(entryRequests[0].kind,'request-entry-launch'); assert.equal(entryRequests[0].selection.area_id,'area-1');
assert.match(entryRace.main.textContent,/point de départ du jeu a changé/);
entryRace.doc.getElementById('refresh-game').fire('click'); await flush();
entryRace.main.fire('click',{target:entryRace.main.querySelectorAll('button')[0]}); await flush();
assert.equal(entryRequests[1].selection.area_id,'area-2');

let legacyImported=false; let legacyReviewAttempts=0;
const legacyFlow=environment(async (_name,{command})=>{
  if(command.kind==='game-view') return {kind:'game-view',runtime_connected:true,legacy_installation_found:true,
    game:structuredClone(legacyImported?savedGame:game)};
  if(command.kind==='review-legacy-save') {
    assert.equal(command.selection.area_id,first.area_id);
    return ++legacyReviewAttempts===1
      ? {kind:'rejected',reason:'Aucune ancienne sauvegarde pour cette carte.'}
      : {kind:'legacy-save-reviewed',saved_hash:saveHash};
  }
  assert.equal(command.kind,'import-legacy-save');
  assert.equal(command.resume.selection.area_id,first.area_id);
  assert.equal(command.resume.saved_hash,saveHash);
  legacyImported=true;
  return {kind:'legacy-save-imported'};
});
await flush();
legacyFlow.location.hash='#reglages'; legacyFlow.fireHash();
const legacyButton=text=>legacyFlow.main.find(node=>node.tagName==='BUTTON'&&node.textContent===text);
assert.equal(legacyButton('Importer la sauvegarde').hidden,true);
legacyButton('Rechercher une sauvegarde').fire('click'); await flush();
assert.match(legacyFlow.main.textContent,/Aucune ancienne sauvegarde/);
assert.equal(legacyButton('Importer la sauvegarde').hidden,true);
legacyButton('Rechercher une sauvegarde').fire('click'); await flush();
assert.equal(legacyButton('Importer la sauvegarde').hidden,false);
assert.equal(legacyFlow.doc.activeElement,legacyButton('Importer la sauvegarde'));
legacyButton('Importer la sauvegarde').fire('click'); await flush();
assert.match(legacyFlow.main.textContent,/Sauvegarde importée/);
legacyFlow.location.hash='#accueil'; legacyFlow.fireHash();
assert.equal(legacyButton('Reprendre').hidden,false);

let observedViews=0; let polls=0;
const observed=environment(async (_name,{command})=>{
  if(command.kind==='game-view') return {kind:'game-view',runtime_connected:true,game:++observedViews===1?game:savedGame};
  if(command.kind==='game-status') {
    assert.equal(command.launch_id,12);
    return {kind:'game-status',launch_id:12,status:++polls===1?{state:'running'}:{state:'exited',success:false,exit_code:9}};
  }
  return {kind:'launch-started',process_id:77,launch_id:12};
});
await flush(); observed.main.fire('click',{target:observed.main.querySelectorAll('button')[0]}); await flush();
observed.location.hash='#reglages'; observed.fireHash();
const liveStatus = observed.doc.getElementById('standalone-launch-status');
const priorWrites = liveStatus.textWrites;
observed.runTimer(); await flush();
assert.equal(liveStatus.textWrites, priorWrites, 'Polling the same state must not repeat a live announcement');
assert.match(observed.main.textContent,/Lancement demandé/); assert.equal(observedViews,1);
observed.runTimer(); await flush();
assert.match(observed.main.textContent,/arrêté avec une erreur/); assert.equal(observedViews,2);
observed.location.hash='#accueil'; observed.fireHash();
assert.equal(observed.main.querySelectorAll('button')[0].disabled,true);
assert.equal(observed.main.querySelectorAll('button')[1].disabled,false);

let normalViews=0;
const normal=environment(async (_name,{command})=>{
  if(command.kind==='game-view') { normalViews++; return {kind:'game-view',runtime_connected:true,game}; }
  if(command.kind==='game-status') return {kind:'game-status',launch_id:3,status:{state:'exited',success:true,exit_code:0}};
  return {kind:'launch-started',process_id:7,launch_id:3};
});
await flush(); normal.main.fire('click',{target:normal.main.querySelectorAll('button')[0]}); await flush();
normal.runTimer(); await flush(); assert.equal(normalViews,2); assert.match(normal.main.textContent,/programme du jeu s’est arrêté/);

let staleViews=0; let stalePolls=0;
const stale=environment(async (_name,{command})=>{
  if(command.kind==='game-view') { staleViews++; return {kind:'game-view',runtime_connected:true,game}; }
  if(command.kind==='game-status') return ++stalePolls===1
    ? {kind:'game-status',launch_id:999,status:{state:'exited',success:true,exit_code:0}}
    : {kind:'game-status',launch_id:4,status:{state:'exited',success:true,exit_code:0}};
  return {kind:'launch-started',process_id:7,launch_id:4};
});
await flush(); stale.main.fire('click',{target:stale.main.querySelectorAll('button')[0]}); await flush();
stale.runTimer(); await flush(); assert.match(stale.main.textContent,/Impossible de suivre/); assert.equal(staleViews,1);
assert.equal(stale.timers[0].delay,5000);
stale.runTimer(); await flush(); assert.equal(staleViews,2);

let rejectedPolls=0;
const rejectedObservation=environment(async (_name,{command})=>{
  if(command.kind==='game-view') return {kind:'game-view',runtime_connected:true,game};
  if(command.kind==='game-status') return ++rejectedPolls===1
    ? {kind:'rejected',reason:'suivi temporairement indisponible'}
    : {kind:'game-status',launch_id:5,status:{state:'running'}};
  return {kind:'launch-started',process_id:7,launch_id:5};
});
await flush(); rejectedObservation.main.fire('click',{target:rejectedObservation.main.querySelectorAll('button')[0]}); await flush();
rejectedObservation.runTimer(); await flush();
assert.match(rejectedObservation.main.textContent,/suivi temporairement indisponible/);
rejectedObservation.runTimer(); await flush();
assert.match(rejectedObservation.main.textContent,/Lancement demandé/);

const missingTracking=environment(async (_name,{command})=>command.kind==='game-view'
  ? {kind:'game-view',runtime_connected:true,game}
  : {kind:'launch-started',process_id:7});
await flush(); missingTracking.main.fire('click',{target:missingTracking.main.querySelectorAll('button')[0]}); await flush();
assert.match(missingTracking.main.textContent,/Lancement demandé, mais son suivi est indisponible/);
assert.doesNotMatch(missingTracking.main.textContent,/n’a pas pu démarrer/);

const installerCommands=[];
let finishInstall;
const installer=environment(async (_name,{command})=>{
  installerCommands.push(command);
  if(command.kind==='installer-status') return {kind:'installer-ready',title:unsafeText,destination:'C:/Jeux/test'};
  if(command.kind==='prepare-install') return {kind:'install-prepared',destination:command.destination,update:false};
  if(command.kind==='apply-install') return new Promise(resolve=>{finishInstall=resolve;});
  if(command.kind==='launch-installed') return {kind:'installed-launcher-started',process_id:9};
  throw new Error(`unexpected ${command.kind}`);
},true,true);
await flush();
assert.deepEqual(installerCommands.map(command=>command.kind),['installer-status']);
assert.equal(installer.main.find(node=>node.tagName==='H1').textContent,`Installer ${unsafeText}`);
assert.equal(installer.main.find(node=>node.tagName==='H1').innerHTML,'');
const installInput=installer.doc.getElementById('install-destination');
assert.equal(installInput.readOnly,true);
assert.equal(installer.main.find(node=>node.tagName==='LABEL').htmlFor,'install-destination');
installInput.value='C:/Jeux/choisi'; installInput.fire('input');
installer.main.find(node=>node.tagName==='FORM').fire('submit',{preventDefault(){}});
await flush();
assert.equal(installerCommands.at(-1).destination,'C:/Jeux/choisi');
assert.match(installer.main.textContent,/sera installé/);
assert.equal(installer.doc.activeElement.tagName,'H1');
installer.main.querySelectorAll('button').find(node=>node.textContent==='Installer').fire('click');
await flush();
assert.match(installer.main.textContent,/Installation en cours/);
assert.ok(installer.main.querySelectorAll('button').every(node=>node.disabled));
finishInstall({kind:'install-completed',entry:'C:/Jeux/choisi/Jouer.exe'}); await flush();
assert.match(installer.main.textContent,/Installation terminée/);
assert.match(installer.main.textContent,/Jouer\.exe/);
assert.equal(installerCommands.some(command=>command.kind==='launch-installed'),false);
installer.main.querySelectorAll('button').find(node=>node.textContent==='Ouvrir le jeu').fire('click');
await flush();
assert.match(installer.main.textContent,/Ouverture demandée/);
assert.equal(installer.main.querySelectorAll('button')[0].disabled,true);

const longInstallCommands=[];
const longDestination='C:/Jeux/dossier-trop-long';
const longInstall=environment(async (_name,{command})=>{
  longInstallCommands.push(command);
  if(command.kind==='installer-status') return {kind:'installer-ready',title:'Jeu',destination:longDestination,browse_supported:true};
  if(command.kind==='prepare-install') return {kind:'install-prepared',destination:command.destination,update:false};
  if(command.kind==='apply-install') return {kind:'install-completed',entry:longDestination+'/Jouer.exe'};
  if(command.kind==='browse-install-folder') return {kind:'install-folder-selected',destination:'C:/Jeu'};
  return {kind:'rejected',reason:'Choisissez un dossier d’installation plus court.'};
},true,true);
await flush();
longInstall.main.find(node=>node.tagName==='FORM').fire('submit',{preventDefault(){}}); await flush();
longInstall.main.find(node=>node.tagName==='BUTTON' && node.textContent==='Installer').fire('click'); await flush();
longInstall.main.find(node=>node.tagName==='BUTTON' && node.textContent==='Ouvrir le jeu').fire('click'); await flush();
assert.match(longInstall.main.textContent,/dossier d’installation plus court/);
assert.doesNotMatch(longInstall.main.textContent,/Error:/);
assert.ok(longInstall.main.find(node=>node.tagName==='BUTTON' && node.textContent==='Vérifier l’installation'));
longInstall.main.find(node=>node.tagName==='BUTTON' && node.textContent==='Choisir un autre dossier').fire('click'); await flush();
assert.doesNotMatch(longInstall.main.textContent,/dossier d’installation plus court/);
longInstall.main.find(node=>node.tagName==='BUTTON' && node.textContent==='Parcourir…').fire('click'); await flush();
assert.equal(longInstall.doc.getElementById('install-destination').value,'C:/Jeu');
assert.equal(longInstallCommands.filter(command=>command.kind==='apply-install').length,1);

const invalidInstaller=environment(async()=>({kind:'rejected',reason:'archive modifiée'}),true,true);
await flush();
assert.match(invalidInstaller.main.textContent,/archive modifiée/);
assert.ok(invalidInstaller.main.find(node=>node.attrs.role==='alert'));
assert.equal(invalidInstaller.doc.activeElement.tagName,'H1');

const failedInstall=environment(async (_name,{command})=>{
  if(command.kind==='installer-status') return {kind:'installer-ready',title:'Jeu',destination:'C:/Jeux'};
  if(command.kind==='prepare-install') return {kind:'install-prepared',destination:'C:/Jeux',update:false};
  return {kind:'rejected',reason:'fichiers modifiés'};
},true,true);
await flush();
failedInstall.main.find(node=>node.tagName==='FORM').fire('submit',{preventDefault(){}}); await flush();
failedInstall.main.querySelectorAll('button').find(node=>node.textContent==='Installer').fire('click'); await flush();
assert.match(failedInstall.main.textContent,/fichiers modifiés/);
assert.ok(failedInstall.main.find(node=>node.attrs.role==='alert'));
assert.ok(failedInstall.doc.getElementById('install-destination'));
assert.equal(failedInstall.main.textContent.includes('Installation terminée'),false);

const reopenCommands=[];
const reopen=environment(async (_name,{command})=>{
  reopenCommands.push(command);
  if(command.kind==='installer-status') return {kind:'installer-ready',title:'Jeu',destination:'C:/Jeux'};
  if(command.kind==='prepare-install') return {kind:'install-prepared',destination:'C:/Jeux',update:true,already_installed:true};
  return {kind:'installed-launcher-started',process_id:10};
},true,true);
await flush();
reopen.main.find(node=>node.tagName==='FORM').fire('submit',{preventDefault(){}}); await flush();
assert.match(reopen.main.textContent,/déjà installé/);
reopen.main.querySelectorAll('button').find(node=>node.textContent==='Ouvrir le jeu').fire('click'); await flush();
assert.equal(reopenCommands.some(command=>command.kind==='apply-install'),false);
assert.equal(reopenCommands.at(-1).kind,'launch-installed');

const staleOpenCommands=[];
const staleOpen=environment(async (_name,{command})=>{
  staleOpenCommands.push(command);
  if(command.kind==='installer-status') return {kind:'installer-ready',title:'Jeu',destination:'C:/Jeux'};
  if(command.kind==='prepare-install') return {kind:'install-prepared',destination:'C:/Jeux',update:true,already_installed:true};
  if(command.kind==='reverify-installed') return {kind:'install-revalidated',entry:'C:/Jeux/Jouer.exe'};
  return {kind:'rejected',reason:'installation modifiée ; vérifiez-la à nouveau'};
},true,true);
await flush();
staleOpen.main.find(node=>node.tagName==='FORM').fire('submit',{preventDefault(){}}); await flush();
staleOpen.main.querySelectorAll('button').find(node=>node.textContent==='Ouvrir le jeu').fire('click'); await flush();
assert.match(staleOpen.main.textContent,/installation modifiée/);
assert.ok(staleOpen.main.find(node=>node.attrs.role==='alert'));
assert.equal(staleOpen.main.querySelectorAll('button').find(node=>node.textContent==='Ouvrir le jeu').disabled,true);
assert.equal(staleOpenCommands.filter(command=>command.kind==='launch-installed').length,1);
staleOpen.main.querySelectorAll('button').find(node=>node.textContent==='Vérifier l’installation').fire('click'); await flush();
assert.equal(staleOpenCommands.at(-1).kind,'reverify-installed');
assert.equal(staleOpen.main.querySelectorAll('button').find(node=>node.textContent==='Ouvrir le jeu').disabled,false);
assert.equal(staleOpenCommands.filter(command=>command.kind==='launch-installed').length,1);

const repairCommands=[];
const repair=environment(async (_name,{command})=>{
  repairCommands.push(command);
  if(command.kind==='installer-status') return {kind:'installer-ready',title:'Jeu',destination:'C:/Jeux'};
  if(command.kind==='prepare-install') return {kind:'install-prepared',destination:'C:/Jeux',update:true,already_installed:true,entry:null,entry_error:'fichier étranger préservé'};
  if(command.kind==='ensure-player-entry') return {kind:'player-entry-ready',path:'C:/Jeux/Jouer.exe'};
  throw new Error('unexpected');
},true,true);
await flush();
repair.main.find(node=>node.tagName==='FORM').fire('submit',{preventDefault(){}}); await flush();
assert.match(repair.main.textContent,/fichier étranger préservé/);
assert.match(repair.main.textContent,/lanceur doit être créé ou réparé/);
repair.main.querySelectorAll('button').find(node=>node.textContent==='Créer ou réparer le lanceur').fire('click'); await flush();
assert.match(repair.main.textContent,/C:\/Jeux\/Jouer\.exe/);
assert.equal(repairCommands.some(command=>command.kind==='apply-install'),false);

const uninstallCommands=[];
const uninstall=environment(async (_name,{command})=>{
  uninstallCommands.push(command.kind);
  if(command.kind==='game-view') return {kind:'game-view',runtime_connected:true,game:structuredClone(game)};
  if(command.kind==='start-uninstall') return {kind:'uninstall-helper-started',path:'C:/Jeux/.forge-game-uninstall-1/Desinstaller.exe'};
  if(command.kind==='window') return {kind:'rejected',reason:'fermez manuellement'};
  throw new Error('unexpected');
});
await flush(); uninstall.location.hash='#reglages'; uninstall.fireHash();
const uninstallClick=label=>uninstall.main.querySelectorAll('button').find(node=>node.textContent===label).fire('click');
uninstallClick('Désinstaller');
await flush();
assert.equal(uninstall.doc.activeElement.textContent,'Annuler');
assert.match(uninstall.main.textContent,/sauvegardes seront conservées/);
uninstallClick('Annuler');
assert.equal(uninstall.doc.activeElement.id,'uninstall-game');
assert.equal(uninstallCommands.includes('start-uninstall'),false);
uninstallClick('Désinstaller'); uninstallClick('Ouvrir la désinstallation'); await flush();
assert.deepEqual(uninstallCommands.slice(-2),['start-uninstall','window']);
assert.match(uninstall.main.textContent,/Desinstaller\.exe/);
assert.match(uninstall.main.textContent,/fermez manuellement/);
assert.ok(uninstall.main.find(node=>node.attrs.role==='alert'));

const helperCommands=[];
let attemptUninstall=0;
const helper=environment(async (_name,{command})=>{
  helperCommands.push(command.kind);
  if(command.kind==='installer-status') return {kind:'uninstall-helper-ready',title:unsafeText,path:'C:/Jeux/.forge-game-uninstall-1/Desinstaller.exe'};
  if(command.kind==='apply-uninstall') return ++attemptUninstall===1
    ? {kind:'rejected',reason:'fichier verrouillé'}
    : {kind:'uninstall-completed',path:'C:/Jeux/.forge-game-uninstall-1/Desinstaller.exe',preserved_files:1,preserved_packages:0,counts_partial:true};
  if(command.kind==='cleanup-uninstall-helper') return {kind:'uninstall-cleanup-requested'};
  if(command.kind==='window') return {kind:'window-action-accepted'};
  throw new Error('unexpected');
},true,true);
await flush();
assert.equal(helper.main.find(node=>node.tagName==='H1').textContent,`Désinstaller ${unsafeText}`);
assert.equal(helper.main.find(node=>node.tagName==='H1').innerHTML,'');
assert.match(helper.main.textContent,/En cas d’interruption/);
helper.main.querySelectorAll('button')[0].fire('click'); await flush();
assert.match(helper.main.textContent,/fichier verrouillé/);
assert.equal(helper.doc.activeElement.attrs.role,'alert');
assert.equal(helperCommands.includes('cleanup-uninstall-helper'),false);
helper.main.querySelectorAll('button')[0].fire('click'); await flush();
assert.match(helper.main.textContent,/Jeu désinstallé/);
assert.match(helper.main.textContent,/Certains fichiers ont été conservés/);
assert.match(helper.main.textContent,/bilan des fichiers est partiel/);
assert.match(helper.main.textContent,/sera demandé à la fermeture/);
assert.equal(helperCommands.includes('cleanup-uninstall-helper'),false);
helper.main.querySelectorAll('button')[0].fire('click'); await flush();
assert.deepEqual(helperCommands.slice(-2),['cleanup-uninstall-helper','window']);
const partialHelper=environment(async()=>({kind:'uninstall-completed',path:'C:/Jeux/Desinstaller.exe',preserved_files:0,preserved_packages:0,counts_partial:true}),true,true);
await flush();
assert.match(partialHelper.main.textContent,/bilan des fichiers est partiel/);
const attentionCommands=[];
const attention=environment(async (_name,{command})=>{
  attentionCommands.push(command.kind);
  if(command.kind==='installer-status') return {kind:'uninstall-helper-ready',title:'Jeu',path:'C:/Jeux/Desinstaller.exe'};
  if(command.kind==='apply-uninstall') return {kind:'uninstall-needs-attention',path:'C:/Jeux/Desinstaller.exe',reason:'Le jeu a été retiré, mais son reçu final est indisponible.'};
  if(command.kind==='window') return {kind:'window-action-accepted'};
  throw new Error('unexpected');
},true,true);
await flush(); attention.main.querySelectorAll('button')[0].fire('click'); await flush();
assert.match(attention.main.textContent,/Vérification nécessaire/);
assert.match(attention.main.textContent,/reçu final est indisponible/);
attention.main.querySelectorAll('button')[0].fire('click'); await flush();
assert.equal(attentionCommands.includes('cleanup-uninstall-helper'),false);
const browseCommands = [];
let selectedFolder = 'D:/Jeux/Tidewater';
const picker = environment(async (_name, {command}) => {
  browseCommands.push(command);
  if (command.kind === 'installer-status') return {kind:'installer-ready', title:'Tidewater', destination:'C:/Jeux', browse_supported:true};
  if (command.kind === 'browse-install-folder') return {kind:'install-folder-selected', destination:selectedFolder};
  if (command.kind === 'prepare-install') return {kind:'install-prepared', destination:command.destination};
  throw new Error('unexpected');
}, true, true);
await flush();
const browse = () => picker.main.find(node => node.textContent === 'Parcourir…' && node.tagName === 'BUTTON');
browse().fire('click'); await flush();
assert.equal(picker.doc.getElementById('install-destination').value, selectedFolder);
selectedFolder = null;
browse().fire('click'); await flush();
assert.equal(picker.doc.getElementById('install-destination').value, 'D:/Jeux/Tidewater');
picker.main.find(node => node.tagName === 'FORM').fire('submit', {preventDefault() {}});
await flush();
assert.equal(browseCommands.at(-1).destination, 'D:/Jeux/Tidewater');

const capacityCommands = [];
const extended = environment(async (_name, {command}) => {
  capacityCommands.push(command);
  if (command.kind === 'game-view') return {kind:'game-view', runtime_connected:true, game:{...game, local_cooperative:true, max_cooperative_places:8}};
  return {kind:'cooperative-status', hosted:false, stopping:false, player_count:command.player_count};
});
await flush();
extended.location.hash = '#multijoueur'; extended.fireHash(); await flush();
const capacity = extended.doc.getElementById('cooperative-host-capacity');
assert.equal(capacity.options.map(option => option.value).join(','), '2,3,4,5,6,7,8');
capacity.value = '8';
capacity.fire('change'); extended.runTimer(); await flush();
extended.main.find(node => node.tagName === 'BUTTON' && node.textContent === 'Nouvelle campagne').fire('click');
await flush();
const freshCampaign = capacityCommands.findLast(command => command.kind === 'host-cooperative-party');
assert.equal(freshCampaign?.player_count, 8);
assert.equal(freshCampaign?.new_campaign, true);
console.log('PASS generic launcher contract fixture; no real UI observed');

// Vérifie les libellés accessibles transmis par le catalogue natif, sans traduire les noms auteur.
const englishGame=structuredClone(game);
englishGame.language='en';
englishGame.ui={'launcher.play':'Play','launcher.resume':'Resume','launcher.ready':'Ready to play.','launcher.refresh':'Refresh','launcher.saved':'A save exists. Choose Resume to preserve your progress.'};
englishGame.modules[0].zones[0].resume={status:'ready',saved_hash:saveHash};
const englishLauncher=environment(async (_name,{command})=>command.kind==='game-view'?{kind:'game-view',runtime_connected:true,game:englishGame}:{kind:'rejected',reason:'refus'});
await flush();
assert.equal(englishLauncher.doc.documentElement.lang,'en');
assert.ok(englishLauncher.main.querySelectorAll('button').some(b=>b.textContent==='Resume'));
assert.match(englishLauncher.main.textContent,/A save exists/);
assert.ok(englishLauncher.main.textContent.includes(unsafeText));
console.log('PASS launcher localized accessible labels; DOM mock only');


const namedSave = structuredClone(englishGame);
namedSave.language = 'EN-us';
namedSave.preference_error = '$& · $1 · {area}';
namedSave.ui['launcher.saved_area'] = 'Resume in {area}.';
namedSave.ui['launcher.preferences_error'] = 'Cannot load settings. {detail}';
namedSave.modules[0].zones[0].resident_area_id = second.area_id;
namedSave.modules[0].zones[1].name = "Port $& {area} $' <nom>";
delete namedSave.ui['launcher.resume'];
namedSave.ui['launcher.refresh'] = '   ';
const longPlayLabel = 'Play ' + 'the next chapter '.repeat(24) + 'now';
namedSave.ui['launcher.play'] = longPlayLabel;
const namedLauncher = environment(async (_name, {command}) => command.kind === 'game-view'
  ? {kind:'game-view', runtime_connected:true, game:namedSave}
  : {kind:'rejected', reason:'refus'});
await flush();
assert.equal(namedLauncher.doc.documentElement.lang, 'en');
assert.ok(namedLauncher.main.textContent.includes("Resume in Port $& {area} $' <nom>."));
assert.ok(namedLauncher.main.textContent.includes('Cannot load settings. $& · $1 · {area}'));
assert.ok(namedLauncher.main.querySelectorAll('button').some(b => b.textContent === 'Reprendre'));
assert.ok(!namedLauncher.main.textContent.includes('launcher.resume'));
assert.equal(namedLauncher.doc.getElementById('refresh-game').textContent, 'Actualiser');
assert.ok(namedLauncher.main.querySelectorAll('button').some(b => b.textContent === longPlayLabel));
console.log('PASS literal game names, diagnostic arguments and fallback action');
