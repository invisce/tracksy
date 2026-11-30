<script lang="ts">
  import Settings from '@lucide/svelte/icons/settings';
  import Power from '@lucide/svelte/icons/power';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import NumberControl from './NumberControl.svelte';
  import Sleeve from './Sleeve.svelte';
  import { demoWave } from '../lib/demo';
  import { mixGains, mixDefaults, formatTime, type Track, type Mix } from '../lib/model';
  import { morph } from '../lib/motion';
  import {waveSegment} from '../lib/waveform';
  let { current, next, wave, nextWave = [], settings, native, onchange }: { current: Track | null; next?: Track; wave: number[][]; nextWave?:number[][]; settings: Mix; native: boolean; onchange: (settings: Mix) => void } = $props();
  let options = $state(false), inspect = $state(50), tab = $state('Timing');
  let gains = $derived(mixGains(inspect / 100, settings));
  let outgoing = $derived(waveSegment(wave,Math.max(0,(current?.duration_ms||0)-settings.seconds*1000),current?.duration_ms||0,current?.duration_ms||0).map((p,i) => { const h = Math.max(1,(p[0] || 0)*27); return `M${i/139*1000},${46-h}v${h*2}`; }).join(''));
  let incoming = $derived(waveSegment(nextWave.length?nextWave:native?[]:demoWave,settings.incomingStart*1000,(settings.incomingStart+settings.seconds)*1000,next?.duration_ms||0).map((p,i) => { const h = Math.max(1,(p[1] || 0)*27); return `M${i/139*1000},${134-h}v${h*2}`; }).join(''));
  let curves = $derived([0,1].map(band => Array.from({length:81},(_,i) => {
    const gain = mixGains(i/80,settings)[band];
    return `${i ? 'L' : 'M'}${i/80*1000},${band === 0 ? 76-gain*60 : 164-gain*60}`;
  }).join('')));
  function reset(key: keyof Mix) { onchange({...settings,[key]:mixDefaults[key]}); }
</script>

