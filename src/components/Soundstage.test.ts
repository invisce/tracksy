import {fireEvent,render,screen} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
import Soundstage from './Soundstage.svelte';
import {tonePosition} from '../lib/sound';

it('updates sound during a continuous drag and keeps points between grid lines',async()=>{
  vi.useFakeTimers();
  try {
    const onchange=vi.fn();render(Soundstage,{gains:Array(10).fill(0),onchange});
    const pad=screen.getByRole('button',{name:'Shape sound: 0 air, 0 punch'});
    Object.assign(pad,{setPointerCapture:vi.fn(),hasPointerCapture:()=>true,releasePointerCapture:vi.fn(),getBoundingClientRect:()=>({left:0,top:0,width:300,height:160})});
    await fireEvent.pointerDown(pad,{pointerId:1,clientX:160.2,clientY:70.5});
    await vi.advanceTimersByTimeAsync(20);
    await fireEvent.pointerMove(pad,{pointerId:1,clientX:170.7,clientY:61.3});
    await vi.advanceTimersByTimeAsync(20);
    expect(onchange).toHaveBeenCalledTimes(1);
    const point=tonePosition(onchange.mock.calls[0][0]);
    expect(point.x).toBeCloseTo(.138,9);expect(point.y).toBeCloseTo(.23375,9);
    await fireEvent.pointerUp(pad,{pointerId:1,clientX:171,clientY:61});
    await vi.advanceTimersByTimeAsync(40);
    expect(onchange).toHaveBeenCalledTimes(2);
  } finally { vi.useRealTimers(); }
});
