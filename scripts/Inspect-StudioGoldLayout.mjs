// Read-only layout evidence for the local Gold candidate. No UI input or commands.
import { mkdir, writeFile, readFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { layoutVerdict, secondaryVerdict, documentNavigationVerdict, modelPaletteVerdict, measureNpcMarkerIntersections,
  measureClosedPaletteTriggerOverlaps, observeNpcMarkerLayout, npcMarkersVerdict } from './studio-gold-layout-contract.mjs';
import { fullyVisible, presented } from './studio-gold-visibility.mjs';
import { captureDimensions } from './studio-gold-capture.mjs';
const [port = '9237', output, label = 'layout', surface = 'main'] = process.argv.slice(2);
const routes = new Map([['main', 'authoring=1'], ['secondary', 'atelier=1'], ['library', 'asset_library=1']]);
if (process.argv.length > 6) throw new Error('Viewport emulation is not supported by this read-only inspector');
if (!/^\d{4,5}$/.test(port) || !output || !/^[a-z0-9-]+$/.test(label) || !routes.has(surface)) {
  throw new Error('Usage: node Inspect-StudioGoldLayout.mjs <loopback-port> <output-directory> <label> [main|secondary|library]');
}
const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const targetUrl = `http://tauri.localhost/index.html?${routes.get(surface)}`;
const targets = pages.filter(p => p.type === 'page' && p.url?.split('#', 1)[0] === targetUrl);
if (targets.length !== 1) throw new Error('Expected one exact local Studio page for the requested surface');
const endpoint = new URL(targets[0].webSocketDebuggerUrl);
if (!['localhost', '127.0.0.1'].includes(endpoint.hostname) || endpoint.port !== port) throw new Error('Non-local CDP endpoint refused');
const socket = new WebSocket(endpoint);
await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
let next = 0;
const pending = new Map();
socket.onmessage = ({ data }) => {
  const response = JSON.parse(data);
  const request = pending.get(response.id);
  if (!request) return;
  pending.delete(response.id);
  clearTimeout(request.timeout);
  response.error ? request.reject(new Error(JSON.stringify(response.error))) : request.resolve(response.result);
};
function call(method, params = {}) {
  return new Promise((resolve, reject) => {
    const id = ++next;
    const timeout = setTimeout(() => { pending.delete(id); reject(new Error(`Timeout: ${method}`)); }, 15000);
    pending.set(id, { resolve, reject, timeout });
    socket.send(JSON.stringify({ id, method, params }));
  });
}
try {
  const stylesheet = surface === 'library' ? 'asset_library.css' : 'authoring_gold.css';
  const [themeReply, markerReply] = await Promise.all([call('Runtime.evaluate', {
    awaitPromise: true,
    returnByValue: true,
    expression: `(async () => {
      const link = [...document.querySelectorAll('link[rel="stylesheet"]')].find(element => {
        const url = new URL(element.href);
        return element.sheet && url.origin === location.origin && url.pathname === ${JSON.stringify('/' + stylesheet)};
      });
      if (link) {
        const response = await fetch(link.href, {integrity:link.integrity, redirect:'error'});
        if (!response.ok) throw new Error('Cannot read loaded Gold stylesheet');
        return {source:'stylesheet', text:await response.text()};
      }
      const inline = ${surface !== 'library'} && [...document.querySelectorAll('style')].find(element =>
        element.sheet && element.textContent.includes('.forge-workspaces button'));
      return inline ? {source:'inline', text:inline.textContent} : {source:'absent', text:''};
    })()`,
  }), surface === 'main' && call('Runtime.evaluate', {
    awaitPromise: true,
    returnByValue: true,
    expression: `(() => {
      const presented = ${presented.toString()};
      const intersections = ${measureNpcMarkerIntersections.toString()};
      return (${observeNpcMarkerLayout.toString()})(() => {
        const canvas = document.querySelector('#forge-authoring-canvas');
        if (!canvas || !presented(canvas)) return {visibleCount: 0, intersections: []};
        const bounds = canvas.getBoundingClientRect();
        const clip = {left: Math.max(0, bounds.left), top: Math.max(0, bounds.top),
          right: Math.min(innerWidth, bounds.right), bottom: Math.min(innerHeight, bounds.bottom)};
        const markers = [...document.querySelectorAll('.map-npc-markers .map-npc-marker')]
          .filter(presented)
          .map(marker => {
            const rect = marker.getBoundingClientRect();
            return {id: marker.id, left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom};
          });
        return {...intersections(markers, clip), viewport: [innerWidth, innerHeight]};
      });
    })()`,
  })]);
  if(themeReply.exceptionDetails) throw new Error('Cannot read rendered theme');
  if (surface === 'main' && (markerReply.exceptionDetails || markerReply.result?.value === undefined)) {
    throw new Error('Cannot measure map NPC markers');
  }
  const theme = themeReply.result.value;
  const sourceTheme = await readFile(new URL('../apps/forge_studio/src/' + stylesheet,import.meta.url),'utf8');
  const hash = value => createHash('sha256').update(value.replace(/\r\n/g,'\n')).digest('hex');
  const response = await call('Runtime.evaluate', { returnByValue: true, expression: `(() => {
    const box = selector => { const e=document.querySelector(selector); if(!e) return null; const r=e.getBoundingClientRect(); return {x:r.x,y:r.y,width:r.width,height:r.height,bottom:r.bottom,right:r.right,scrollTop:e.scrollTop,scrollHeight:e.scrollHeight,clientHeight:e.clientHeight}; };
    const tabs=[...document.querySelectorAll('[data-authoring-tab-button]')];
    const active=tabs.filter(t=>t.getAttribute('aria-current')==='page').map(t=>t.dataset.authoringTabButton);
    const panel=box('.authoring-panel-scroll');
    const canvas=box('#forge-authoring-canvas');
    const visible=e=>(${fullyVisible.toString()})(e,innerWidth,innerHeight,(x,y)=>document.elementFromPoint(x,y));
    const presented=${presented.toString()};
    const focused=document.activeElement;
    const focusStyle=focused&&getComputedStyle(focused);
    const focusEvidence=focused?{tag:focused.tagName,label:focused.getAttribute('aria-label')??focused.textContent.slice(0,100),focusVisible:focused.matches(':focus-visible'),outlineColor:focusStyle.outlineColor,outlineWidth:focusStyle.outlineWidth,outlineOffset:focusStyle.outlineOffset,fullyVisible:visible(focused)}:null;
    const inspectorFields=[...document.querySelectorAll('.atelier-transform-inspector input,.atelier-building-inspector input')].filter(presented).map(e=>({label:e.getAttribute('aria-label') ?? e.closest('label')?.textContent,value:e.value,disabled:e.disabled,fullyVisible:visible(e)}));
    const textContrastSamples=[...document.querySelectorAll('.atelier-eyebrow,.forge-project-card > span,.gold-asset-cards small,.atelier-detached-assets small,.atelier-topic-grid small,.forge-workspace-welcome > span,.forge-workspace-welcome p')].filter(presented).map(e=>{
      const style=getComputedStyle(e), backgrounds=[];
      for(let parent=e;parent&&backgrounds.length<4;parent=parent.parentElement){const s=getComputedStyle(parent);if(s.backgroundImage!=='none'||s.backgroundColor!=='rgba(0, 0, 0, 0)')backgrounds.push({tag:parent.tagName,classes:parent.className,background:s.backgroundImage,color:s.backgroundColor});}
      return {text:e.textContent.slice(0,100),color:style.color,fontSize:style.fontSize,opacity:style.opacity,hitTestVisible:visible(e),backgrounds};
    });
    const screenMetrics={width:screen.width,height:screen.height,availWidth:screen.availWidth,availHeight:screen.availHeight,colorDepth:screen.colorDepth};
    const standalone = document.querySelector('.asset-library-standalone');
    if (standalone) {
      const results = standalone.querySelector('#studio-library-results');
      const goToResults = standalone.querySelector('a[href="#studio-library-results"]');
      const page = results?.querySelector('.asset-pagination');
      return {
        surface: 'library', resolution: [innerWidth, innerHeight], devicePixelRatio, screenMetrics, focusEvidence,
        skipLink: { present: !!goToResults, focusVisible: !!goToResults?.matches(':focus-visible'), fullyVisible: !!goToResults && visible(goToResults) },
        focusOnResults: focused === results,
        results: box('#studio-library-results'),
        resultHeading: results?.querySelector('h2')?.textContent,
        range: page?.querySelector('[aria-live]')?.textContent,
        pageActions: [...(page?.querySelectorAll('button') ?? [])].map(button => ({
          label: button.textContent, focused: button === focused, blocked: button.getAttribute('aria-disabled') === 'true'
        })),
        selectedCard: results?.querySelector('.asset-result-card[aria-pressed="true"] strong')?.textContent,
        horizontalOverflow: document.documentElement.scrollWidth > innerWidth,
      };
    }
    if(document.querySelector('.atelier-secondary')) {
      const inspector=box('.atelier-secondary-inspector');
      return {surface:'secondary',resolution:[innerWidth,innerHeight],devicePixelRatio,screenMetrics,inspectorFields,textContrastSamples,focusEvidence,
        mapModeAction:!!document.querySelector('.atelier-map-mode')&&visible(document.querySelector('.atelier-map-mode')),
        topicSelection:[...document.querySelectorAll('.atelier-topic-grid button')].map(e=>({label:e.textContent,pressed:e.getAttribute('aria-pressed')})),
        panes:['.atelier-secondary-scene','.atelier-secondary-tools','.atelier-secondary-inspector'].map(selector=>({...box(selector),visible:visible(document.querySelector(selector))})),
        inspectorFits:!!inspector&&inspector.scrollHeight<=inspector.clientHeight,
        horizontalOverflow:document.documentElement.scrollWidth>innerWidth,
        primaryActions:[...document.querySelectorAll('.atelier-secondary .topbar button,.atelier-topic-grid button,.atelier-transform-inspector fieldset > button')].filter(e=>e.getClientRects().length>0).map(e=>({label:e.textContent,fullyVisible:visible(e)})),
        status:document.querySelector('.atelier-secondary-status')?.textContent};
    }
    const topicWindow=box('.forge-topic-window');
    const dualScreen=document.querySelector('.authoring-shell')?.dataset.dualScreen==='true';
    const mapOnly=document.querySelector('.authoring-shell')?.dataset.mapOnly==='true';
    const shell=document.querySelector('.authoring-shell');
    const documentTabs=document.querySelector('.forge-document-tabs');
    const returnLinks=document.querySelector('.gameplay-document-links');
    const backToMap=document.querySelector('.forge-document-heading > button');
    const returnActions=[...(returnLinks?.querySelectorAll('button,a')??[])].filter(presented);
    const inFlow=e=>!!e&&!['absolute','fixed'].includes(getComputedStyle(e).position)&&getComputedStyle(e).transform==='none';
    const tabEvidence=e=>{
      const r=e.getBoundingClientRect(), container=documentTabs?.getBoundingClientRect();
      const overflow=documentTabs&&getComputedStyle(documentTabs).overflowX;
      const contentX=container?r.left-container.left+documentTabs.scrollLeft-documentTabs.clientLeft:0;
      const horizontallyClipped=!!container&&(r.left<container.left||r.right>container.right);
      const reachableByHorizontalScroll=presented(e)&&horizontallyClipped&&['auto','scroll'].includes(overflow)
        &&documentTabs.scrollWidth>documentTabs.clientWidth&&r.width<=documentTabs.clientWidth
        &&contentX>=-1&&contentX+r.width<=documentTabs.scrollWidth+1
        &&r.top>=container.top&&r.bottom<=container.bottom;
      return {key:e.dataset.documentTab,label:e.textContent,current:e.getAttribute('aria-current')==='page',presented:presented(e),fullyVisible:visible(e),reachableByHorizontalScroll,
        rectangle:{x:r.x,y:r.y,width:r.width,height:r.height}};
    };
    const documentNavigation={supported:!!shell?.hasAttribute('data-authoring-document'),zoneOpen:document.documentElement.dataset.forgeZoneOpen==='true',documentKind:shell?.dataset.authoringDocument,
      tabsPresented:!!documentTabs&&presented(documentTabs),tabsInFlow:inFlow(documentTabs),tabsContainerVisible:!!documentTabs&&visible(documentTabs),
      tabs:[...document.querySelectorAll('.forge-document-tabs [data-document-tab]')].map(tabEvidence),
      tabsScroll:documentTabs?{width:documentTabs.clientWidth,scrollWidth:documentTabs.scrollWidth,left:documentTabs.scrollLeft,overflow:getComputedStyle(documentTabs).overflowX}:null,
      backToMapVisible:!!backToMap&&visible(backToMap),
      returnLinksExpected:!!returnLinks?.querySelectorAll('button,a').length,
      returnLinksPresented:!!returnLinks&&presented(returnLinks),returnLinksInFlow:inFlow(returnLinks),
      returnLinks:returnActions.map(e=>({label:e.textContent,fullyVisible:visible(e)}))};
    if (documentNavigation.documentKind==='dialogue') {
      const content=document.querySelector('.forge-content-document');
      const choices=[...(content?.querySelectorAll('.dialogue-outline ul button[aria-controls="gameplay-dialogue-properties"]')??[])];
      const firstChoice=choices[0];
      const centerY=e=>{const r=e.getBoundingClientRect();return r.top+r.height/2;};
      documentNavigation.dialogueLayout={
        measuredAtDesktopWidth:innerWidth>=1100,
        documentScrollTop:content?.scrollTop??null,
        returnsOnSameRow:!!backToMap&&returnActions.every(e=>Math.abs(centerY(e)-centerY(backToMap))<=2),
        choiceCount:choices.length,
        firstChoiceVisible:firstChoice?presented(firstChoice)&&visible(firstChoice):null,
        firstChoiceEnabled:firstChoice?!firstChoice.matches(':disabled'):null,
      };
    }
    const docking=document.querySelector('.forge-topic-window')?.dataset.dock;
    const collapsed=document.querySelector('.forge-topic-window')?.dataset.collapsed==='true';
    const canvasClearOfPanel=!!canvas&&!!topicWindow&&(collapsed||docking==='floating'||canvas.bottom<=topicWindow.y+1||canvas.right<=topicWindow.x+1||canvas.x>=topicWindow.right-1);
    const axisHud=box('.forge-axis-hud'), library=box('.gold-library');
    const palette=document.querySelector('#studio-model-palette');
    const libraryOpen=palette ? presented(palette) && palette.open
      : !!document.querySelector('[data-authoring-tab="objects"]:not([hidden]) .gold-library[open]');
    const modelPalette=palette ? (() => {
      const rect=palette.getBoundingClientRect();
      const isVisible=selector=>{
        const element=palette.querySelector(selector);
        return !!element && presented(element) && visible(element);
      };
      const filterText=(element,text,isDefault,isSelect=false)=>{
        if (!element || !presented(element)) return null;
        const style=getComputedStyle(element);
        const textStyle=isSelect ? style : getComputedStyle(element,'::placeholder');
        const context=document.createElement('canvas').getContext('2d');
        if (!context) return {text,isDefault};
        context.font=textStyle.font || [textStyle.fontStyle,textStyle.fontWeight,textStyle.fontSize,textStyle.fontFamily].join(' ');
        const number=css=>Number.parseFloat(css)||0;
        const textWidth=context.measureText(text).width + [...text].length * number(textStyle.letterSpacing);
        // A native select keeps space for its arrow in addition to its CSS padding.
        const indicatorWidth=isSelect && style.appearance!=='none' ? Math.max(16,number(style.fontSize)*1.25) : 0;
        return {text,isDefault,textWidth,indicatorWidth,
          availableWidth:element.clientWidth-number(style.paddingLeft)-number(style.paddingRight)-indicatorWidth};
      };
      const search=palette.querySelector('input[type="search"]');
      const category=palette.querySelector('select');
      const existing=palette.querySelector('.gold-library-tabs button:nth-of-type(2)')?.getAttribute('aria-pressed')==='true';
      const controls = 'button,input,select,textarea,summary,a[href],[role="button"],[role="slider"]';
      const regions = [
        ['world-tools', '.forge-topic-window'],
        ['tool-band', '.authoring-main-tabs'],
        ['action-console', '.forge-event-console'],
      ];
      const closedTriggerOverlaps = presented(palette) && !libraryOpen
        ? (${measureClosedPaletteTriggerOverlaps.toString()})(palette.querySelector(':scope > summary'),
          regions.flatMap(([region, selector]) => [...(document.querySelector(selector)?.querySelectorAll(controls) ?? [])]
            .map(element => ({ element, region }))),
          {
            viewport: { left:0, top:0, right:innerWidth, bottom:innerHeight },
            presented, style:element => getComputedStyle(element), stackAt:(x,y) => document.elementsFromPoint(x,y),
          })
        : null;
      return {
        presented:presented(palette),
        open:libraryOpen,
        compact:palette.dataset.compact==='true',
        triggerVisible:isVisible(':scope > summary'),
        closedTriggerOverlaps,
        searchVisible:libraryOpen && isVisible('input[type="search"]'),
        categoryVisible:libraryOpen && isVisible('select'),
        placeVisible:libraryOpen && isVisible('.gold-library-actions .authoring-primary'),
        existing,
        libraryLinkVisible:libraryOpen && isVisible('.asset-library-launch'),
        filterText:libraryOpen ? {
          search:filterText(search,search?.placeholder??'',search?.value===''),
          category:filterText(category,category?.selectedOptions[0]?.textContent.trim()??'',category?.value==='',true),
        } : null,
        fullyInsideViewport:rect.left>=0 && rect.top>=0 && rect.right<=innerWidth+1 && rect.bottom<=innerHeight+1,
        canvasClear:!!canvas&&(canvas.bottom<=rect.y+1||canvas.y>=rect.bottom-1||canvas.right<=rect.x+1||canvas.x>=rect.right-1),
      };
    })() : undefined;
    const eventConsole=box('.forge-event-console');
    const consoleClearOfCanvas=!!canvas&&!!eventConsole&&canvas.width>0&&eventConsole.height>0
      &&(canvas.bottom<=eventConsole.y+1||canvas.y>=eventConsole.bottom-1||canvas.right<=eventConsole.x+1||canvas.x>=eventConsole.right-1);
    const axisHudClearOfLibrary=!!axisHud&&(!library?.width||axisHud.bottom<=library.y+1||axisHud.y>=library.bottom-1||axisHud.right<=library.x+1||axisHud.x>=library.right-1);
    const rose = document.querySelector('.forge-compass-cardinals');
    const compass = rose ? {
      heading: document.querySelector('.forge-compass-readout > span')?.textContent,
      transform: getComputedStyle(rose).transform,
    } : null;
    return {resolution:[innerWidth,innerHeight],devicePixelRatio,screenMetrics,active,tabCount:tabs.length,navigationVisible:tabs.every(visible),documentNavigation,panel,canvas,canvasClearOfPanel,docking,dualScreen,mapOnly,
      mapModeAction:!!document.querySelector('.forge-map-mode')&&visible(document.querySelector('.forge-map-mode')),
      dockHidden:!document.querySelector('.authoring-main-tabs')?.getClientRects().length,
      panelsHidden:!document.querySelector('.authoring-scene-tree')?.getClientRects().length&&!document.querySelector('.forge-topic-window')?.getClientRects().length,
      viewportShare:canvas?.width/innerWidth,
      consolePresent:!!eventConsole?.height,eventConsole,consoleClearOfCanvas,
      compassPresent:!!box('.forge-compass')?.height,
      compass,
      axisHudPresent:!!axisHud?.height,axisHudClearOfLibrary,
      libraryGeometry:['.gold-library > summary','.gold-library-filters','.atelier-library-results','.gold-asset-cards','.gold-asset-cards button','.gold-library-actions'].map(selector=>{const e=document.querySelector(selector);if(!e)return {selector};const s=getComputedStyle(e);return {selector,...box(selector),margin:s.margin,padding:s.padding,minHeight:s.minHeight,cssHeight:s.height};}),
      dock:box('.authoring-main-tabs'),topicWindow:box('.forge-topic-window'),
      dockAncestors:(()=>{let e=document.querySelector('.authoring-main-tabs');const a=[];while(e){const s=getComputedStyle(e);a.push({tag:e.tagName,cls:e.className,position:s.position,top:s.top,bottom:s.bottom,overflow:s.overflow,display:s.display});e=e.parentElement;}return a;})(),
      scene:box('.authoring-scene-tree'),library:box('.gold-library'),
      libraryOpen,modelPalette,
      horizontalOverflow:document.documentElement.scrollWidth>innerWidth,
      panelFits:!presented(document.querySelector('.authoring-panel-scroll')) || panel.scrollHeight<=panel.clientHeight,
      libraryCards:[...document.querySelectorAll('.gold-asset-cards button')].map(e=>({label:e.textContent,fullyVisible:visible(e)})),
      pointEditors:[...document.querySelectorAll('.gold-point-editor')].filter(visible).length,
      primaryActions:[...document.querySelectorAll('[data-primary-action],.forge-workspace-welcome button,.authoring-command-bar button,.atelier-object-workspaces button,.atelier-transform-inspector fieldset > button,.atelier-transform-inspector > button,.atelier-building-controls button')].filter(presented).map(e=>({label:e.textContent,fullyVisible:visible(e)})),
      status:document.querySelector('.forge-event-console li')?.textContent,
      pathStatus:document.querySelector('.gold-path-inspector > output')?.textContent,
      inspectorFields,
      textContrastSamples,
      focusEvidence,
      inspectorStatus:[...document.querySelectorAll('.atelier-transform-inspector output,.atelier-transform-inspector [role="alert"]')].filter(e=>e.getClientRects().length>0).map(e=>e.textContent),
      controlStyles:[...document.querySelectorAll('.authoring-primary,.authoring-apply,.authoring-play,.forge-workspaces button[aria-pressed="true"],.authoring-main-tabs button[aria-current="page"],.atelier-object-workspaces button[aria-pressed="true"],.atelier-building-subjects button[aria-pressed="true"]')].filter(e=>!e.closest('[hidden]')&&e.getClientRects().length>0).map(e=>{const s=getComputedStyle(e);return {label:e.textContent,hovered:e.matches(':hover'),disabled:e.disabled,color:s.color,background:s.backgroundImage,opacity:s.opacity,fontSize:s.fontSize};}),
      sourceDiagnostic:document.getElementById('forge-r2-050-projection-diagnostic')?.textContent};
  })()` });
  if (response.exceptionDetails) throw new Error(JSON.stringify(response.exceptionDetails));
  const result = response.result.value;
  if (surface === 'main') {
    result.documentNavigationPassed = documentNavigationVerdict(result);
    result.modelPalettePassed = modelPaletteVerdict(result);
    result.npcMarkerLayout = markerReply.result.value;
    result.npcMarkersPassed = npcMarkersVerdict(result);
  }
  if (surface === 'library' && result.surface !== 'library') throw new Error('Expected the standalone library view');
  if (result.canvas) {
    const {root} = await call('DOM.getDocument', {depth:0});
    const {nodeId} = await call('DOM.querySelector', {nodeId:root.nodeId, selector:'#forge-authoring-canvas'});
    if (!nodeId) throw new Error('Canvas disappeared during layout inspection');
    const {node} = await call('DOM.describeNode', {nodeId});
    result.canvas.backendNodeId = node.backendNodeId;
  }
  result.measurementMode = 'native_window';
  const renderedSha256 = hash(theme.text);
  const sourceSha256 = hash(sourceTheme);
  result.themeEvidence = {
    source: theme.source,
    renderedSha256,
    sourceSha256,
    matchesCurrentSource: theme.source !== 'absent' && renderedSha256 === sourceSha256,
  };
  if (surface !== 'library') Object.assign(result, surface === 'secondary' ? secondaryVerdict(result) : layoutVerdict(result));
  await mkdir(output, { recursive: true });
  result.captureEvidence = { captured: false, complete: false, mode: 'viewport', errors: [] };
  // Preserve geometry even if an oversized native compositor cannot be captured.
  // Missing pixels must stay explicit; a geometry PASS is not a visual PASS.
  await writeFile(path.join(output, `${label}.json`), JSON.stringify(result, null, 2));
  for (const options of [
    { mode: 'viewport', captureBeyondViewport: false },
    { mode: 'beyond_viewport', captureBeyondViewport: true },
    { mode: 'view', fromSurface: false },
  ]) {
    try {
      const { mode, ...params } = options;
      const screenshot = await call('Page.captureScreenshot', { format: 'png', ...params });
      const png = Buffer.from(screenshot.data, 'base64');
      const dimensions = captureDimensions(png, result.resolution, result.devicePixelRatio);
      await writeFile(path.join(output, `${label}.png`), png);
      result.captureEvidence.captured = true;
      result.captureEvidence.mode = mode;
      Object.assign(result.captureEvidence, dimensions);
      if (dimensions.complete) break;
      result.captureEvidence.errors.push(`Partial bitmap: ${dimensions.width}x${dimensions.height}`);
    } catch (error) {
      result.captureEvidence.errors.push(String(error));
    }
  }
  await writeFile(path.join(output, `${label}.json`), JSON.stringify(result, null, 2));
  console.log(JSON.stringify({ ...result, sourceDiagnostic: undefined }, null, 2));
  const geometryComplete = surface === 'library' ? Boolean(result.results) : result.layoutPassed;
  if (!geometryComplete || !result.captureEvidence.complete) process.exitCode = 1;
} finally { socket.close(); }
