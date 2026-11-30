export type RGB = [number,number,number];
export type Palette = [RGB,RGB];
export const neutralPalette:Palette=[[.35,.38,.44],[.23,.26,.32]];
// Sampled from the six original preview sleeves, in atlas order.
const sleeves = [[[179,37,13],[34,148,223]],[[248,160,128],[32,102,177]],[[5,87,102],[247,202,158]],[[176,136,109],[64,127,184]],[[5,60,80],[249,183,108]],[[38,60,87],[225,132,106]]];
export function normalizePalette(value:unknown):Palette {
  if(!Array.isArray(value)||value.length!==2||!value.every(c=>Array.isArray(c)&&c.length===3&&c.every(n=>typeof n==='number'&&Number.isFinite(n)&&n>=0&&n<=255)))return neutralPalette;
  return value.map(c=>c.map((n:number)=>n/255)) as Palette;
}
export const previewPalette=(sleeve:number)=>normalizePalette(sleeves[sleeve%sleeves.length]);
export const cssColor=(color:RGB)=>`rgb(${color.map(c=>Math.round(c*255)).join(' ')})`;
