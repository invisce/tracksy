import {expect,it,vi} from 'vitest';
import {Fullscreen} from './fullscreen';
function port(initial=false){let value=initial;const calls:boolean[]=[];return {calls,window:vi.fn(async(enabled?:boolean)=>{if(enabled!==undefined){value=enabled;calls.push(enabled);}return value;})};}
it('enters real fullscreen once for song-to-lyrics changes and restores the prior state',async()=>{
  for(const initial of [false,true]){
    const p=port(initial),screen=new Fullscreen(p.window);
    await screen.stage(true);await screen.stage(true);await screen.stage(false);
    expect(p.calls).toEqual(initial ? [] : [true,false]);
  }
});
it('orders rapid entry and exit and recovers after a rejected window request',async()=>{
  const p=port(),screen=new Fullscreen(p.window);
  await Promise.all([screen.stage(true),screen.stage(false),screen.stage(true)]);
  expect(p.calls).toEqual([true,false,true]);
  p.window.mockRejectedValueOnce(new Error('Window unavailable'));
  await expect(screen.stage(false)).rejects.toThrow('Window unavailable');
  await screen.stage(false);expect(p.calls.at(-1)).toBe(false);
});
it('honors F11 overrides and leaves fullscreen with Escape',async()=>{
  const p=port(),screen=new Fullscreen(p.window);
  await screen.stage(true);await screen.toggle();await screen.stage(false);
  expect(p.calls).toEqual([true,false]);
  await screen.toggle();await screen.exit();expect(p.calls.slice(-2)).toEqual([true,false]);
});
