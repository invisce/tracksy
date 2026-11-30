<script lang="ts">
import NumberControl from './NumberControl.svelte';
import type {Processing} from '../lib/model';
let {settings,onchange,native}:{settings:Processing;onchange:(settings:Processing)=>void;native:boolean}=$props();
function change(patch:Partial<Processing>){onchange({...settings,...patch});}
</script>
<section class="stereo-studio" aria-label="Stereo shaping"><h3>Stereo processing</h3><div class="stereo-cards">
<section><header><h4>Headphone crossfeed</h4><label><input type="checkbox" aria-label="Headphone crossfeed" checked={settings.crossfeed_enabled} onchange={e=>change({crossfeed_enabled:e.currentTarget.checked})}/>{settings.crossfeed_enabled?'On':'Off'}</label></header>
<NumberControl label="Crossfeed strength" value={Math.round(settings.crossfeed*100)} min={0} max={100} step={5} unit="%" defaultValue={35} disabled={!settings.crossfeed_enabled} onvalue={v=>change({crossfeed:v/100})}/><small>700 Hz low-pass · 0.25 ms delay</small></section>
<section><header><h4>Mid/side focus</h4><label><input type="checkbox" aria-label="Mid-side focus" checked={settings.focus_enabled} onchange={e=>change({focus_enabled:e.currentTarget.checked})}/>{settings.focus_enabled?'On':'Off'}</label></header>
<NumberControl label="Stereo width" value={Math.round(-settings.focus*100)} min={-100} max={100} unit="%" defaultValue={0} disabled={!settings.focus_enabled} hint="Mono / Original / Wide" onvalue={v=>change({focus:-v/100})}/><small>Stereo processing, not stem separation.</small></section>
</div><p>{native?'Native audio processing':'Desktop audio processing preview'}</p></section>
<style>.stereo-studio{padding:28px 8px 12px;margin-top:16px;border-top:1px solid #ffffff0d}h3{font-size:25px;margin-bottom:20px}.stereo-cards{display:grid;grid-template-columns:1fr 1fr;gap:18px}.stereo-cards>section{padding:22px;border:1px solid #ffffff12;border-radius:22px}header{display:flex;align-items:center;justify-content:space-between;margin-bottom:16px}h4{margin:0;font-size:16px;font-weight:500}header label{display:flex!important;flex-direction:row!important;align-items:center;gap:8px;min-height:44px}small,p{display:block;font-size:11px;color:#7f91a7;margin-top:14px}@media(max-width:1000px){.stereo-cards{grid-template-columns:1fr}}</style>
