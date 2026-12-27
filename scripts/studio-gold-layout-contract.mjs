// Qualification policy, not application logic. Every reported condition is required.
export function measureNpcMarkerIntersections(markers, canvas) {
  const visible = markers.map(({ id, left, top, right, bottom }) => ({
    id,
    left: Math.max(left, canvas.left),
    top: Math.max(top, canvas.top),
    right: Math.min(right, canvas.right),
    bottom: Math.min(bottom, canvas.bottom),
  })).filter(rect => rect.left < rect.right && rect.top < rect.bottom);
  const intersections = [];
  for (const [index, a] of visible.entries()) {
    for (let next = index + 1; next < visible.length; next++) {
      const b = visible[next];
      const left = Math.max(a.left, b.left), top = Math.max(a.top, b.top);
      const width = Math.min(a.right, b.right) - left;
      const height = Math.min(a.bottom, b.bottom) - top;
      if (width > 0 && height > 0) intersections.push({ markers: [a.id, b.id], left, top, width, height });
    }
  }
  return { visibleCount: visible.length, intersections };
}

export function measureClosedPaletteTriggerOverlaps(trigger, candidates, { viewport, presented, style, stackAt }) {
  const painted = element => {
    if (!presented(element) || style(element).visibility !== 'visible') return false;
    for (let ancestor = element; ancestor; ancestor = ancestor.parentElement) {
      if (Number(style(ancestor).opacity) === 0) return false;
    }
    return true;
  };
  if (!trigger || !painted(trigger)) return [];
  const button = trigger.getBoundingClientRect();
  const overlaps = [];
  for (const { element, region } of candidates) {
    if (trigger.contains(element) || !painted(element)) continue;
    const control = element.getBoundingClientRect();
    const left = Math.max(button.left, control.left, viewport.left);
    const right = Math.min(button.right, control.right, viewport.right);
    const top = Math.max(button.top, control.top, viewport.top);
    const bottom = Math.min(button.bottom, control.bottom, viewport.bottom);
    const width = right - left, height = bottom - top;
    if (width <= 0 || height <= 0) continue;
    // Both elements must be painted at the same point. The browser excludes
    // clipped content and includes controls behind the trigger in the hit stack.
    const sharesHit = (fx, fy) => {
      const stack = stackAt(left + width * fx, top + height * fy);
      if (!stack.length || !(trigger.contains(stack[0]) || element.contains(stack[0]))) return false;
      return stack.some(hit => trigger.contains(hit)) && stack.some(hit => element.contains(hit));
    };
    if (![[0.5, 0.5], [0.1, 0.1], [0.9, 0.1], [0.1, 0.9], [0.9, 0.9]].some(([x, y]) => sharesHit(x, y))) continue;
    const label = element.getAttribute('aria-label') ?? element.labels?.[0]?.textContent ?? element.textContent;
    overlaps.push({ region, tag: element.tagName.toLowerCase(), label: label.trim(), left, top, width, height });
  }
  return overlaps;
}

export function observeNpcMarkerLayout(measure, {
  requestFrame = callback => requestAnimationFrame(callback),
  cancelFrame = id => cancelAnimationFrame(id),
  scheduleFallback = (callback, delay) => setTimeout(callback, delay),
  cancelFallback = id => clearTimeout(id),
  now = () => performance.now(),
} = {}) {
  return new Promise(resolve => {
    const start = now();
    const frames = [{ elapsedMs: 0, ...measure() }];
    let frameId;
    const finish = () => {
      cancelFallback(fallbackId);
      cancelFrame(frameId);
      resolve({ units: 'css_pixels', mode: frames.length > 1 ? 'animation_frames' : 'current_frame', frames });
    };
    const fallbackId = scheduleFallback(finish, 1000);
    const sampleFrame = () => {
      const elapsedMs = now() - start;
      frames.push({ elapsedMs, ...measure() });
      if (elapsedMs >= 300) finish();
      else frameId = requestFrame(sampleFrame);
    };
    frameId = requestFrame(sampleFrame);
  });
}

