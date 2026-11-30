import { afterEach, describe, expect, it, vi } from 'vitest';
import { morph } from './motion';

afterEach(() => {
  Reflect.deleteProperty(document, 'startViewTransition');
  Reflect.deleteProperty(window, 'matchMedia');
});

function installTransition() {
  const callbacks: Array<() => Promise<void>> = [];
  const transitions: Array<{ ready: Promise<void>; finished: Promise<void>; skipTransition: ReturnType<typeof vi.fn> }> = [];
  const start = vi.fn((callback: () => Promise<void>) => {
    callbacks.push(callback);
    const transition = { ready: Promise.resolve(), finished: new Promise<void>(() => {}), skipTransition: vi.fn() };
    transitions.push(transition);
    return transition;
  });
  Object.defineProperty(document, 'startViewTransition', { value: start, configurable: true });
  return { start, callbacks, transitions };
}

describe('workspace motion', () => {
  it('still updates immediately when the platform has no view transitions', () => {
    const update = vi.fn();
    morph(update);
    expect(update).toHaveBeenCalledOnce();
  });
  it('respects reduced motion without delaying the interaction', () => {
    const { start } = installTransition();
    Object.defineProperty(window, 'matchMedia', { value: () => ({ matches: true }), configurable: true });
    const update = vi.fn();
    morph(update);
    expect(start).not.toHaveBeenCalled();
    expect(update).toHaveBeenCalledOnce();
  });
  it('groups nested navigation into one morph and flushes the new layout', async () => {
    const { start, callbacks } = installTransition();
    const update = vi.fn();
    morph(() => morph(update));
    expect(update).not.toHaveBeenCalled();
    await callbacks[0]();
    expect(update).toHaveBeenCalledOnce();
    expect(start).toHaveBeenCalledOnce();
  });
  it('interrupts an unfinished morph so the next interaction can proceed', async () => {
    const { callbacks, transitions } = installTransition();
    let expanded = false;
    morph(() => expanded = !expanded);
    await callbacks[0]();
    morph(() => expanded = !expanded);
    expect(transitions[0].skipTransition).toHaveBeenCalledOnce();
    await callbacks[1]();
    expect(expanded).toBe(false);
  });
  it('never applies a skipped older navigation after a newer click', async () => {
    const { callbacks } = installTransition();
    let view = 'collection';
    morph(() => view = 'studio');
    morph(() => view = 'statistics');
    await callbacks[1]();
    await callbacks[0]();
    expect(view).toBe('statistics');
  });
});
