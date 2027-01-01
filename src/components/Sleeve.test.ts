import { render, fireEvent } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import Sleeve from './Sleeve.svelte';
import { demoTracks } from '../lib/demo';

vi.mock('../lib/client', () => ({ artwork: (path: string | null) => path || '' }));

it('uses a thumbnail, falls back to full art, and retries when the artwork changes', async () => {
  const track = { ...demoTracks(1)[0], id: 'local', artwork_url: '/cover-one.webp' };
  const { container, rerender } = render(Sleeve, { track });
  expect(container.querySelector('img')?.getAttribute('src')).toBe('/cover-one.thumb.webp');
  await fireEvent.error(container.querySelector('img')!);
  expect(container.querySelector('img')?.getAttribute('src')).toBe('/cover-one.webp');
  await fireEvent.error(container.querySelector('img')!);
  expect(container.querySelector('img')).toBeNull();
  expect(container.querySelector('.cover-initial')?.textContent).toBe('A');
  await rerender({ track: { ...track, artwork_url: '/cover-two.webp' } });
  expect(container.querySelector('img')?.getAttribute('src')).toBe('/cover-two.thumb.webp');
});