export function npcMarkersVerdict(result) {
  const evidence = result.npcMarkerLayout;
  // Only legacy receipts predate this measurement. New inspections record
  // zero visible markers when the map or the overlay is hidden.
  if (evidence === undefined) return true;
  const frames = evidence?.frames;
  if (evidence?.units !== 'css_pixels' || !Array.isArray(frames)) return false;
  if (evidence.mode === 'current_frame' ? frames.length !== 1
    : evidence.mode !== 'animation_frames' || frames.length < 2) return false;
  return frames.every(frame => Number.isInteger(frame?.visibleCount) && frame.visibleCount >= 0
    && Number.isFinite(frame.elapsedMs) && frame.elapsedMs >= 0
    && Array.isArray(frame.intersections) && frame.intersections.length === 0);
}

export function documentNavigationVerdict(result) {
  const navigation = result.documentNavigation;
  // Historical receipts and themes predate document navigation. New inspector
  // observations explicitly identify whether that capability is present.
  if (navigation === undefined || navigation.supported === false) return true;
  if (navigation.supported !== true || typeof navigation.zoneOpen !== 'boolean') return false;
  if (!navigation.zoneOpen) {
    return navigation.tabsPresented === false && Array.isArray(navigation.tabs)
      && navigation.tabs.every(tab => tab.presented === false)
      && navigation.returnLinksPresented === false;
  }
  const tabs = navigation.tabs;
  const tabsPassed = navigation.tabsPresented === true && navigation.tabsInFlow === true
    && navigation.tabsContainerVisible === true && Array.isArray(tabs) && tabs.length === 5
    && tabs.filter(tab => tab.current === true).length === 1
    && tabs.every(tab => tab.presented === true
      && (tab.fullyVisible === true || (tab.current === false && tab.reachableByHorizontalScroll === true)))
    && tabs.find(tab => tab.current)?.fullyVisible === true;
  if (!tabsPassed || !['map', 'gameplay', 'dialogue', 'quest', 'script'].includes(navigation.documentKind)) return false;
  if (navigation.documentKind === 'map') return navigation.returnLinksPresented === false;
  if (navigation.backToMapVisible !== true) return false;
  const dialogue = navigation.dialogueLayout;
  if (navigation.documentKind === 'dialogue' && dialogue?.measuredAtDesktopWidth === true) {
    if (dialogue.returnsOnSameRow !== true || !Number.isInteger(dialogue.choiceCount) || dialogue.choiceCount < 0) return false;
    if (dialogue.choiceCount > 0 && (dialogue.firstChoiceVisible !== true || dialogue.firstChoiceEnabled !== true)) return false;
  }
  if (navigation.returnLinksExpected === false) return navigation.returnLinksPresented === false
    && Array.isArray(navigation.returnLinks) && navigation.returnLinks.length === 0;
  if (navigation.returnLinksExpected !== true) return false;
  return navigation.returnLinksPresented === true && navigation.returnLinksInFlow === true
    && Array.isArray(navigation.returnLinks) && navigation.returnLinks.length > 0
    && navigation.returnLinks.every(link => link.fullyVisible === true);
}

export function modelPaletteVerdict(result) {
  const palette = result.modelPalette;
  // Historical receipts predate the independent tray.
  if (palette === undefined) return true;
  const navigation = result.documentNavigation;
  if (!navigation || typeof navigation.zoneOpen !== 'boolean') return false;
  const expected = navigation.zoneOpen && navigation.documentKind === 'map' && result.mapOnly !== true;
  if (!expected) return palette.presented === false && palette.triggerVisible === false;
  if (palette.presented !== true || palette.triggerVisible !== true || palette.canvasClear !== true
    || palette.fullyInsideViewport !== true || typeof palette.open !== 'boolean') return false;
  if (!palette.open) return palette.searchVisible === false && palette.placeVisible === false
    && (palette.closedTriggerOverlaps === undefined
      || (Array.isArray(palette.closedTriggerOverlaps) && palette.closedTriggerOverlaps.length === 0));
  if (palette.searchVisible !== true || palette.libraryLinkVisible !== true
    || typeof palette.existing !== 'boolean') return false;
  // A control can be entirely inside the window while its label is clipped
  // within the input or the native select. Older receipts lack text metrics.
  if (palette.compact === true && palette.filterText !== undefined) {
    const textFits = field => typeof field?.isDefault === 'boolean'
      && (!field.isDefault || (typeof field.text === 'string' && field.text.length > 0
        && Number.isFinite(field.textWidth) && field.textWidth > 0
        && Number.isFinite(field.availableWidth) && field.textWidth <= field.availableWidth + 1));
    if (!textFits(palette.filterText?.search)
      || (!palette.existing && !textFits(palette.filterText?.category))) return false;
  }
  return palette.existing ? palette.categoryVisible === false && palette.placeVisible === false
    : palette.categoryVisible === true && palette.placeVisible === true;
}

