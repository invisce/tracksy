import {expect,it} from 'vitest';
import {radar,response,tonePosition} from './sound';
it('matches neutral and isolated biquad center gain',()=>{
  expect(response(Array(10).fill(0),1000)).toBeCloseTo(0,8);
  const gains=Array(10).fill(0);gains[5]=6;
  expect(response(gains,1000)).toBeCloseTo(6,8);
  expect(Math.abs(response(gains,30))).toBeLessThan(.01);
});
it('keeps the phone and desktop soundstage mapping within band limits',()=>{
  expect(radar(0,0)).toEqual(Array(10).fill(0));
  expect(radar(1,1)).toEqual([5,4,1,-2,-2,0,1,3,4,5]);
  expect(radar(2,-2).every(v=>Math.abs(v)<=12)).toBe(true);
});
it('recovers shared soundstage coordinates and identifies manual curves',()=>{
  const point=tonePosition(radar(.5,-.3));expect(point.x).toBeCloseTo(.5,1);expect(point.y).toBeCloseTo(-.3,1);expect(point.custom).toBe(false);
  expect(tonePosition([0,0,0,0,0,9,0,0,0,0]).custom).toBe(true);
});
it('preserves positions between visual grid lines without gain snapping',()=>{
  const point=tonePosition(radar(.137579,-.281473));
  expect(point.x).toBeCloseTo(.137579,9);
  expect(point.y).toBeCloseTo(-.281473,9);
});
