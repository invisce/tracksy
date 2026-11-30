<script lang="ts">
  import {accents,appearanceDefaults,type Appearance} from '../lib/appearance';
  import NumberControl from './NumberControl.svelte';
  let {value,onchange}:{value:Appearance;onchange:(value:Appearance)=>void}=$props();
  function set(patch:Partial<Appearance>){onchange({...value,...patch});}
</script>
<section class="appearance-settings" aria-label="Appearance">
  <header><h2>Appearance</h2><button onclick={()=>onchange({...appearanceDefaults})}>Reset appearance</button></header>
  <fieldset><legend>Accent</legend><div class="accent-choices">{#each Object.entries(accents) as [id,accent]}<button aria-pressed={value.accent===id} onclick={()=>set({accent:id as Appearance['accent']})}><i class:adaptive-dot={id==='adaptive'} style:background={id==='adaptive'?'conic-gradient(#ffb7c5,#ff9f80,#c4b5fd,#9de0bd,#ffb7c5)':accent.hex}></i>{accent.name}</button>{/each}</div></fieldset>
  <div class="appearance-options"><fieldset><legend>Library density</legend><div>{#each ['comfortable','compact'] as density}<button aria-pressed={value.density===density} onclick={()=>set({density:density as Appearance['density']})}>{density==='comfortable'?'Comfortable':'Compact'}</button>{/each}</div></fieldset>
  <fieldset><legend>Motion</legend><div>{#each ['full','reduced','off'] as motion}<button aria-pressed={value.motion===motion} onclick={()=>set({motion:motion as Appearance['motion']})}>{motion==='full'?'Full':motion==='reduced'?'Reduced':'Off'}</button>{/each}</div><small>System reduced motion takes priority.</small></fieldset></div>
  <div class="glow-control"><NumberControl label="Cover glow" value={Math.round(value.glow*100)} min={0} max={100} step={5} unit="%" defaultValue={100} onvalue={glow=>set({glow:glow/100})}/><p>{value.accent==='adaptive'?'Accent color and glow adapt live to the song cover and playback volume.':'Artwork colors stay independent of the interface accent.'}</p></div>
</section>
<style>
  .appearance-settings header{display:flex;justify-content:space-between;gap:16px;align-items:center}.appearance-settings header>button{font-size:11px;color:#94a0b4;min-height:44px;text-decoration:underline}
  fieldset{padding:0;margin:20px 0;border:0;min-width:0}legend{font-size:12px;color:#a5afbf;margin-bottom:12px}.appearance-settings fieldset>div{display:flex;gap:8px;flex-wrap:wrap}.appearance-settings fieldset button{min-height:44px;padding:9px 14px;border:1px solid #ffffff12;border-radius:9px;font-size:12px}.appearance-settings fieldset button[aria-pressed=true]{color:var(--accent);border-color:var(--accent);background:rgb(var(--accent-rgb)/.07)}
  .accent-choices i{width:14px;height:14px;border-radius:50%;flex:none}.appearance-options{display:grid;grid-template-columns:1fr 1fr;gap:24px}.appearance-options small{display:block;margin-top:10px;font-size:10px;color:#8998aa}.glow-control{display:flex;align-items:center;gap:24px}.glow-control>:global(.number-control){width:260px;flex:none}.glow-control p{font-size:11px!important;color:#8998aa!important;max-width:260px;line-height:1.7}
  @media(max-width:850px){.appearance-options{grid-template-columns:1fr;gap:0}.glow-control{flex-direction:column;align-items:flex-start;gap:12px}.glow-control>:global(.number-control){width:100%;max-width:360px}}
</style>
