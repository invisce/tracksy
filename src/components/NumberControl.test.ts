import {render,screen,fireEvent} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
import NumberControl from './NumberControl.svelte';
it('adjusts the graphic pad with free dragging, keyboard bounds, and reset',async()=>{
const onvalue=vi.fn();render(NumberControl,{label:'Gain',value:0,min:-12,max:12,step:.1,onvalue});
const pad=screen.getByRole('button',{name:'Drag to adjust Gain'});
Object.assign(pad,{setPointerCapture:vi.fn(),getBoundingClientRect:()=>({left:0,width:100})});
await fireEvent.pointerDown(pad,{button:0,pointerId:1,clientX:75});expect(onvalue).toHaveBeenLastCalledWith(6);
await fireEvent.pointerMove(pad,{pointerId:1,clientX:200});expect(onvalue).toHaveBeenLastCalledWith(12);
await fireEvent.pointerUp(pad,{pointerId:1});
await fireEvent.keyDown(pad,{key:'Home'});expect(onvalue).toHaveBeenLastCalledWith(-12);
await fireEvent.click(screen.getByRole('button',{name:'Reset Gain'}));expect(onvalue).toHaveBeenLastCalledWith(0);
});
