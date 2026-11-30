import { act, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import type { WaveReady, WaveReply, Timing } from './lib/client';
import { demoTracks } from './lib/demo';
const windowCalls=vi.hoisted(()=>({onCloseRequested:vi.fn(),destroy:vi.fn()}));

vi.mock('./lib/client', () => ({
  native:true, boot:vi.fn(), command:vi.fn(), setQueue:vi.fn(), saveSession:vi.fn(), processing:vi.fn(), mixing:vi.fn(), pocketLyrics:vi.fn().mockResolvedValue(undefined), compactWindow:vi.fn(),
  subscribe:vi.fn(), getWave:vi.fn(), getTrackContext:async()=>({lyrics:null,palette:null}), artwork:()=>'',fullscreenWindow:vi.fn().mockResolvedValue(false),historyFlush:vi.fn().mockResolvedValue(undefined),
}));
vi.mock('./lib/lyrics-client',()=>({loadLyrics:async()=>({status:'missing',lines:[]})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async(callback:unknown)=>{windowCalls.onCloseRequested(callback);return ()=>{};},destroy:windowCalls.destroy})}));
import { boot, getWave, subscribe,saveSession,historyFlush } from './lib/client';
import App from './App.svelte';

it('accepts a waveform event before its reply and ignores late results for another song',async()=>{
  const tracks=demoTracks().slice(0,2);
  vi.mocked(boot).mockResolvedValue({tracks,session:{version:1,queue:tracks.map(t=>t.id)}});
  let ready:(wave:WaveReady)=>void=()=>{};
  let clock:(timing:Timing)=>void=()=>{};
  vi.mocked(subscribe).mockImplementation(async(onClock,_queue,_error,_energy,onWave)=>{clock=onClock;ready=onWave!;return ()=>{};});
  let resolveFirst:(reply:WaveReply)=>void=()=>{};
  vi.mocked(getWave).mockImplementationOnce(()=>new Promise(resolve=>resolveFirst=resolve))
    .mockResolvedValue({id:tracks[1].id,key:'second',peaks:null});
  const {container}=render(App);
  await screen.findByRole('heading',{name:tracks[0].title});
  await waitFor(()=>expect(getWave).toHaveBeenCalledWith(tracks[0].id));
  await act(async()=>{
    ready({id:tracks[0].id,key:'first',peaks:[[.5,.3,.1]],error:null});
    resolveFirst({id:tracks[0].id,key:'first',peaks:null});
  });
  await waitFor(()=>expect(container.querySelector('.waveform.pending')).toBeNull());
  await fireEvent.click(screen.getByRole('button',{name:'Play '+tracks[1].title+' by '+tracks[1].artist}));
  await screen.findByRole('heading',{name:tracks[1].title});
  await waitFor(()=>expect(container.querySelector('.waveform.pending')).not.toBeNull());
  await act(()=>ready({id:tracks[0].id,key:'first',peaks:[[1,1,1]],error:null}));
  expect(container.querySelector('.waveform.pending')).not.toBeNull();
  await act(()=>ready({id:tracks[1].id,key:'second',peaks:[[.1,.2,.3]],error:null}));
  expect(container.querySelector('.waveform.pending')).toBeNull();
  expect(screen.getByText('Preparing audio…')).not.toBeNull();
  expect((screen.getByRole('slider',{name:'Playback position'}) as HTMLInputElement).value).toBe('0');
  await act(()=>clock({status:'Playing',position_ms:40,duration_ms:tracks[1].duration_ms,volume:.7,event_type:'heartbeat',system_time_ms:Date.now(),track_id:tracks[1].id,advancing:true,phrase_loop:null}));
  expect(container.querySelector('.wave-loading')).toBeNull();
  vi.mocked(getWave).mockRejectedValueOnce(new Error('Missing audio'));
  await fireEvent.click(screen.getByRole('button',{name:'Play '+tracks[0].title+' by '+tracks[0].artist}));
  await screen.findByText('Waveform unavailable: Error: Missing audio');
  expect(container.querySelector('.waveform.pending')).toBeNull();
});
it('keeps the native window open after a failed workspace save and permits retrying close',async()=>{
  windowCalls.onCloseRequested.mockClear();windowCalls.destroy.mockClear();vi.mocked(historyFlush).mockClear();
  const tracks=demoTracks().slice(0,1);vi.mocked(boot).mockResolvedValue({tracks,session:{version:1,queue:[tracks[0].id]}});
  vi.mocked(subscribe).mockResolvedValue(()=>{});vi.mocked(getWave).mockResolvedValue({id:tracks[0].id,key:'ready',peaks:[]});
  render(App);await waitFor(()=>expect(windowCalls.onCloseRequested).toHaveBeenCalled());
  vi.mocked(saveSession).mockRejectedValueOnce(new Error('Workspace is too large')).mockResolvedValue(undefined);
  const handler=windowCalls.onCloseRequested.mock.lastCall![0] as (event:{preventDefault:()=>void})=>Promise<void>;
  const event={preventDefault:vi.fn()};await act(()=>handler(event));
  expect(windowCalls.destroy).not.toHaveBeenCalled();expect(historyFlush).not.toHaveBeenCalled();
  expect(screen.getByText('Workspace could not be saved: Error: Workspace is too large')).toBeTruthy();
  await act(()=>handler(event));expect(windowCalls.destroy).toHaveBeenCalledOnce();expect(historyFlush).toHaveBeenCalledOnce();
});
