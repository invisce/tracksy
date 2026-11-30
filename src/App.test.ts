import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import App from './App.svelte';
import Library from './components/Library.svelte';
import { demoTracks } from './lib/demo';

describe('selected Studio design', () => {
  it('renders the selected track and a borderless source tag without X-Ray controls', async () => {
    const { container } = render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    expect(container.querySelector('.source-tag')?.textContent).toBe('Local · FLAC · 96 kHz');
    expect(screen.queryByRole('button', { name: /Audio X-Ray/ })).toBeNull();
    expect(container.querySelector('.main-art .preview-art')).not.toBeNull();
    expect(screen.getByText('Illustrative library · no audio')).not.toBeNull();
  });
  it('switches workspace presets, returns from Theater, and opens the spine lens', async () => {
    const { container } = render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    const divider = screen.getByRole('button', { name: 'Resize queue pane using arrow keys' });
    await fireEvent.keyDown(divider, { key: 'ArrowLeft' });
    expect((container.querySelector('.app-shell') as HTMLElement).style.getPropertyValue('--stage-width')).toBe('360px');
    await fireEvent.keyDown(divider, { key: 'ArrowRight' });
    await fireEvent.keyDown(window, { key: 'F1' });
    expect(container.querySelector('.now-stage')).toBeNull();
    await fireEvent.keyDown(window, { key: 'F2' });
    expect(container.querySelector('.now-stage')).not.toBeNull();
    await fireEvent.keyDown(window, { key: 'F3' });
    expect(container.querySelector('.collection-pane')).toBeNull();
    await fireEvent.keyDown(window, { key: 'Escape' });
    await fireEvent.click(screen.getByRole('button', { name: 'Vinyl spines' }));
    expect(container.querySelectorAll('.album-spine').length).toBeGreaterThan(3);
  });
  it('keeps Now playing accessible from collection navigation without changing playback', async () => {
    render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    await fireEvent.click(screen.getByRole('button', { name: 'Play playback' }));
    await fireEvent.click(screen.getByRole('button', { name: 'All tracks' }));
    expect(screen.getByRole('region', { name: 'Now playing' })).not.toBeNull();
    for (const name of ['Library', 'Your music', 'All tracks']) {
      expect(screen.queryByRole('button', { name: 'Focus collection' })).toBeNull();
      await fireEvent.keyDown(window, { key: 'F1' });
      expect(screen.queryByRole('region', { name: 'Now playing' })).toBeNull();
      await fireEvent.click(screen.getByRole('button', { name }));
      expect(screen.getByRole('region', { name: 'Now playing' })).not.toBeNull();
      expect(screen.getByRole('heading', { name: 'A Place Between' })).not.toBeNull();
      expect(screen.getByRole('button', { name: 'Pause playback' })).not.toBeNull();
      expect(screen.getByRole('button', { name: 'Open queue, 6 tracks' })).not.toBeNull();
    }
  });
  it('keeps song and lyrics fullscreen separate with one exit each', async () => {
    const { container } = render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    await fireEvent.click(screen.getByRole('button', { name: 'Fullscreen current song' }));
    expect(container.querySelector('.app-shell.theater')).not.toBeNull();
    expect(screen.getAllByRole('button', { name: /Exit .* fullscreen/ })).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Show Now playing' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Maximize window' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Fullscreen lyrics' }));
    expect(screen.getByRole('region', { name: 'Fullscreen lyrics' })).not.toBeNull();
    expect(container.querySelector('.main-art')).toBeNull();
    expect(container.querySelector('.collection-pane')).toBeNull();
    expect(screen.getAllByRole('button', { name: /Exit .* fullscreen/ })).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Exit song fullscreen' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Exit lyrics fullscreen' }));
    expect(container.querySelector('.app-shell.lyrics-mode')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Fullscreen lyrics' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Fullscreen current song' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Exit song fullscreen' }));
    expect(container.querySelector('.app-shell.theater')).toBeNull();
  });
  it('recedes after 3.5 seconds and wakes on pointer or keyboard input', async () => {
    const { container } = render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      await fireEvent.click(screen.getByRole('button', { name: 'Fullscreen lyrics' }));
      const shell = container.querySelector('.app-shell')!;
      const footer = container.querySelector('.player-deck')!;
      const heading = container.querySelector('.lyrics-heading')!;
      const seek = screen.getByRole('slider', { name: 'Playback position' });
      expect(seek.closest('.player-deck')).toBe(footer);
      await fireEvent.input(seek, { target: { value: '120000' } });
      expect((seek as HTMLInputElement).value).toBe('120000');
      await act(() => vi.advanceTimersByTime(3499));
      expect(shell.classList.contains('idle')).toBe(false);
      await act(() => vi.advanceTimersByTime(1));
      expect(shell.classList.contains('idle')).toBe(true);
      expect((footer as HTMLElement).inert).toBe(true);
      expect((heading as HTMLElement).inert).toBe(true);
      expect(container.querySelector('.lyric-active')?.textContent).toBe('We follow the light home');
      await fireEvent.pointerMove(window);
      expect(shell.classList.contains('idle')).toBe(false);
      expect((footer as HTMLElement).inert).toBe(false);
      await act(() => vi.advanceTimersByTime(3500));
      await fireEvent.keyDown(window, { key: 'Tab' });
      expect(shell.classList.contains('idle')).toBe(false);
      await fireEvent.keyDown(window, { key: 'Escape' });
      expect(shell.classList.contains('lyrics-mode')).toBe(false);
    } finally { vi.useRealTimers(); }
  });
  it('searches and plays through Ctrl+K with keyboard selection', async () => {
    render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    await fireEvent.keyDown(window, { ctrlKey: true, key: 'k' });
    const input = await screen.findByRole('combobox', { name: 'Search commands and music' });
    await fireEvent.input(input, { target: { value: 'Vesper' } });
    await fireEvent.keyDown(input, { key: 'Enter' });
    await screen.findByRole('heading', { name: 'Notes from the Blue Hour' });
    expect(screen.queryByRole('dialog', { name: 'Command palette' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Pause playback' })).not.toBeNull();
  });
  it('adds and removes queue entries and toggles favorites', async () => {
    render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    const favorite = screen.getByRole('button', { name: 'Favorite current track' });
    expect(favorite.getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(favorite);
    expect(favorite.getAttribute('aria-pressed')).toBe('false');
    await fireEvent.click(screen.getByRole('button', { name: 'Queue The Shape of Silence' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Open queue, 7 tracks' })).not.toBeNull());
    await fireEvent.click(screen.getByRole('button', { name: 'Open queue, 7 tracks' }));
    const dialog = screen.getByRole('complementary', { name: 'Expanded Up next' });
    expect(screen.getByRole('region', { name: 'Lyrics design preview' })).not.toBeNull();
    expect(screen.getByRole('region', { name: 'Library' })).not.toBeNull();
    expect(screen.queryByRole('dialog')).toBeNull();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Remove The Shape of Silence from queue' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Open queue, 6 tracks' })).not.toBeNull());
    await fireEvent.click(screen.getByRole('button', { name: 'Collapse queue' }));
    expect(screen.getByRole('region', { name: 'Lyrics design preview' })).not.toBeNull();
  });
  it('expands search into a drawer without blocking the workspace', async () => {
    const { container } = render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    await fireEvent.click(container.querySelector('.command-launch')!);
    const search = screen.getByRole('combobox', { name: 'Search commands and music' });
    expect(document.activeElement).toBe(search);
    expect(screen.getByRole('region', { name: 'Search results' }).parentElement).toBe(container.querySelector('.app-shell'));
    await fireEvent.input(search, { target: { value: 'no such record' } });
    expect(screen.getByText('No matches. Try an artist, track, or workspace.')).not.toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Favorite current track' }));
    expect(screen.getByRole('button', { name: 'Favorite current track' }).getAttribute('aria-pressed')).toBe('false');
    expect(screen.queryByRole('dialog')).toBeNull();
    await fireEvent.keyDown(search, { key: 'Escape' });
    await waitFor(() => expect(document.activeElement).toBe(container.querySelector('.command-launch')));
  });
  it('navigates to Statistics inside the main workspace and returns to music', async () => {
    const { container } = render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    await fireEvent.click(screen.getByRole('button', { name: 'Statistics' }));
    const stats = screen.getByRole('region', { name: 'Statistics' });
    expect(stats.closest('main')).not.toBeNull();
    expect(within(stats).getAllByText('12').length).toBeGreaterThan(0);
    expect(screen.queryByRole('region', { name: 'Now playing' })).toBeNull();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(container.querySelector('.transport-row')).not.toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Back to music' }));
    expect(screen.getByRole('heading', { name: 'A Place Between' })).not.toBeNull();
  });
  it('keeps track actions inline and overlap annotations outside the waveform', async () => {
    const { container } = render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    await fireEvent.contextMenu(container.querySelector('.track-row')!);
    const actions = screen.getByRole('region', { name: /Actions for/  });
    expect(actions.closest('.collection-pane')).not.toBeNull();
    expect(screen.queryByRole('dialog')).toBeNull();
    await fireEvent.click(within(actions).getByRole('button', { name: 'New playlist' }));
    expect(screen.queryByRole('region', { name: /Actions for/  })).toBeNull();
    const annotation = container.querySelector('.overlap-preview')!;
    expect(annotation.closest('.ribbon-annotation')).not.toBeNull();
    expect(annotation.closest('.ribbon-timeline')).toBeNull();
    expect(container.querySelector('.workspace-status')?.closest('.player-deck')).not.toBeNull();
  });
  it('previews the overlap on hover or keyboard focus without changing playback', async () => {
    const { container } = render(App);
    await screen.findByRole('heading', { name: 'A Place Between' });
    const trigger = screen.getByRole('button', { name: 'Preview 12-second overlap' });
    const position = (screen.getByRole('slider', { name: 'Playback position' }) as HTMLInputElement).value;
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    await fireEvent.pointerEnter(trigger);
    expect(trigger.getAttribute('aria-expanded')).toBe('true');
    expect(trigger.closest('.ribbon-annotation')).not.toBeNull();
    expect(container.querySelector('.overlap-wash')?.closest('.waveform')).not.toBeNull();
    expect(container.querySelector('.overlap-demo')).toBeNull();
    expect(container.querySelector('.sonic-ribbon.previewing')).not.toBeNull();
    await fireEvent.pointerLeave(container.querySelector('.overlap-interaction')!);
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    await fireEvent.focus(trigger);
    expect(trigger.getAttribute('aria-expanded')).toBe('true');
    await fireEvent.keyDown(trigger, { key: 'Escape' });
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    expect((screen.getByRole('slider', { name: 'Playback position' }) as HTMLInputElement).value).toBe(position);
    expect(screen.getByRole('button', { name: 'Play playback' })).not.toBeNull();
    expect(screen.getByRole('button', { name: 'Open queue, 6 tracks' })).not.toBeNull();
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  it('keeps the 10,000-track library bounded even at the final rows', async () => {
    const tracks = demoTracks(10000);
    const noop = () => {};
    const { container } = render(Library, { tracks, favorites: [], lens: 'tracks', scroll: 479900, onplay: noop, onqueue: noop, onfavorite: noop, oncontext: noop, onimport: noop });
    await waitFor(() => expect(container.querySelectorAll('.track-row').length).toBeLessThan(30));
    expect(container.querySelector('[aria-rowindex="10000"]')).not.toBeNull();
    expect(container.querySelectorAll('.track-row').length).toBeGreaterThan(0);
  });
  it('virtualizes detailed tracks against the workspace scroll below Now playing', async () => {
    const root = document.createElement('main'); document.body.append(root);
    Object.defineProperty(root, 'clientHeight', { value: 400 });
    const rect = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function(this: HTMLElement) {
      return { top: this.classList.contains('track-viewport') ? 300 - root.scrollTop : 0 } as DOMRect;
    });
    try {
      const noop = () => {};
      render(Library, { target: root, props: { tracks: demoTracks(10000), favorites: [], lens: 'tracks', details: true, scrollRoot: root, onplay: noop, onqueue: noop, onfavorite: noop, oncontext: noop, onimport: noop } });
      const container = root;
      root.scrollTop = 300 + 58000;
      await fireEvent.scroll(root);
      expect(container.querySelectorAll('.track-row').length).toBeLessThan(30);
      expect(container.querySelector('[aria-rowindex="1001"]')).not.toBeNull();
      const window = container.querySelector('.track-window') as HTMLElement;
      const first = Number(container.querySelector('.track-row')?.getAttribute('aria-rowindex')) - 1;
      expect(window.style.transform).toBe(`translateY(${first * 58}px)`);
      expect(container.querySelector('.track-viewport.shared-scroll')).not.toBeNull();
      await fireEvent.keyDown(container.querySelector('.track-viewport')!, { key: 'ArrowDown' });
      expect(root.scrollTop).toBe(358);
    } finally { rect.mockRestore(); root.remove(); }
  });
  it('also bounds the vinyl-spine lens for 10,000 distinct albums', async () => {
    const tracks = demoTracks(10000).map((t, i) => ({ ...t, album: 'Album '+i }));
    const noop = () => {};
    const { container } = render(Library, { tracks, favorites: [], lens: 'spines', onplay: noop, onqueue: noop, onfavorite: noop, oncontext: noop, onimport: noop });
    await waitFor(() => expect(container.querySelectorAll('.album-spine').length).toBeLessThan(200));
    expect(container.querySelectorAll('.album-spine').length).toBeGreaterThan(0);
  });
});


