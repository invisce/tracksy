import { expect, it } from 'vitest';
import { blendWave, waveSamples, WaveCache } from './waveform';

it('resamples all three bands onto stable positions and blends continuously', () => {
  const from = waveSamples([[0, .5, 1], [1, .5, 0]], 3);
  const to = waveSamples([], 3);
  expect(from).toEqual([[0, .5, 1], [.5, .5, .5], [1, .5, 0]]);
  expect(blendWave(from, to, 0)).toEqual(from);
  expect(blendWave(from, to, 1)).toEqual(to);
  const halfway = blendWave(from, to, .5);
  expect(halfway[0]).toEqual([0, .25, .5]);
  expect(blendWave(halfway, from, 0)).toEqual(halfway);
});

it('keeps only 32 recent results, including early events and file revisions', () => {
  const cache = new WaveCache();
  for (let i=0;i<32;i++) cache.put({id:String(i),key:'old',peaks:[[.5,.5,.5]],error:null});
  expect(cache.get('0')?.key).toBe('old');
  cache.put({id:'new',key:'new',peaks:[],error:null});
  expect(cache.get('1')).toBeUndefined();
  cache.put({id:'0',key:'changed-file',peaks:null,error:'Cannot decode'});
  expect(cache.get('0')).toMatchObject({key:'changed-file',error:'Cannot decode'});
});
