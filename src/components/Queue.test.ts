import {fireEvent,render,screen} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
import Queue from './Queue.svelte';
import {demoTracks} from '../lib/demo';

it('reorders upcoming tracks with pointer capture and cancels safely',async()=>{
  const tracks=demoTracks(),onmove=vi.fn();
  render(Queue,{tracks,current:0,onmove,onplay:vi.fn(),onremove:vi.fn(),onclose:vi.fn()});
  const grip=screen.getByRole('button',{name:'Drag '+tracks[1].title+' to reorder'});
  grip.setPointerCapture=vi.fn();grip.releasePointerCapture=vi.fn();grip.hasPointerCapture=()=>true;
  const pointer=async(type:string,y:number)=>{
    const e=new MouseEvent(type,{bubbles:true,cancelable:true,button:0,clientY:y});
    Object.defineProperty(e,'pointerId',{value:1});await fireEvent(grip,e);
  };
  await pointer('pointerdown',20);await pointer('pointermove',150);await pointer('pointerup',150);
  expect(onmove).toHaveBeenLastCalledWith(1,3);
  expect(grip.releasePointerCapture).toHaveBeenCalledWith(1);
  await pointer('pointerdown',20);await pointer('pointermove',350);
  await fireEvent.keyDown(window,{key:'Escape'});await pointer('pointerup',350);
  expect(onmove).toHaveBeenCalledTimes(1);
  await pointer('pointerdown',20);await pointer('pointermove',350);await pointer('pointercancel',350);
  expect(onmove).toHaveBeenCalledTimes(1);
  expect((screen.getByRole('button',{name:'Move '+tracks[1].title+' up'}) as HTMLButtonElement).disabled).toBe(true);
});
