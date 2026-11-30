import {fireEvent,render,screen} from '@testing-library/svelte';
import {expect,it} from 'vitest';
import App from './App.svelte';

it('opens actions beneath the clicked row and moves an already queued track to next',async()=>{
  render(App);await screen.findByRole('heading',{name:'A Place Between'});
  const track=screen.getByRole('button',{name:'Play Slow Architecture by The Quiet Forms'});
  await fireEvent.contextMenu(track);
  const drawer=screen.getByRole('region',{name:'Actions for Slow Architecture'}).closest('.row-drawer')!;
  expect(drawer.parentElement).toBe(track.closest('.track-row'));
  expect(track.closest('.track-row')?.getAttribute('style')).toContain('row-gap: 0');
  expect(drawer.closest('.track-window')).not.toBeNull();
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(screen.queryByRole('button',{name:/Audio X-Ray/})).toBeNull();
  await fireEvent.click(screen.getByRole('button',{name:'Play next'}));
  await fireEvent.keyDown(window,{key:'ArrowRight',ctrlKey:true});
  await screen.findByRole('heading',{name:'Slow Architecture'});
  expect(screen.queryByRole('region',{name:'Actions for Slow Architecture'})).toBeNull();
  expect(document.activeElement).toBe(track.closest('.track-row'));
});
