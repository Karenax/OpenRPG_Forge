import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import resolutions from './forge-ui-resolutions.json' with { type: 'json' };
import { layoutVerdict, secondaryVerdict, documentNavigationVerdict, modelPaletteVerdict, measureNpcMarkerIntersections,
  measureClosedPaletteTriggerOverlaps, observeNpcMarkerLayout, npcMarkersVerdict } from './studio-gold-layout-contract.mjs';
import { fullyVisible, presented } from './studio-gold-visibility.mjs';

test('collapsed details exclude content but retain summary and open content', () => {
  const summary = {tagName:'SUMMARY',contains:e=>e.inSummary};
  const details = {tagName:'DETAILS',open:false,children:[summary],parentElement:null};
  const e = {closest:()=>null,getClientRects:()=>[{}],parentElement:details};
  assert.equal(presented(e),false);
  e.inSummary=true;
  assert.equal(presented(e),true);
  e.inSummary=false;
  details.open=true;
  assert.equal(presented(e),true);
  details.parentElement={tagName:'DETAILS',open:false,children:[],parentElement:null};
  assert.equal(presented(e),false);
});

const good = { tabCount:8, active:['water'], navigationVisible:true, horizontalOverflow:false, canvasClearOfPanel:true, axisHudPresent:true, axisHudClearOfLibrary:true,
  canvas:{width:1358,height:846}, panelFits:true, libraryOpen:false, primaryActions:[{fullyVisible:true}], inspectorFields:[] };

async function observeFrames(measure, times) {
  let now = 0, onFrame, onTimeout;
  const observation = observeNpcMarkerLayout(() => measure(now), {
    now: () => now,
    requestFrame: callback => { onFrame = callback; },
    cancelFrame: () => { onFrame = undefined; },
    scheduleFallback: callback => { onTimeout = callback; },
    cancelFallback: () => { onTimeout = undefined; },
  });
  for (const time of times) {
    now = time;
    onFrame();
  }
  onTimeout?.();
  return observation;
}

for (const [width, height] of resolutions) {
  test(`one frame of overlapping map NPC markers fails at ${width}×${height}`, async () => {
    const canvas = {left:20, top:140, right:width - 20, bottom:height - 20};
    const npc = (id, x) => ({id, left:x, right:x + 124, top:150, bottom:180});
    const measure = offset => measureNpcMarkerIntersections([npc('guide', 40), npc('fisher', 164 + offset)], canvas);
    const times = [16, 32, 48, 64, 305];
    const unstable = await observeFrames(time => measure(time === 16 ? -0.5 : 6), times);
    assert.equal(unstable.mode, 'animation_frames');
    assert.deepEqual(unstable.frames.map(frame => frame.elapsedMs), [0, ...times]);
    assert.deepEqual(unstable.frames[1].intersections, [
      {markers:['guide', 'fisher'], left:163.5, top:150, width:0.5, height:30},
    ]);
    assert.equal(unstable.frames.at(-1).intersections.length, 0);
    assert.deepEqual(layoutVerdict({...good, npcMarkerLayout:unstable}), {chromePassed:true, layoutPassed:false});
    assert.equal(layoutVerdict({...dual, npcMarkerLayout:unstable}).layoutPassed, false);

    const stable = await observeFrames(() => measure(0), times);
    assert.ok(stable.frames.every(frame => frame.visibleCount === 2));
    assert.equal(layoutVerdict({...good, npcMarkerLayout:stable}).layoutPassed, true);
    assert.equal(layoutVerdict({...dual, npcMarkerLayout:stable}).layoutPassed, true);
  });
}

test('hidden and absent NPC markers pass while off-canvas overlaps are excluded', async () => {
  const canvas = {left:20, top:140, right:800, bottom:650};
  const outside = [{id:'a', left:0, top:0, right:40, bottom:50}, {id:'b', left:10, top:0, right:50, bottom:50}];
  assert.deepEqual(measureNpcMarkerIntersections(outside, canvas), {visibleCount:0, intersections:[]});
  const hidden = await observeFrames(() => measureNpcMarkerIntersections([], canvas), [16, 305]);
  assert.equal(npcMarkersVerdict({npcMarkerLayout:hidden}), true);
  assert.equal(npcMarkersVerdict({npcMarkerLayout:{...hidden, frames:[]}}), false);
});

