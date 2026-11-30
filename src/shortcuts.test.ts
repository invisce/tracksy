import {fireEvent,render,screen,waitFor} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
import App from './App.svelte';
import {Workspace} from './lib/workspace.svelte';
import {previewStorageKey} from './lib/client';

it('collapses directly with the correct directional icons and saves its state',async()=>{
  render(App);await screen.findByRole('heading',{name:'A Place Between'});
  const transition=vi.fn();const old=document.startViewTransition;
  document.startViewTransition=transition;
  try{
    const toggle=screen.getByRole('button',{name:'Collapse sidebar'});
    expect(toggle.querySelector('.lucide-panel-left-close')).not.toBeNull();
    await fireEvent.click(toggle);
    const expanded=screen.getByRole('button',{name:'Expand sidebar'});
    expect(expanded.getAttribute('aria-expanded')).toBe('false');expect(expanded.querySelector('.lucide-panel-left-open')).not.toBeNull();
    expect(screen.getByRole('button',{name:'Library'})).toBeTruthy();
    await fireEvent(window,new Event('beforeunload'));
    await waitFor(()=>expect(JSON.parse(localStorage.getItem(previewStorageKey)!).railCollapsed).toBe(true));
    await fireEvent.keyDown(window,{key:'b',ctrlKey:true});
    expect(screen.getByRole('button',{name:'Collapse sidebar'}).getAttribute('aria-expanded')).toBe('true');
    expect(transition).not.toHaveBeenCalled();
  }finally{document.startViewTransition=old;}
});
it('controls playback without stealing keys from controls or responding to a held Space',async()=>{
  const control=vi.spyOn(Workspace.prototype,'control');
  try{
    render(App);await screen.findByRole('heading',{name:'A Place Between'});
    await fireEvent.keyDown(window,{key:' ',code:'Space'});expect(screen.getByRole('button',{name:'Pause playback'})).toBeTruthy();
    await fireEvent.keyDown(window,{key:' ',code:'Space',repeat:true});expect(control).toHaveBeenCalledTimes(1);
    await fireEvent.keyDown(window,{key:' ',code:'Space',shiftKey:true});expect(screen.getByRole('button',{name:'Play playback'})).toBeTruthy();
    expect((screen.getByRole('slider',{name:'Playback position'}) as HTMLInputElement).value).toBe('0');
    const sidebar=screen.getByRole('button',{name:'Library'});const space=new KeyboardEvent('keydown',{key:' ',code:'Space',bubbles:true,cancelable:true});await fireEvent(sidebar,space);expect(space.defaultPrevented).toBe(true);expect(control).toHaveBeenCalledTimes(3);
    await fireEvent.keyDown(sidebar,{key:' ',code:'Space'});
    await fireEvent.keyDown(sidebar,{key:'k'});expect(screen.getByRole('button',{name:'Pause playback'})).toBeTruthy();
    await fireEvent.keyDown(sidebar,{key:' ',code:'Space',shiftKey:true});expect(control).toHaveBeenLastCalledWith('stop');expect(screen.getByRole('button',{name:'Play playback'})).toBeTruthy();
    await fireEvent.keyDown(sidebar,{key:'k'});
    await fireEvent.keyDown(window,{key:'ArrowRight',ctrlKey:true});expect(screen.getByRole('heading',{name:'Tidal Memory'})).toBeTruthy();
    await fireEvent.keyDown(window,{key:'ArrowRight',altKey:true});expect(control).toHaveBeenLastCalledWith('seek',expect.any(Number));
    await fireEvent.keyDown(window,{key:'ArrowUp',ctrlKey:true});expect(control).toHaveBeenLastCalledWith('volume',.75);
    const calls=control.mock.calls.length;
    await fireEvent.keyDown(screen.getByRole('slider',{name:'Volume'}),{key:'k'});expect(control).toHaveBeenCalledTimes(calls);
    await fireEvent.keyDown(window,{key:'k',ctrlKey:true});const input=await screen.findByRole('combobox',{name:'Search commands and music'});
    await fireEvent.keyDown(input,{key:' '});await fireEvent.keyDown(input,{key:'ArrowRight',ctrlKey:true});expect(control).toHaveBeenCalledTimes(calls);
  }finally{control.mockRestore();}
});
it('opens shortcut help inline and retains separate fullscreen lyric navigation',async()=>{
  render(App);await screen.findByRole('heading',{name:'A Place Between'});
  await fireEvent.keyDown(window,{key:'?',shiftKey:true});
  const help=screen.getByRole('region',{name:'Keyboard shortcuts'});expect(help.closest('main')).not.toBeNull();expect(screen.queryByRole('dialog')).toBeNull();
  await fireEvent.keyDown(window,{key:'Escape'});expect(screen.queryByRole('region',{name:'Keyboard shortcuts'})).toBeNull();
  await fireEvent.keyDown(window,{key:'F4'});expect(screen.getByRole('region',{name:'Fullscreen lyrics'})).toBeTruthy();
  await fireEvent.keyDown(window,{key:'F4'});expect(screen.queryByRole('region',{name:'Fullscreen lyrics'})).toBeNull();
});

it('keeps global modified shortcuts available on studio adjustment buttons',async()=>{
  const control=vi.spyOn(Workspace.prototype,'control');
  try{
    render(App);await screen.findByRole('heading',{name:'A Place Between'});
    await fireEvent.click(screen.getByRole('button',{name:'Audio studio'}));
    await fireEvent.keyDown(screen.getByRole('button',{name:'Shape sound: 0 air, 0 punch'}),{key:'ArrowRight',ctrlKey:true});
    expect(control).toHaveBeenLastCalledWith('next');
    await fireEvent.keyDown(screen.getByRole('button',{name:'Drag to adjust Preamp'}),{key:'ArrowLeft',altKey:true});
    expect(control).toHaveBeenLastCalledWith('seek',expect.any(Number));
    expect((screen.getByRole('spinbutton',{name:'Preamp'}) as HTMLInputElement).value).toBe('0');
  }finally{control.mockRestore();}
});
