import {fireEvent,render,screen,waitFor} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
import {applyAdaptiveTheme,applyAppearance,appearanceDefaults} from './lib/appearance';
import {previewStorageKey} from './lib/client';
import App from './App.svelte';

it('skips redundant DOM style writes when adaptive theme values are unchanged',()=>{
  const cleanup=applyAppearance({...appearanceDefaults,accent:'adaptive'});
  const spy=vi.spyOn(document.documentElement.style,'setProperty');
  try{
    applyAdaptiveTheme([[0.8,0.4,0.5],[0.6,0.3,0.4]],0.5,0.2,1);
    expect(spy).toHaveBeenCalledTimes(4);
    spy.mockClear();
    applyAdaptiveTheme([[0.8,0.4,0.5],[0.6,0.3,0.4]],0.5,0.2,1);
    expect(spy).not.toHaveBeenCalled();
    applyAdaptiveTheme([[0.8,0.4,0.5],[0.6,0.3,0.4]],0.9,0.2,1);
    expect(spy).toHaveBeenCalled();
  }finally{
    spy.mockRestore();
    cleanup();
  }
});
it('persists appearance through the real workspace and restores it on the next mount',async()=>{
  const view=render(App);
  await waitFor(()=>expect(document.querySelector('.app-shell')?.getAttribute('aria-busy')).toBe('false'));
  await fireEvent.click(screen.getByRole('button',{name:'Settings'}));
  await fireEvent.click(screen.getByRole('button',{name:'Mint'}));
  await fireEvent.click(screen.getByRole('button',{name:'Compact'}));
  await fireEvent.click(screen.getByRole('button',{name:'Off'}));
  await fireEvent.change(screen.getByRole('spinbutton',{name:'Cover glow'}),{target:{value:'0'}});
  const expected={accent:'mint',density:'compact',motion:'off',glow:0};
  await waitFor(()=>expect(JSON.parse(localStorage.getItem(previewStorageKey)||'{}').appearance).toEqual(expected));
  view.unmount();
  const restored=render(App);
  await waitFor(()=>expect(document.documentElement.style.getPropertyValue('--accent')).toBe('#9de0bd'));
  expect(document.documentElement.dataset.motion).toBe('off');
  expect(document.documentElement.style.getPropertyValue('--glow')).toBe('0');
  await waitFor(()=>expect((restored.container.querySelector('.track-row') as HTMLElement)?.style.height).toBe('40px'));
});