<div class="mix-studio" class:mix-disabled={!settings.enabled}>
  <div class="mix-heading"><p>Drag through the blend to examine each track.</p><div class="mix-heading-actions"><button class="mix-power" class:on={settings.enabled} role="switch" aria-label="Overlap" aria-checked={settings.enabled} onclick={() => onchange({...settings,enabled:!settings.enabled})}><Power size={15}/><span>{settings.enabled ? 'On' : 'Off'}</span></button><button class="mix-gear" class:active={options} aria-label="Overlap options" aria-expanded={options} aria-controls="mix-options" onclick={() => morph(() => options = !options)}><Settings size={20}/></button></div></div>
  <div class="mix-layout" class:mix-editing={options}><div class="mix-examination">
  <div class="mix-records">
    <div>{#if current}<Sleeve track={current}/>{/if}<span><small>Outgoing</small><strong>{current?.title || 'Choose a track'}</strong><span>{current?.artist}</span></span><time>{formatTime(Math.max(0,(current?.duration_ms || 0)-settings.seconds*1000))} → {formatTime(current?.duration_ms || 0)}</time></div>
    <div>{#if next}<Sleeve track={next}/>{/if}<span><small>Incoming</small><strong>{next?.title || 'Add a track to Up next'}</strong><span>{next?.artist}</span></span><time>{formatTime(settings.incomingStart*1000)} → {formatTime((settings.incomingStart+settings.seconds)*1000)}</time></div>
  </div>
  <div class="mix-timeline" class:bass-swap={settings.bass === 'swap'}>
    <div class="mix-ruler">{#each [0,1,2,3,4] as at}<span>{(settings.seconds*at/4).toFixed(1).replace('.0','')}s</span>{/each}</div>
    <svg viewBox="0 0 1000 180" preserveAspectRatio="none" aria-hidden="true">
      <defs><linearGradient id="mix-out"><stop stop-color="var(--accent)" stop-opacity=".22"/><stop offset="1" stop-color="var(--accent)" stop-opacity=".02"/></linearGradient><linearGradient id="mix-in"><stop stop-color="#42bddd" stop-opacity=".02"/><stop offset="1" stop-color="#42bddd" stop-opacity=".22"/></linearGradient></defs>
      <rect x="0" y="0" width="1000" height="88" fill="url(#mix-out)"/><rect x="0" y="92" width="1000" height="88" fill="url(#mix-in)"/>
      {#each [250,500,750] as x}<path d={'M'+x+' 0V180'} class="mix-grid"/>{/each}
      <path d={outgoing} class="mix-wave mix-out"/><path d={incoming} class="mix-wave mix-in"/>
      {#each curves as d,i}<path {d} class:mix-out={i === 0} class:mix-in={i === 1} class="mix-curve"/>{/each}
      {#if settings.enabled && settings.bass === 'swap'}<path d={'M0 82H'+(settings.bassPoint*10-20)+'L'+(settings.bassPoint*10+20)+' 98H1000'} class="mix-bass"/>{/if}
    </svg>
    <div class="mix-cursor" class:near-end={inspect > 85} style:left={inspect+'%'}><span>{(settings.seconds*inspect/100).toFixed(1)}s</span></div>
    <input type="range" aria-label="Inspect overlap" min="0" max="100" step="0.1" bind:value={inspect}/>
  </div>
  <div class="mix-readout"><span><i></i>Outgoing <strong>{Math.round(gains[0]*100)}%</strong></span><span>{settings.enabled ? (settings.curve === 'equal-power' ? 'Equal power' : 'Linear')+' · '+settings.seconds+'s' : 'Overlap off'}<button class="reset-setting" aria-label="Reset inspection position" title="Reset to the middle" onclick={() => inspect = 50}><RotateCcw size={12}/></button></span><span><i></i>Incoming <strong>{Math.round(gains[1]*100)}%</strong></span></div>
  </div>
  {#if options}<section id="mix-options" class="mix-options" aria-label="Overlap options">
    <header><strong>Mix settings</strong><span>{settings.enabled ? native?'Next transition':'Design preview' : 'Off · settings kept'}</span></header>
    <nav class="mix-setting-tabs" aria-label="Mix settings categories">{#each ['Timing','Shape','Levels'] as name}<button aria-pressed={tab === name} onclick={() => tab = name}>{name}</button>{/each}</nav>
    {#if tab === 'Timing'}
      <NumberControl label="Overlap duration" value={settings.seconds} min={2} max={12} step={0.5} unit="s" defaultValue={mixDefaults.seconds} disabled={!settings.enabled} onvalue={seconds => onchange({...settings,seconds})}/>
      <NumberControl label="Incoming cue" value={settings.incomingStart} min={0} max={30} step={0.5} unit="s" disabled={!settings.enabled} onvalue={incomingStart => onchange({...settings,incomingStart})}/>
      <p class="mix-setting-help">Choose the length of the blend and where the incoming track begins.</p>
    {:else if tab === 'Shape'}
      <fieldset disabled={!settings.enabled}><legend>Volume curve <button class="reset-setting" aria-label="Reset volume curve" title="Reset to Equal power" onclick={() => reset('curve')}><RotateCcw size={13}/></button></legend>{#each ['equal-power','linear'] as curve}<button aria-pressed={settings.curve === curve} onclick={() => onchange({...settings,curve:curve as Mix['curve']})}>{curve === 'equal-power' ? 'Equal power' : 'Linear'}</button>{/each}<small>{settings.curve === 'equal-power' ? 'Smooth volume through the middle.' : 'An even fade for each track.'}</small></fieldset>
      <fieldset disabled={!settings.enabled}><legend>Bass handoff <button class="reset-setting" aria-label="Reset bass handoff" title="Reset to Keep both" onclick={() => reset('bass')}><RotateCcw size={13}/></button></legend>{#each ['keep','swap'] as bass}<button aria-pressed={settings.bass === bass} onclick={() => onchange({...settings,bass:bass as Mix['bass']})}>{bass === 'keep' ? 'Keep both' : 'Center swap'}</button>{/each}</fieldset>
      <NumberControl label="Bass handoff point" value={settings.bassPoint} min={25} max={75} step={5} unit="%" defaultValue={mixDefaults.bassPoint} disabled={!settings.enabled || settings.bass !== 'swap'} onvalue={bassPoint => onchange({...settings,bassPoint})}/>
    {:else}
      <NumberControl label="Outgoing level" value={settings.outgoingDb} min={-12} max={0} step={0.5} unit="dB" disabled={!settings.enabled} onvalue={outgoingDb => onchange({...settings,outgoingDb})}/>
      <NumberControl label="Incoming level" value={settings.incomingDb} min={-12} max={0} step={0.5} unit="dB" disabled={!settings.enabled} onvalue={incomingDb => onchange({...settings,incomingDb})}/>
      <p class="mix-setting-help">Trim each track independently without changing master volume.</p>
    {/if}
  </section>{/if}
  </div>
  <p class="mix-preview-note">{native?'Native dual-deck mixing · Changes apply to the next blend. An unprepared incoming track skips the overlap to protect playback.':'Design preview · Audio mixing runs in the desktop app.'}</p>
</div>
