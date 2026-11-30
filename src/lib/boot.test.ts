import { expect, it, vi } from 'vitest';
import { finishBoot } from './boot';
import {applyAppearance,appearanceDefaults} from './appearance';

it('does not delay restored workspaces or reduced-motion startup', () => {
  const boot=document.createElement('div');boot.id='boot';boot.innerHTML='<i></i>';document.body.append(boot);
  finishBoot(true);expect(document.getElementById('boot')).toBeNull();
});
it('skips the cold boot morph when the saved motion setting is off',()=>{
  const boot=document.createElement('div');boot.id='boot';boot.innerHTML='<i></i>';document.body.append(boot);
  const target=document.createElement('div');target.className='ribbon-timeline';document.body.append(target);
  const animate=vi.fn();Object.defineProperty(boot.querySelector('i')!,'animate',{value:animate});
  vi.spyOn(boot.querySelector('i')!,'getBoundingClientRect').mockReturnValue({x:0,y:0,width:100,height:10} as DOMRect);
  vi.spyOn(target,'getBoundingClientRect').mockReturnValue({x:0,y:500,width:900,height:48} as DOMRect);
  const stop=applyAppearance({...appearanceDefaults,motion:'off'});
  try{finishBoot(false);expect(animate).not.toHaveBeenCalled();expect(document.getElementById('boot')).toBeNull();}
  finally{stop();boot.remove();target.remove();}
});
it('morphs the cold waveform into the actual ribbon and cleans up after completion', async () => {
  const boot=document.createElement('div');boot.id='boot';boot.innerHTML='<i></i>';document.body.append(boot);
  const target=document.createElement('div');target.className='ribbon-timeline';document.body.append(target);
  let finish: () => void = () => {};
  const finished=new Promise<void>(resolve=>finish=resolve);
  const animate=vi.fn((_frames: Keyframe[],_options: KeyframeAnimationOptions)=>({finished}));
  Object.defineProperty(boot,'animate',{value:animate});Object.defineProperty(boot.querySelector('i')!,'animate',{value:animate});
  vi.spyOn(boot.querySelector('i')!,'getBoundingClientRect').mockReturnValue({x:100,y:100,width:60,height:32} as DOMRect);
  vi.spyOn(target,'getBoundingClientRect').mockReturnValue({x:20,y:500,width:900,height:48} as DOMRect);
  finishBoot(false);expect(animate).toHaveBeenCalledTimes(2);expect(animate.mock.calls[0][1]).toMatchObject({duration:400});
  finish();await finished;await Promise.resolve();await Promise.resolve();
  expect(document.getElementById('boot')).toBeNull();target.remove();
});
