export const accents={pink:{name:'Cherry blossom',hex:'#ffb7c5',rgb:'255 183 197'},coral:{name:'Coral',hex:'#ff9f80',rgb:'255 159 128'},lilac:{name:'Lilac',hex:'#c4b5fd',rgb:'196 181 253'},mint:{name:'Mint',hex:'#9de0bd',rgb:'157 224 189'},adaptive:{name:'Cover + Volume',hex:'#ffb7c5',rgb:'255 183 197'}};
export interface Appearance {accent:keyof typeof accents;density:'comfortable'|'compact';motion:'full'|'reduced'|'off';glow:number}
export const appearanceDefaults:Appearance={accent:'pink',density:'comfortable',motion:'full',glow:1};
export function restoreAppearance(value:unknown):Appearance{
  const v=value&&typeof value==='object'?value as Partial<Appearance>:{};
  return {accent:typeof v.accent==='string'&&Object.hasOwn(accents,v.accent)?v.accent as Appearance['accent']:'pink',density:v.density==='compact'?'compact':'comfortable',motion:v.motion==='reduced'||v.motion==='off'?v.motion:'full',glow:typeof v.glow==='number'&&Number.isFinite(v.glow)?Math.max(0,Math.min(1,v.glow)):1};
}
let lastAdaptive:{root:HTMLElement;rgb:string;glow:string;energy:string}|null=null;
export function applyAdaptiveTheme(palette:[[number,number,number],[number,number,number]],volume:number,bass:number,baseGlow:number){
  const root=document.documentElement;
  const v=Math.max(0,Math.min(1,volume)),b=Math.max(0,Math.min(1,bass));
  const mix=b*0.35;
  let r=palette[0][0]*(1-mix)+palette[1][0]*mix;
  let g=palette[0][1]*(1-mix)+palette[1][1]*mix;
  let bl=palette[0][2]*(1-mix)+palette[1][2]*mix;
  const peak=Math.max(r,g,bl,0.01);
  const lift=peak<0.72?0.72/peak:1;
  r=Math.min(1,r*lift);g=Math.min(1,g*lift);bl=Math.min(1,bl*lift);
  const sat=0.45+0.55*v;
  const avg=(r+g+bl)/3;
  r=avg+(r-avg)*sat;g=avg+(g-avg)*sat;bl=avg+(bl-avg)*sat;
  const rgb=[Math.round(r*255),Math.round(g*255),Math.round(bl*255)].join(' ');
  const energy=String(Number(Math.max(0,Math.min(1,v*(0.4+0.6*b))).toFixed(3)));
  const glow=String(Number(Math.max(0,Math.min(1.4,baseGlow*(0.35+0.65*v+0.35*b*v))).toFixed(3)));
  if(!lastAdaptive||lastAdaptive.root!==root||lastAdaptive.rgb!==rgb){
    root.style.setProperty('--accent',`rgb(${rgb})`);
    root.style.setProperty('--accent-rgb',rgb);
  }
  if(!lastAdaptive||lastAdaptive.root!==root||lastAdaptive.glow!==glow){
    root.style.setProperty('--glow',glow);
  }
  if(!lastAdaptive||lastAdaptive.root!==root||lastAdaptive.energy!==energy){
    root.style.setProperty('--energy',energy);
  }
  lastAdaptive={root,rgb,glow,energy};
}
export function applyAppearance(value:Appearance){
  const root=document.documentElement;
  lastAdaptive=null;
  const properties={'--accent':accents[value.accent].hex,'--accent-rgb':accents[value.accent].rgb,'--glow':String(value.glow)};
  const before=Object.keys(properties).map(key=>[key,root.style.getPropertyValue(key)]);
  const motion=root.dataset.motion,density=root.dataset.density,theme=root.dataset.theme;
  for(const [key,setting] of Object.entries(properties))root.style.setProperty(key,setting);
  root.dataset.motion=value.motion;root.dataset.density=value.density;
  if(value.accent==='adaptive')root.dataset.theme='adaptive';else{delete root.dataset.theme;root.style.removeProperty('--energy');}
  document.dispatchEvent(new Event('tracksy-appearance'));
  return ()=>{
    lastAdaptive=null;
    for(const [key,setting] of before)if(setting)root.style.setProperty(key,setting);else root.style.removeProperty(key);
    if(motion===undefined)delete root.dataset.motion;else root.dataset.motion=motion;
    if(density===undefined)delete root.dataset.density;else root.dataset.density=density;
    if(theme===undefined)delete root.dataset.theme;else root.dataset.theme=theme;
    root.style.removeProperty('--energy');
    document.dispatchEvent(new Event('tracksy-appearance'));
  };
}
