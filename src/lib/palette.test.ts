import { expect,it } from 'vitest';
import { normalizePalette,neutralPalette,cssColor,previewPalette } from './palette';
it('normalizes real cover colors and safely rejects malformed context data',()=>{
  const palette=normalizePalette([[255,0,128],[0,64,255]]);
  expect(cssColor(palette[0])).toBe('rgb(255 0 128)');
  expect(palette[1][2]).toBe(1);
  for(const value of [null,[],[[NaN,0,0],[0,0,0]],[[256,0,0],[0,0,0]],['pink','blue']])expect(normalizePalette(value)).toEqual(neutralPalette);
  expect(previewPalette(1)).not.toEqual(previewPalette(2));
});
