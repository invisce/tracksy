<script lang="ts">
  import {untrack} from 'svelte';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import { radar, tonePosition } from '../lib/sound';
  let {gains,onchange}:{gains:number[];onchange:(gains:number[])=>void}=$props();
  let x=$state(0),y=$state(0);
  let active=$state(false),tone=$derived(tonePosition(gains));
  $effect(()=>{const point=tone;untrack(()=>{if(!active){x=point.x;y=point.y;}});});
  let queued:number|undefined;
  function apply(){if(queued!==undefined)return;queued=setTimeout(()=>{queued=undefined;onchange(radar(x,y));},40);}
  function move(e:PointerEvent){const el=e.currentTarget as HTMLButtonElement;if(!el.hasPointerCapture(e.pointerId))return;const r=el.getBoundingClientRect();x=Math.max(-1,Math.min(1,(e.clientX-r.left)/r.width*2-1));y=Math.max(-1,Math.min(1,1-(e.clientY-r.top)/r.height*2));apply();}
  function key(e:KeyboardEvent){if(e.ctrlKey||e.altKey||e.metaKey)return;if(!['ArrowLeft','ArrowRight','ArrowUp','ArrowDown','Home'].includes(e.key))return;e.preventDefault();if(e.key==='Home'){x=0;y=0;}else{x=Math.max(-1,Math.min(1,x+(e.key==='ArrowRight'?.1:e.key==='ArrowLeft'?-.1:0)));y=Math.max(-1,Math.min(1,y+(e.key==='ArrowUp'?.1:e.key==='ArrowDown'?-.1:0)));}apply();}
  $effect(()=>()=>clearTimeout(queued));
</script>
<section class="soundstage-shape" aria-label="Soundstage">
  <div><span class="view-label">Tone control</span><h3>Soundstage</h3><p>Drag to adjust all 10 EQ bands.</p><small>{tone.custom?'Custom EQ · Point shows its nearest tonal shape.':'Drag or use arrow keys · Home to reset'}</small></div>
  <div class="soundstage-pad-wrap"><span class="pad-top">Punch</span><span class="pad-left">Warm</span><span class="pad-right">Air</span><span class="pad-bottom">Lean</span>
    <button class="soundstage-pad" aria-label={'Shape sound: '+Math.round(x*100)+' air, '+Math.round(y*100)+' punch'} onpointerdown={e=>{active=true;e.currentTarget.setPointerCapture(e.pointerId);move(e);}} onpointermove={move} onpointerup={e=>{move(e);e.currentTarget.releasePointerCapture(e.pointerId);active=false;}} onpointercancel={()=>active=false} onkeydown={key}>
      <i style:left={(x+1)*50+'%'} style:top={(1-y)*50+'%'}></i>
    </button>
    <button class="reset-setting" aria-label="Reset soundstage" onclick={()=>{x=0;y=0;apply();}}><RotateCcw size={13}/></button>
  </div>
</section>
<style>
.soundstage-shape{display:grid;grid-template-columns:1fr 1.2fr;gap:42px;align-items:center;padding:28px 8px;margin-top:16px;border-top:1px solid #ffffff0d}.soundstage-shape h3{font-size:25px;margin:8px 0}.soundstage-shape p{color:var(--muted,#9caabd);max-width:280px;line-height:1.6}.soundstage-shape small{color:#7e8c9e;font-size:11px}.soundstage-pad-wrap{position:relative;margin:22px 38px}.soundstage-pad{display:block;position:relative;width:100%;height:160px;border-radius:22px;border:1px solid rgb(var(--accent-rgb,255 183 197) / 0.14902);background-color:#12171e;background-image:linear-gradient(rgb(var(--accent-rgb,255 183 197) / 0.03922) 1px,transparent 1px),linear-gradient(90deg,rgb(var(--accent-rgb,255 183 197) / 0.03922) 1px,transparent 1px),linear-gradient(rgb(var(--accent-rgb,255 183 197) / 0.07451) 1px,transparent 1px),linear-gradient(90deg,rgb(var(--accent-rgb,255 183 197) / 0.07451) 1px,transparent 1px);background-size:8px 8px,8px 8px,40px 40px,40px 40px;background-position:center;touch-action:none;cursor:crosshair}.soundstage-pad::before,.soundstage-pad::after{content:"";position:absolute;background:rgb(var(--accent-rgb,255 183 197) / 0.16471);pointer-events:none}.soundstage-pad::before{height:1px;width:100%;left:0;top:50%}.soundstage-pad::after{width:1px;height:100%;top:0;left:50%}.soundstage-pad i{position:absolute;width:17px;height:17px;background:var(--accent);border:3px solid #ffe9ef;border-radius:50%;transform:translate(-50%,-50%);box-shadow:0 0 24px rgb(var(--accent-rgb,255 183 197) / 0.46667);pointer-events:none}.soundstage-pad-wrap>span{position:absolute;font-size:11px;color:#a4adbc}.pad-top{top:-22px;left:50%;transform:translateX(-50%)}.pad-bottom{bottom:-22px;left:50%;transform:translateX(-50%)}.pad-left{left:-36px;top:46%}.pad-right{right:-24px;top:46%}.soundstage-pad-wrap>.reset-setting{position:absolute;right:-30px;bottom:-24px}@media(max-width:800px){.soundstage-shape{grid-template-columns:1fr;gap:6px}.soundstage-shape p{max-width:none}}
</style>
