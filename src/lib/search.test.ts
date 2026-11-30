import { expect, it } from 'vitest';
import { searchEntries } from './search';
import { demoTracks } from './demo';

it('ranks exact titles ahead of fuzzy matches and combines artist/album tokens', () => {
  const tracks=demoTracks();
  expect(searchEntries(tracks,'prcln')[0].track?.title).toBe('Porcelain');
  expect(searchEntries(tracks,'A Place Between')[0].track?.id).toBe('preview-2');
  expect(searchEntries(tracks,'Mira Open').filter(hit=>hit.track).every(hit=>hit.track?.artist==='Mira Sol')).toBe(true);
  expect(searchEntries(tracks,'Vesper')[0].track?.id).toBe('preview-0');
});
it('handles literal punctuation, accents, empty queries and replacement libraries', () => {
  const tracks=demoTracks().map((t,i)=>i===0?{...t,title:'Café [Live]'}:t);
  expect(searchEntries(tracks,'cafe [live]')[0].track?.id).toBe('preview-0');
  expect(searchEntries(tracks,'zzz_no_match')).toEqual([]);
  expect(searchEntries(tracks,'   ').every(hit=>!hit.track)).toBe(true);
  const changed=tracks.map((t,i)=>i===0?{...t,title:'Renamed'}:t);
  expect(searchEntries(changed,'Renamed')[0].track?.title).toBe('Renamed');
  expect(searchEntries(demoTracks(10000),'light')).toHaveLength(10);
});
