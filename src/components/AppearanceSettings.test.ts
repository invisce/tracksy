import {fireEvent,render,screen} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
import {appearanceDefaults} from '../lib/appearance';
import {demoTracks} from '../lib/demo';
import AppearanceSettings from './AppearanceSettings.svelte';
import Library from './Library.svelte';
it('changes the four requested settings inline and resets them together',async()=>{
  const change=vi.fn();const view=render(AppearanceSettings,{value:{...appearanceDefaults},onchange:change});
  await fireEvent.click(screen.getByRole('button',{name:'Mint'}));expect(change).toHaveBeenLastCalledWith({...appearanceDefaults,accent:'mint'});
  await view.rerender({value:{...appearanceDefaults,accent:'mint'},onchange:change});
  await fireEvent.click(screen.getByRole('button',{name:'Compact'}));expect(change).toHaveBeenLastCalledWith({...appearanceDefaults,accent:'mint',density:'compact'});
  await fireEvent.click(screen.getByRole('button',{name:'Off'}));expect(change.mock.lastCall?.[0].motion).toBe('off');
  await fireEvent.change(screen.getByRole('spinbutton',{name:'Cover glow'}),{target:{value:'0'}});expect(change.mock.lastCall?.[0].glow).toBe(0);
  await fireEvent.click(screen.getByRole('button',{name:'Reset appearance'}));expect(change).toHaveBeenLastCalledWith(appearanceDefaults);
  expect(screen.queryByRole('dialog')).toBeNull();
});
it('uses the selected density in virtual row measurements, including technical rows',async()=>{
  const props={tracks:demoTracks(),favorites:[],lens:'tracks',onplay:vi.fn(),onqueue:vi.fn(),onfavorite:vi.fn(),oncontext:vi.fn(),onimport:vi.fn()};
  const view=render(Library,{...props,density:'compact'});
  expect((view.container.querySelector('.track-row') as HTMLElement).style.height).toBe('40px');
  await view.rerender({...props,density:'compact',details:true});
  expect((view.container.querySelector('.track-row') as HTMLElement).style.height).toBe('50px');
  await view.rerender({...props,density:'comfortable',details:true});
  expect((view.container.querySelector('.track-row') as HTMLElement).style.height).toBe('58px');
});