export function layoutVerdict(result) {
  const documentNavigationPassed = documentNavigationVerdict(result);
  const npcMarkersPassed = npcMarkersVerdict(result);
  const modelPalettePassed = modelPaletteVerdict(result);
  if (result.documentNavigation?.zoneOpen === true
    && ['gameplay', 'dialogue', 'quest', 'script'].includes(result.documentNavigation.documentKind)) {
    return {chromePassed: documentNavigationPassed,
      layoutPassed: documentNavigationPassed && result.horizontalOverflow === false && npcMarkersPassed && modelPalettePassed};
  }
  // Older receipts did not measure console geometry; all new inspections do.
  const consoleClearOfCanvas = result.consoleClearOfCanvas === undefined || result.consoleClearOfCanvas === true;
  if (result.dualScreen) {
    const mapOnlyPassed = result.mapOnly === true && result.panelsHidden === true
      && result.viewportShare >= 0.90 && result.canvas?.height > 350;
    const panelsPassed = result.mapOnly === false && result.panelsHidden === false
      && result.scene?.width >= 150 && result.topicWindow?.width >= 250
      && result.canvas?.width > 600 && result.canvas?.height > 350
      && result.canvasClearOfPanel === true;
    const chromePassed = result.tabCount === 8 && result.active.length === 1
      && result.dockHidden === true && result.mapModeAction === true
      && result.horizontalOverflow === false && (mapOnlyPassed || panelsPassed) && documentNavigationPassed;
    return {
      chromePassed,
    layoutPassed: chromePassed && result.consolePresent === true && consoleClearOfCanvas && npcMarkersPassed && modelPalettePassed
        && result.compassPresent === true && result.axisHudPresent === true && result.axisHudClearOfLibrary === true
        && Array.isArray(result.primaryActions)
        && result.primaryActions.every(action => action.fullyVisible === true)
        && Array.isArray(result.inspectorFields)
        && result.inspectorFields.every(field => field.fullyVisible === true),
    };
  }
  const chromePassed = result.tabCount === 8 && result.active.length === 1
    && result.navigationVisible && !result.horizontalOverflow && result.canvasClearOfPanel === true
    && result.canvas?.width > 600 && result.canvas?.height > 350 && documentNavigationPassed;
  return {
    chromePassed,
    layoutPassed: chromePassed && result.panelFits === true && result.axisHudPresent === true && result.axisHudClearOfLibrary === true && consoleClearOfCanvas && npcMarkersPassed && modelPalettePassed
      && (result.libraryOpen === false || (result.libraryOpen === true
        && result.library?.scrollHeight <= result.library?.clientHeight))
      && Array.isArray(result.primaryActions)
      && result.primaryActions.every(action => action.fullyVisible === true)
      && Array.isArray(result.inspectorFields)
      && result.inspectorFields.every(field => field.fullyVisible === true),
  };
}

export function secondaryVerdict(result) {
  const panes = result.panes;
  const chromePassed = result.surface === 'secondary'
    && Array.isArray(result.topicSelection) && result.topicSelection.length === 8
    && result.topicSelection.filter(t => t.pressed === 'true').length === 1
    && result.topicSelection.every(t => ['true','false'].includes(t.pressed))
    && Array.isArray(panes) && panes.length === 3
    && panes.every(p => p.visible === true && p.width >= 200 && p.height >= 350)
    && panes.slice(1).every((p,i) => p.x >= panes[i].right)
    && result.horizontalOverflow === false && result.mapModeAction === true;
  return {chromePassed,layoutPassed:chromePassed && result.inspectorFits === true
    && Array.isArray(result.primaryActions) && result.primaryActions.length >= 9
    && result.primaryActions.every(action => action.fullyVisible === true)
    && Array.isArray(result.inspectorFields)
    && result.inspectorFields.every(field => field.fullyVisible === true)};
}
