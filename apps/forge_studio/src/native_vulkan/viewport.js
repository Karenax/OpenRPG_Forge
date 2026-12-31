// Browser geometry only. The project and all authoring commands stay in Rust.
(() => {
  window.forgeReleaseViewport?.();
  const launch = document.querySelector('button[title^="Modifier la carte en 3D"]');
  const label = launch?.title;
  const caption = launch && [...launch.childNodes].find(n => n.nodeType === Node.TEXT_NODE);
  const text = caption?.data;
  document.documentElement.dataset.vulkanViewport = 'active';
  if (caption) caption.data = 'Session Vulkan';
  let previous = '', pending = false;
  const overlays = 'dialog[open],[role="dialog"],[role="alertdialog"]';
  function measure() {
    if (pending) return;
    const canvas = document.getElementById('forge-authoring-canvas');
    const r = canvas?.getBoundingClientRect();
    const covered = !r || !r.width || !r.height || document.hidden ||
      !canvas.checkVisibility() || Array.from(document.querySelectorAll(overlays)).some(node => {
        if (node.contains(canvas) || !node.checkVisibility()) return false;
        const b = node.getBoundingClientRect();
        return b.width && b.height && b.left < innerWidth && b.top < innerHeight &&
          b.right > 0 && b.bottom > 0;
      });
    const [x,y,right,bottom] = covered ? [0,0,0,0] :
      [0,0,innerWidth,innerHeight]
      .map(n => Math.round(n * devicePixelRatio));
    const viewport = [x,y,Math.max(0,right-x),Math.max(0,bottom-y)];
    const key = viewport.join();
    if (key === previous) return;
    pending = true;
    window.__TAURI__.core.invoke('edit_vulkan', {expected:'__SESSION__', viewport})
      .then(() => { previous = key; }, () => { previous = ''; })
      .finally(() => { pending = false; });
  }
  const timer = setInterval(measure, 100);
  document.addEventListener('visibilitychange', measure);
  window.forgeReleaseViewport = () => {
    clearInterval(timer);
    document.removeEventListener('visibilitychange', measure);
    delete document.documentElement.dataset.vulkanViewport;
    if (launch) { launch.title = label; if (caption) caption.data = text; }
    delete window.forgeReleaseViewport;
  };
  if (launch) launch.title = 'Utilisez le bouton de retour dans la vue 3D pour retrouver WebGPU';
  measure();
})();
