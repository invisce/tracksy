import { tick } from 'svelte';

let active: ViewTransition | undefined;
let updating = false;
let revision = 0;
export const motionDuration = (ms: number) => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches || ['reduced','off'].includes(document.documentElement.dataset.motion||'') ? 0 : ms;

/** Keep layout changes together, including nested navigation actions. */
export function morph(update: () => void) {
  if (updating) { update(); return; }
  const request = ++revision;
  active?.skipTransition();
  if (!document.startViewTransition || motionDuration(1)===0) {
    update(); return;
  }
  const transition = document.startViewTransition(async () => {
    if (request !== revision) return;
    updating = true;
    try { update(); } finally { updating = false; }
    await tick();
  });
  active = transition;
  // A rapid reversal or a hidden window can skip the visual transition.
  void transition.ready.catch(() => {});
  void transition.finished.finally(() => { if (active === transition) active = undefined; }).catch(() => {});
}
