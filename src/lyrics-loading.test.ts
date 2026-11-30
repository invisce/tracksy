import { act,fireEvent,render,screen,waitFor } from '@testing-library/svelte';
import { expect,it,vi } from 'vitest';
vi.mock('./lib/lyrics-client',()=>({loadLyrics:vi.fn()}));
import { loadLyrics } from './lib/lyrics-client';
import { recordLyrics,type Lyrics } from './lib/lyrics';
import App from './App.svelte';
it('ignores an old lookup that finishes after the user changes tracks',async()=>{
  let finishOld:(lyrics:Lyrics)=>void=()=>{};
  vi.mocked(loadLyrics).mockImplementationOnce(()=>new Promise(resolve=>finishOld=resolve)).mockResolvedValueOnce(recordLyrics({syncedLyrics:'[00:00.00]The new track'},30000));
  const {container}=render(App);await screen.findByRole('heading',{name:'A Place Between'});
  await fireEvent.click(screen.getByRole('button',{name:'Play Porcelain by Studio North'}));
  await waitFor(()=>expect(container.querySelector('.lyric-active')?.textContent).toBe('The new track'));
  expect(vi.mocked(loadLyrics).mock.calls[0][1].aborted).toBe(true);
  await act(()=>{finishOld(recordLyrics({syncedLyrics:'[00:00.00]The old track'},30000));});
  expect(container.querySelector('.lyric-active')?.textContent).toBe('The new track');
});
