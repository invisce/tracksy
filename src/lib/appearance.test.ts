import {expect,it,vi} from 'vitest';
import {accents,appearanceDefaults,applyAppearance,restoreAppearance} from './appearance';
import {restoreSession} from './model';
import {motionDuration} from './motion';
it('migrates appearance settings and bounds malformed persisted values',()=>{
  expect(restoreSession({version:1}).appearance).toEqual(appearanceDefaults);
  const appearance={accent:'mint',density:'compact',motion:'off',glow:.35};
  expect(restoreSession(JSON.parse(JSON.stringify({version:1,appearance}))).appearance).toEqual(appearance);
  expect(restoreAppearance({accent:'__proto__',density:'tiny',motion:'fast',glow:NaN})).toEqual(appearanceDefaults);
  expect(restoreAppearance({glow:99}).glow).toBe(1);expect(restoreAppearance({glow:-1}).glow).toBe(0);
});
it('applies all appearance values and restores previous root styles on cleanup',()=>{
  const root=document.documentElement,previous=root.style.getPropertyValue('--accent');
  const stop=applyAppearance({accent:'lilac',density:'compact',motion:'off',glow:0});
  try{expect(root.style.getPropertyValue('--accent')).toBe(accents.lilac.hex);expect(root.style.getPropertyValue('--glow')).toBe('0');expect(root.dataset.density).toBe('compact');expect(motionDuration(300)).toBe(0);}
  finally{stop();}
  expect(root.style.getPropertyValue('--accent')).toBe(previous);
});
it('keeps system reduced motion above the full-motion preference',()=>{
  const stop=applyAppearance({...appearanceDefaults});const media=window.matchMedia;
  Object.defineProperty(window,'matchMedia',{configurable:true,value:vi.fn(()=>({matches:true}))});
  try{expect(motionDuration(300)).toBe(0);}finally{Object.defineProperty(window,'matchMedia',{configurable:true,value:media});stop();}
});
