// @ts-expect-error Vitest supplies Node; the app has no Node runtime dependency.
import { readFileSync } from 'node:fs';
import { afterEach, expect, it, vi } from 'vitest';

const html = readFileSync('src-tauri/src/companion.html', 'utf8');
const script = readFileSync('src-tauri/src/companion.js', 'utf8');
const token = 'a'.repeat(64);

afterEach(() => { vi.unstubAllGlobals(); vi.restoreAllMocks(); sessionStorage.clear(); });

async function stage(ended = false, looping = false) {
  document.body.innerHTML = html.slice(html.indexOf('<body>') + 6, html.indexOf('</body>'));
  history.replaceState(null, '', `/#${token}`);
  vi.stubGlobal('matchMedia', () => ({ matches: true }));
  vi.stubGlobal('requestAnimationFrame', vi.fn());
  const state = { title: '<script>bad()</script>', artist: 'Mira Sol', playing: true, position_ms: looping ? 1950 : 1500, phrase_loop: looping ? [1000,2000] : null,
    duration_ms: 180000, energy: 0, lyrics: [{ at_ms: 0, text: '<img src=x onerror=bad()>' }], xy: [0, 0] };
  let reads = 0;
  const fetch = vi.fn(async (_url: string, options?: RequestInit) => options?.method === 'POST'
    ? { ok: true, status: 204 }
    : { ok: true, status: 200, body: { getReader: () => ({
      read: () => {
        reads++;
        if (reads === 1) return Promise.resolve({ done: false,
          value: new TextEncoder().encode(`data: ${JSON.stringify(state)}\n\n`) });
        if (ended && reads === 2) return Promise.resolve({ done: false,
          value: new TextEncoder().encode('data: {"ended":true}\n\n') });
        return new Promise(() => {});
      },
      cancel: async () => {},
    }) } });
  vi.stubGlobal('fetch', fetch);
  const pad = document.getElementById('pad')!;
  vi.spyOn(pad, 'getBoundingClientRect').mockReturnValue({ left: 0, top: 0, width: 200, height: 200 } as DOMRect);
  const pointers = new Set<number>();
  pad.setPointerCapture = id => { pointers.add(id); };
  pad.hasPointerCapture = id => pointers.has(id);
  pad.releasePointerCapture = id => { pointers.delete(id); };
  window.eval(`(() => {${script}\n})()`);
  await vi.waitFor(() => expect(document.getElementById('title')?.textContent).toBe(state.title));
  return { fetch, pad };
}

it('keeps pairing out of the URL and renders metadata and lyrics as text', async () => {
  const { fetch } = await stage();
  expect(location.hash).toBe('');
  expect(sessionStorage.getItem('tracksyPocketToken')).toBe(token);
  expect(fetch.mock.calls[0][0]).toBe('/events');
  expect(fetch.mock.calls[0][1]?.headers).toEqual({ Authorization: `Bearer ${token}` });
  expect(document.getElementById('lyrics')?.querySelector('img')).toBeNull();
  expect(document.getElementById('lyrics')?.textContent).toBe('<img src=x onerror=bad()>');
});

it('requires two touch contacts for XY and keeps its axes consistent with desktop processing', async () => {
  const { fetch, pad } = await stage();
  const pointer = (type: string, id: number, x: number, y: number) => {
    const event = new MouseEvent(type, { clientX: x, clientY: y, bubbles: true });
    Object.defineProperties(event, { pointerId: { value: id }, pointerType: { value: 'touch' } });
    pad.dispatchEvent(event);
  };
  pointer('pointerdown', 1, 100, 50);
  expect(fetch.mock.calls.filter(([, options]) => options?.method === 'POST')).toHaveLength(0);
  pointer('pointerdown', 2, 200, 50);
  const command = fetch.mock.calls.find(([, options]) => options?.method === 'POST')?.[1];
  expect(JSON.parse(String(command?.body))).toEqual({ kind: 'xy', x: .5, y: .5 });
  expect(document.getElementById('xy-value')?.textContent).toContain('Bass punch 50');
  pointer('pointerup', 2, 200, 50);
  pad.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home', bubbles: true }));
  expect(JSON.parse(String(fetch.mock.calls.at(-1)?.[1]?.body))).toEqual({ kind: 'xy', x: 0, y: 0 });
});

it('clears pairing credentials and disables controls when the desktop ends sharing', async () => {
  const { fetch } = await stage(true);
  await vi.waitFor(() => expect(document.getElementById('status')?.textContent).toContain('This pairing has ended'));
  expect(sessionStorage.getItem('tracksyPocketToken')).toBeNull();
  expect((document.getElementById('play') as HTMLButtonElement).disabled).toBe(true);
  expect(fetch).toHaveBeenCalledTimes(1);
});

it('keeps the paired seek bar inside the active desktop phrase loop',async()=>{
  const now=vi.spyOn(performance,'now').mockReturnValue(1000);
  await stage(false,true);
  document.getElementById('lyrics')!.scrollTo=vi.fn();
  now.mockReturnValue(1100);
  vi.mocked(requestAnimationFrame).mock.calls.at(-1)![0](1100);
  expect((document.getElementById('seek') as HTMLInputElement).value).toBe('1050');
});
