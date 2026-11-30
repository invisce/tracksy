/** Opt-in, local-only frame evidence while manually scrolling the stress preview. */
export function measureWorkspace(node: HTMLElement) {
  if (!import.meta.env.DEV || !new URLSearchParams(location.search).has('measure')) return () => {};
  let frame = 0, last = 0, moved = 0, events = 0, maxRows = 0;
  const intervals: number[] = [];
  const sample = (now: number) => {
    if (last && document.visibilityState === 'visible') intervals.push(now-last);
    last = now;
    maxRows = Math.max(maxRows,node.querySelectorAll('.track-row,.album-spine').length);
    if (now-moved < 500) frame = requestAnimationFrame(sample);
    else {
      const sorted = intervals.slice().sort((a,b)=>a-b);
      document.documentElement.dataset.tracksyScrollEvidence = JSON.stringify({frames:sorted.length,scrollEvents:events,medianMs:sorted[Math.floor(sorted.length*.5)] || 0,p95Ms:sorted[Math.floor(sorted.length*.95)] || 0,over33ms:sorted.filter(n=>n>33.4).length,maxRows,visibility:document.visibilityState});
      frame = 0; last = 0;
    }
  };
  const scroll = () => { events++; moved = performance.now(); if (!frame) frame = requestAnimationFrame(sample); };
  node.addEventListener('scroll',scroll,{passive:true});
  return () => { node.removeEventListener('scroll',scroll); cancelAnimationFrame(frame); };
}
