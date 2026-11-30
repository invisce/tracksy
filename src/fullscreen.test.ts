import {fireEvent,render,screen,waitFor} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
import {demoTracks} from './lib/demo';
let full=false;
const windowActions=vi.hoisted(()=>({minimize:vi.fn(),toggleMaximize:vi.fn()}));
vi.mock('./lib/client',async original=>({...await original<typeof import('./lib/client')>(),native:true,
  boot:vi.fn(async()=>({tracks:demoTracks(),session:{version:1,queue:['preview-2','preview-5'],layout:'studio'}})),
  subscribe:vi.fn(async()=>()=>{}),processing:vi.fn(),mixing:vi.fn(),setQueue:vi.fn(),command:vi.fn(),saveSession:vi.fn(),pocketLyrics:vi.fn().mockResolvedValue(undefined),
  getTrackContext:vi.fn(async()=>({lyrics:{plainLyrics:'Embedded lyric text'},palette:null})),
  getWave:vi.fn(async(id:string)=>({id,key:id,peaks:[]})),
  fullscreenWindow:vi.fn(async(enabled?:boolean)=>{if(enabled!==undefined)full=enabled;return full;}),
}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({...windowActions,onCloseRequested:async()=>()=>{}})}));
import {fullscreenWindow,command} from './lib/client';
import App from './App.svelte';

it('uses true window fullscreen for both stage buttons and restores it on exit',async()=>{
  full=false;render(App);await screen.findByRole('heading',{name:'A Place Between'});
  await fireEvent.click(screen.getByRole('button',{name:'Fullscreen current song'}));
  await waitFor(()=>expect(full).toBe(true));
  await fireEvent.click(screen.getByRole('button',{name:'Fullscreen lyrics'}));
  expect(screen.getByRole('region',{name:'Fullscreen lyrics'})).toBeTruthy();
  const details=screen.getByText('Embedded lyrics · Text only');
  expect(details.closest('.lyrics-track')).not.toBeNull();expect(details.closest('.lyric-body')).toBeNull();
  expect(screen.getAllByLabelText('Lyrics details')).toHaveLength(1);
  expect(screen.getByRole('region',{name:'Unsynced lyrics'}).getAttribute('tabindex')).toBe('0');
  const before=vi.mocked(command).mock.calls.length;
  await fireEvent.keyDown(screen.getByRole('region',{name:'Unsynced lyrics'}),{key:' '});
  expect(command).toHaveBeenCalledTimes(before);
  expect(vi.mocked(fullscreenWindow).mock.calls.filter(([value])=>value===true)).toHaveLength(1);
  await fireEvent.click(screen.getByRole('button',{name:'Exit lyrics fullscreen'}));
  await waitFor(()=>expect(full).toBe(false));
  await fireEvent.click(screen.getByRole('button',{name:'Fullscreen lyrics'}));await waitFor(()=>expect(full).toBe(true));
  await fireEvent.keyDown(window,{key:'Escape'});await waitFor(()=>expect(full).toBe(false));
  await fireEvent.keyDown(window,{key:'F11'});await waitFor(()=>expect(full).toBe(true));
  await fireEvent.keyDown(window,{key:'Escape'});await waitFor(()=>expect(full).toBe(false));
});

it.each(['lyrics','song'])('preserves existing F11 fullscreen around the %s stage without native frame changes',async(stage)=>{
  full=false;vi.mocked(fullscreenWindow).mockClear();render(App);
  await screen.findByRole('heading',{name:'A Place Between'});
  await waitFor(()=>expect(document.querySelector('.app-shell')?.getAttribute('aria-busy')).toBe('false'));
  await fireEvent.keyDown(window,{key:'F11'});await waitFor(()=>expect(full).toBe(true));
  await fireEvent.click(screen.getByRole('button',{name:stage==='lyrics'?'Fullscreen lyrics':'Fullscreen current song'}));
  await waitFor(()=>expect(vi.mocked(fullscreenWindow).mock.calls.filter(([value])=>value===undefined)).toHaveLength(2));
  expect(vi.mocked(fullscreenWindow).mock.calls.filter(([value])=>value===true)).toHaveLength(1);
  await fireEvent.click(screen.getByRole('button',{name:stage==='lyrics'?'Exit lyrics fullscreen':'Exit song fullscreen'}));
  await waitFor(()=>expect(vi.mocked(fullscreenWindow).mock.calls.filter(([value])=>value===undefined)).toHaveLength(3));
  expect(full).toBe(true);
  expect(vi.mocked(fullscreenWindow).mock.calls.filter(([value])=>value!==undefined)).toEqual([[true]]);
  await fireEvent.keyDown(window,{key:'F11'});await waitFor(()=>expect(full).toBe(false));
});

it('routes the window button and title-bar double-click through the F11 path',async()=>{
  full=false;windowActions.toggleMaximize.mockClear();render(App);
  await waitFor(()=>expect(document.querySelector('.app-shell')?.getAttribute('aria-busy')).toBe('false'));
  await fireEvent.click(screen.getByRole('button',{name:'Toggle fullscreen'}));
  await waitFor(()=>expect(full).toBe(true));
  await fireEvent.keyDown(window,{key:'F11'});await waitFor(()=>expect(full).toBe(false));
  const nativeMaximize=vi.fn();document.addEventListener('mousedown',nativeMaximize);
  try{await fireEvent.mouseDown(document.querySelector('.topbar')!,{button:0,detail:2});}
  finally{document.removeEventListener('mousedown',nativeMaximize);}
  await waitFor(()=>expect(full).toBe(true));
  expect(nativeMaximize).not.toHaveBeenCalled();expect(windowActions.toggleMaximize).not.toHaveBeenCalled();
});

it.each(['F11','lyrics'])('exits %s fullscreen before minimizing and stays windowed on restore',async(mode)=>{
  const states:boolean[]=[];
  full=false;windowActions.minimize.mockReset().mockImplementation(async()=>{states.push(full);});render(App);
  await waitFor(()=>expect(document.querySelector('.app-shell')?.getAttribute('aria-busy')).toBe('false'));
  if(mode==='F11')await fireEvent.keyDown(window,{key:'F11'});
  else await fireEvent.click(screen.getByRole('button',{name:'Fullscreen lyrics'}));
  await waitFor(()=>expect(full).toBe(true));
  await fireEvent.click(screen.getByRole('button',{name:'Minimize window'}));
  await waitFor(()=>expect(windowActions.minimize).toHaveBeenCalledOnce());
  expect(states).toEqual([false]);
  if(mode==='lyrics')await fireEvent.click(screen.getByRole('button',{name:'Exit lyrics fullscreen'}));
  expect(full).toBe(false);
});