test('when animation frames are suspended the inspector checks the current visible geometry', async () => {
  const snapshot = await observeFrames(() => ({visibleCount:2, intersections:[]}), []);
  assert.equal(snapshot.mode, 'current_frame');
  assert.equal(npcMarkersVerdict({npcMarkerLayout:snapshot}), true);
  const overlapped = await observeFrames(() => ({visibleCount:2, intersections:[{}]}), []);
  assert.equal(npcMarkersVerdict({npcMarkerLayout:overlapped}), false);
});

const documentNavigation = {supported:true,zoneOpen:true,documentKind:'map',tabsPresented:true,tabsInFlow:true,tabsContainerVisible:true,
  tabs:Array.from({length:5},(_,index)=>({current:index===0,presented:true,fullyVisible:true,reachableByHorizontalScroll:false})),
  returnLinksPresented:false,returnLinksInFlow:true,returnLinks:[]};
test('open document navigation participates in the real layout verdict', () => {
  assert.equal(layoutVerdict({...good,documentNavigation}).layoutPassed,true);
  for (const delta of [{tabsInFlow:false},{tabsContainerVisible:false},{tabsPresented:false},{tabs:[]},
    {tabs:documentNavigation.tabs.map((tab,index)=>index===0?{...tab,fullyVisible:false}:tab)}]) {
    const observation={...documentNavigation,...delta};
    assert.equal(documentNavigationVerdict({documentNavigation:observation}),false);
    assert.equal(layoutVerdict({...good,documentNavigation:observation}).layoutPassed,false);
  }
});
test('an inactive tab may use the internal horizontal scroller, but the active tab must be pointable', () => {
  const tabs=documentNavigation.tabs.map((tab,index)=>index===4?{...tab,fullyVisible:false,reachableByHorizontalScroll:true}:tab);
  assert.equal(documentNavigationVerdict({documentNavigation:{...documentNavigation,tabs}}),true);
  assert.equal(documentNavigationVerdict({documentNavigation:{...documentNavigation,tabs:tabs.map((tab,index)=>index===4?{...tab,reachableByHorizontalScroll:false}:tab)}}),false);
  assert.equal(documentNavigationVerdict({documentNavigation:{...documentNavigation,tabs:tabs.map((tab,index)=>({...tab,current:index===4}))}}),false);
});
test('welcome hides document tabs and dialogue navigation rather than merely moving them offscreen', () => {
  const welcome={...documentNavigation,zoneOpen:false,tabsPresented:false,tabsContainerVisible:false,
    tabs:documentNavigation.tabs.map(tab=>({...tab,presented:false,fullyVisible:false}))};
  assert.equal(documentNavigationVerdict({documentNavigation:welcome}),true);
  for (const delta of [{tabsPresented:true},{returnLinksPresented:true},
    {tabs:welcome.tabs.map((tab,index)=>index===1?{...tab,presented:true}:tab)}]) {
    assert.equal(documentNavigationVerdict({documentNavigation:{...welcome,...delta}}),false);
  }
});
test('dialogue return links must remain in flow and pointable, including with a valid tab strip', () => {
  const dialogue={...documentNavigation,documentKind:'dialogue',backToMapVisible:true,returnLinksExpected:true,returnLinksPresented:true,returnLinksInFlow:true,
    returnLinks:[{fullyVisible:true}]};
  assert.equal(documentNavigationVerdict({documentNavigation:dialogue}),true);
  assert.equal(documentNavigationVerdict({documentNavigation:{...dialogue,returnLinksExpected:false,returnLinksPresented:false,returnLinks:[]}}),true);
  for (const delta of [{backToMapVisible:false},{backToMapVisible:undefined},{returnLinksPresented:false},{returnLinksInFlow:false},{returnLinks:[]},
    {returnLinks:[{fullyVisible:false}]},{returnLinks:[{}]}]) {
    assert.equal(documentNavigationVerdict({documentNavigation:{...dialogue,...delta}}),false);
  }
});
test('desktop dialogue keeps the return actions aligned and the first player choice pointable', () => {
  const dialogue={...documentNavigation,documentKind:'dialogue',backToMapVisible:true,
    returnLinksExpected:true,returnLinksPresented:true,returnLinks:[{fullyVisible:true}]};
  const dialogueLayout={measuredAtDesktopWidth:true,returnsOnSameRow:true,choiceCount:2,
    firstChoiceVisible:true,firstChoiceEnabled:true};
  const verdict=delta=>documentNavigationVerdict({documentNavigation:{...dialogue,dialogueLayout:{...dialogueLayout,...delta}}});
  assert.equal(verdict({}),true);
  for (const delta of [{returnsOnSameRow:false},{firstChoiceVisible:false},{firstChoiceEnabled:false},{choiceCount:undefined}]) {
    assert.equal(verdict(delta),false);
  }
  assert.equal(verdict({choiceCount:0,firstChoiceVisible:null,firstChoiceEnabled:null}),true);
  assert.equal(verdict({measuredAtDesktopWidth:false,returnsOnSameRow:false}),true);
});
test('an active content document uses its own layout evidence', () => {
  const document={...documentNavigation,documentKind:'dialogue',backToMapVisible:true,
    returnLinksExpected:false,returnLinksPresented:false};
  const result={documentNavigation:document,canvas:null,horizontalOverflow:false};
  assert.deepEqual(layoutVerdict(result), {chromePassed:true,layoutPassed:true});
  assert.equal(layoutVerdict({...result,horizontalOverflow:true}).layoutPassed,false);
  assert.equal(layoutVerdict({...result,documentNavigation:{...document,backToMapVisible:false}}).layoutPassed,false);
});
test('a script opened directly needs its header return but has no invented contextual destination', () => {
  const script={...documentNavigation,documentKind:'script',backToMapVisible:true,returnLinksExpected:false,
    returnLinksPresented:false,returnLinks:[]};
  assert.equal(documentNavigationVerdict({documentNavigation:script}),true);
  assert.equal(documentNavigationVerdict({documentNavigation:{...script,backToMapVisible:false}}),false);
  assert.equal(documentNavigationVerdict({documentNavigation:{...script,returnLinksExpected:true}}),false);
});
test('historical observations retain their previous policy; new incomplete observations fail', () => {
  assert.equal(documentNavigationVerdict(good),true);
  assert.equal(documentNavigationVerdict({documentNavigation:{supported:false}}),true);
  assert.equal(documentNavigationVerdict({documentNavigation:{supported:true}}),false);
});
test('an open library cannot clip the cards vertically', () => {
  assert.equal(layoutVerdict({...good,libraryOpen:true,library:{scrollHeight:285,clientHeight:255}}).layoutPassed,false);
  assert.equal(layoutVerdict({...good,libraryOpen:true,library:{scrollHeight:255,clientHeight:255}}).layoutPassed,true);
});
test('the model palette stays accessible without covering the terrain', () => {
  const documentNavigation={zoneOpen:true,documentKind:'map'};
  const modelPalette={presented:true,open:false,triggerVisible:true,searchVisible:false,placeVisible:false,
    canvasClear:true,fullyInsideViewport:true};
  assert.equal(modelPaletteVerdict({documentNavigation,modelPalette}),true);
  const opened={...modelPalette,open:true,searchVisible:true,placeVisible:true,
    categoryVisible:true,libraryLinkVisible:true,existing:false};
  assert.equal(modelPaletteVerdict({documentNavigation,modelPalette:opened}),true);
  for (const field of ['triggerVisible','searchVisible','placeVisible','categoryVisible','libraryLinkVisible',
    'canvasClear','fullyInsideViewport']) {
    assert.equal(modelPaletteVerdict({documentNavigation,modelPalette:{...opened,[field]:false}}),false);
  }
  const placed={...opened,existing:true,placeVisible:false,categoryVisible:false};
  assert.equal(modelPaletteVerdict({documentNavigation,modelPalette:placed}),true);
  assert.equal(modelPaletteVerdict({documentNavigation,modelPalette:{...placed,placeVisible:true}}),false);
});
test('the closed palette trigger may not cover a control in the tools or lower band', () => {
  const documentNavigation = {zoneOpen:true,documentKind:'map'};
  const palette = {presented:true,open:false,triggerVisible:true,searchVisible:false,placeVisible:false,
    canvasClear:true,fullyInsideViewport:true};
  const result = {...good, documentNavigation, modelPalette:palette};
  assert.equal(modelPaletteVerdict(result), true);
  assert.equal(modelPaletteVerdict({...result,modelPalette:{...palette,closedTriggerOverlaps:[]}}), true);
  assert.equal(modelPaletteVerdict({...result,modelPalette:{...palette,closedTriggerOverlaps:null}}), false);
  for (const region of ['world-tools', 'tool-band', 'action-console']) {
    const modelPalette = {...palette,closedTriggerOverlaps:[{region,label:'Examiner le tracé'}]};
    assert.equal(layoutVerdict({...result,modelPalette}).layoutPassed, false);
  }
});
test('palette overlap measurement excludes hidden, clipped and obscured controls', () => {
  const makeElement = (label, left, right, options = {}) => ({
    tagName: options.tag ?? 'BUTTON',
    parentElement: options.parent ?? null,
    textContent: label,
    labels: options.labels,
    contains(hit) { return hit === this; },
    getAttribute: () => null,
    getBoundingClientRect: () => ({left,top:630,right,bottom:652}),
    visible: options.visible ?? true,
    opacity: options.opacity ?? '1',
  });
  const trigger = makeElement('Modèles', 1175, 1272, {tag:'SUMMARY'});
  const action = makeElement('Examiner le tracé', 996, 1258);
  const field = makeElement('', 1210, 1258, {tag:'INPUT',labels:[{textContent:'Largeur (m)'}]});
  const edge = makeElement('Toucher sans recouvrir', 1130, 1175);
  const hidden = makeElement('Commande masquée', 1210, 1258, {visible:false});
  const transparent = makeElement('Commande transparente', 1210, 1258, {parent:{opacity:'0'}});
  const clipped = makeElement('Hors de la fenêtre défilante', 1210, 1258);
  const opaqueOverlay = makeElement('Autre panneau', 1180, 1260);
  const overlapped = element => measureClosedPaletteTriggerOverlaps(trigger, [{element,region:'world-tools'}], {
    viewport:{left:0,top:0,right:1920,bottom:1080},
    presented:e=>e.visible,
    style:e=>({visibility:'visible',opacity:e.opacity}),
    stackAt:()=>element===clipped ? [trigger] : element===field ? [opaqueOverlay,trigger,field] : [trigger,element],
  });
  assert.deepEqual(overlapped(action), [
    {region:'world-tools',tag:'button',label:'Examiner le tracé',left:1175,top:630,width:83,height:22},
  ]);
  for (const element of [trigger,edge,hidden,transparent,clipped,field]) assert.deepEqual(overlapped(element), []);
  const lowerBand = measureClosedPaletteTriggerOverlaps(trigger, [{element:field,region:'tool-band'}], {
    viewport:{left:0,top:0,right:1920,bottom:1080},
    presented:()=>true,
    style:()=>({visibility:'visible',opacity:'1'}),
    stackAt:()=>[trigger,field],
  });
  assert.equal(lowerBand[0]?.label,'Largeur (m)');
  assert.equal(lowerBand[0]?.region,'tool-band');
});
test('the palette is absent from content documents, map-only mode and zones not yet opened', () => {
  const modelPalette={presented:false,triggerVisible:false};
  for (const state of [{documentNavigation:{zoneOpen:true,documentKind:'gameplay'}},
    {documentNavigation:{zoneOpen:true,documentKind:'map'},mapOnly:true},
    {documentNavigation:{zoneOpen:false,documentKind:'map'}}]) {
    assert.equal(modelPaletteVerdict({...state,modelPalette}),true);
    assert.equal(modelPaletteVerdict({...state,modelPalette:{...modelPalette,triggerVisible:true}}),false);
  }
});
test('compact filters must fit their default text inside pointable controls', () => {
  const documentNavigation={zoneOpen:true,documentKind:'map'};
  const modelPalette={presented:true,open:true,compact:true,triggerVisible:true,searchVisible:true,
    placeVisible:true,categoryVisible:true,libraryLinkVisible:true,existing:false,canvasClear:true,fullyInsideViewport:true};
  const goodText={
    search:{isDefault:true,text:'Rechercher un modèle…',textWidth:126,availableWidth:150,indicatorWidth:0},
    category:{isDefault:true,text:'Toutes les catégories',textWidth:111,availableWidth:130,indicatorWidth:16},
  };
  const verdict=filterText=>modelPaletteVerdict({documentNavigation,modelPalette:{...modelPalette,filterText}});
  assert.equal(verdict(undefined),true);
  assert.equal(verdict(goodText),true);
  assert.equal(verdict({...goodText,search:{...goodText.search,availableWidth:115}}),false);
  assert.equal(verdict({...goodText,category:{...goodText.category,availableWidth:105}}),false);
  assert.equal(verdict({...goodText,category:null}),false);
  assert.equal(verdict({...goodText,search:{...goodText.search,isDefault:false,availableWidth:60}}),true);
});
test('Objects with a collapsed palette cannot shift the reserved console over the canvas', async () => {
  const objects={...good,active:['objects'],libraryOpen:false,consoleClearOfCanvas:true};
  assert.equal(layoutVerdict(objects).layoutPassed,true);
  assert.equal(layoutVerdict({...objects,consoleClearOfCanvas:false}).layoutPassed,false);
  const css=await readFile(new URL('../apps/forge_studio/src/authoring_gold.css',import.meta.url),'utf8');
  const consoleRules=[...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter(([,selector])=>selector.includes('.gold-review-status'));
  assert.ok(consoleRules.length>0);
  for (const [,selector,body] of consoleRules) {
    assert.doesNotMatch(body, /(?:^|;)\s*(?:top|right|bottom|left)\s*:/, `Obsolete console offset: ${selector.trim()}`);
  }
});
test('a usable baseline passes', () => assert.equal(layoutVerdict(good).layoutPassed, true));
test('a docked panel cannot cover a correctly sized map', () => {
  assert.equal(layoutVerdict({...good,canvasClearOfPanel:false}).layoutPassed,false);
  assert.equal(layoutVerdict({...good,canvasClearOfPanel:undefined}).layoutPassed,false);
});
test('overflow cannot be hidden behind a chrome pass', () => {
  assert.deepEqual(layoutVerdict({...good,panelFits:false}), {chromePassed:true,layoutPassed:false});
});
test('an offscreen main action fails even if panel metrics fit', () => {
  assert.equal(layoutVerdict({...good,primaryActions:[{fullyVisible:false}]}).layoutPassed, false);
});
test('missing observations fail closed', () => {
  assert.equal(layoutVerdict({...good,panelFits:undefined}).layoutPassed, false);
  assert.equal(layoutVerdict({...good,primaryActions:undefined}).layoutPassed, false);
});
test('old tab count, missing navigation and undersized canvas fail', () => {
  for (const delta of [{tabCount:7},{active:[]},{navigationVisible:false},
    {horizontalOverflow:true},{canvas:{width:600,height:846}},{canvas:null}]) {
    assert.equal(layoutVerdict({...good,...delta}).layoutPassed, false);
  }
});

const dual = {...good,dualScreen:true,mapOnly:true,mapModeAction:true,dockHidden:true,panelsHidden:true,viewportShare:0.98,
  navigationVisible:false,canvasClearOfPanel:false,consolePresent:true,compassPresent:true};
test('the XYZ reference cannot be hidden by the asset library', () => {
  assert.equal(layoutVerdict({...good,axisHudClearOfLibrary:false}).layoutPassed,false);
  assert.equal(layoutVerdict({...dual,axisHudClearOfLibrary:false}).layoutPassed,false);
});
test('dual-screen map-only mode retains feedback and recovery action', () => {
  assert.equal(layoutVerdict(dual).layoutPassed,true);
  for (const delta of [{dockHidden:false},{panelsHidden:false},{viewportShare:0.82},{mapModeAction:false},
    {consolePresent:false},{compassPresent:false},{axisHudPresent:false},{primaryActions:[{fullyVisible:false}]}]) {
    assert.equal(layoutVerdict({...dual,...delta}).layoutPassed,false);
  }
});
test('dual-screen mode shows both real side panels by default', () => {
  const withPanels = {...dual,mapOnly:false,panelsHidden:false,viewportShare:0.67,
    canvasClearOfPanel:true,scene:{width:200},topicWindow:{width:310}};
  assert.equal(layoutVerdict(withPanels).layoutPassed,true);
  for (const delta of [{panelsHidden:true},{scene:{width:100}},{topicWindow:{width:150}},
    {canvasClearOfPanel:false},{canvas:{width:500,height:846}}]) {
    assert.equal(layoutVerdict({...withPanels,...delta}).layoutPassed,false);
  }
});

const child = {};
const element = {
  getBoundingClientRect: () => ({x:10,y:10,left:10,top:10,right:110,bottom:50,width:100,height:40}),
  contains: node => node === child,
};
test('visible controls accept their own text child as a hit target', () => {
  assert.equal(fullyVisible(element,1920,1080,()=>child),true);
});
test('a clipped or covered control fails even with valid viewport bounds', () => {
  assert.equal(fullyVisible(element,1920,1080,()=>null),false);
  assert.equal(fullyVisible(element,1920,1080,(x,y)=>x<20&&y<20?{}:element),false);
});
test('offscreen controls fail without invoking hit testing', () => {
  assert.equal(fullyVisible(element,100,1080,()=>{throw new Error('unreachable');}),false);
});
for (const [width, height] of resolutions) {
  test(`document actions at ${width}×${height} must be inside the viewport and pointable`, () => {
    const offscreen = {...element, getBoundingClientRect: () => ({
      x:10,y:height - 10,left:10,top:height - 10,right:110,bottom:height + 30,width:100,height:40,
    })};
    assert.equal(fullyVisible(offscreen,width,height,()=>offscreen),false);
    const popover = {};
    assert.equal(fullyVisible(element,width,height,()=>popover),false);
    assert.equal(fullyVisible(element,width,height,()=>element),true);
  });
}

const detached = {surface:'secondary',horizontalOverflow:false,inspectorFits:true,
  mapModeAction:true,
  topicSelection:Array.from({length:8},(_,i)=>({pressed:i===5?'true':'false'})),
  panes:[0,300,600].map(x=>({x,right:x+280,width:280,height:600,visible:true})),
  primaryActions:Array.from({length:9},()=>({fullyVisible:true})), inspectorFields:[]};
test('secondary requires three separated panes and all subject actions',()=>{
  assert.equal(secondaryVerdict(detached).layoutPassed,true);
  for(const delta of [{inspectorFits:false},{horizontalOverflow:true},{mapModeAction:false},{primaryActions:[]},{topicSelection:[]},
    {topicSelection:detached.topicSelection.map(t=>({pressed:t.pressed==='true'?'':null}))},
    {panes:[...detached.panes.slice(0,2),{...detached.panes[2],x:400}]}]) {
    assert.equal(secondaryVerdict({...detached,...delta}).layoutPassed,false);
  }
});

test('inspector fields must be measured and fully visible on both surfaces',()=>{
  for(const [baseline,verdict] of [[good,layoutVerdict],[detached,secondaryVerdict]]) {
    assert.equal(verdict({...baseline,inspectorFields:[{fullyVisible:true}]}).layoutPassed,true);
    for(const inspectorFields of [undefined,[{}],[{fullyVisible:false}]]) {
      assert.equal(verdict({...baseline,inspectorFields}).layoutPassed,false);
    }
  }
});
