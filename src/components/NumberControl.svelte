<script lang="ts">
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Minus from '@lucide/svelte/icons/minus';
  import Plus from '@lucide/svelte/icons/plus';
  let { label, value, min, max, step = 1, unit = '', hint = '', defaultValue = 0, disabled = false, onvalue }: { label: string; value: number; min: number; max: number; step?: number; unit?: string; hint?: string; defaultValue?: number; disabled?: boolean; onvalue: (value: number) => void } = $props();
  let scrubbing=$state(false);
  function scrub(e:PointerEvent){if(disabled||e.button!==0)return;const node=e.currentTarget as HTMLElement;node.setPointerCapture(e.pointerId);scrubbing=true;move(e);}
  function move(e:PointerEvent){if(!scrubbing)return;const r=(e.currentTarget as HTMLElement).getBoundingClientRect();const n=min+Math.max(0,Math.min(1,(e.clientX-r.left)/r.width))*(max-min);onvalue(bound(min+Math.round((n-min)/step)*step));}
  const bound = (n: number) => Math.max(min,Math.min(max,Math.round(n*100)/100));
  function commit(e: Event) { const input = e.currentTarget as HTMLInputElement; const n = input.valueAsNumber; if (Number.isFinite(n)) onvalue(bound(n)); input.value = String(Number.isFinite(n) ? bound(n) : value); }
</script>
<div class="number-control" role="group" aria-label={label}>
  <header><span>{label}</span><button class="reset-setting" aria-label={'Reset '+label} title={'Reset to '+defaultValue+unit} {disabled} onclick={() => onvalue(defaultValue)}><RotateCcw size={13}/></button></header>
  <div><button aria-label={'Decrease '+label} disabled={disabled || value <= min} onclick={() => onvalue(bound(value-step))}><Minus size={15}/></button><label><input type="number" aria-label={label} {min} {max} {step} {disabled} {value} onchange={commit}/><span>{unit}</span></label><button aria-label={'Increase '+label} disabled={disabled || value >= max} onclick={() => onvalue(bound(value+step))}><Plus size={15}/></button></div>
  <button class="value-pad" aria-label={'Drag to adjust '+label} aria-disabled={disabled} {disabled} onpointerdown={scrub} onpointermove={move} onpointerup={()=>scrubbing=false} onpointercancel={()=>scrubbing=false} onkeydown={e=>{if(e.ctrlKey||e.altKey||e.metaKey)return;if(['ArrowLeft','ArrowRight','Home','End'].includes(e.key)){e.preventDefault();onvalue(e.key==='Home'?min:e.key==='End'?max:bound(value+(e.key==='ArrowRight'?step:-step)));}}} style:--amount={Math.max(0,Math.min(100,(value-min)/(max-min)*100))+'%'}><span></span><i></i></button>
  {#if hint}<small>{hint}</small>{/if}
</div>

<style>
  .number-control{min-width:0;padding:10px 14px 12px;border:1px solid #ffffff0e;border-radius:15px;background:#ffffff02}
  header{display:flex;align-items:center;justify-content:space-between;gap:8px;color:#91a3bb;font-size:11px;margin-bottom:5px}
  header button{width:28px;height:28px;color:#66788f;border-radius:50%;flex-shrink:0}header button:hover{color:#ffd0dc;background:rgb(var(--accent-rgb,255 183 197) / 0.04314)}
  .number-control>div{display:flex;align-items:center;justify-content:space-between;gap:6px}
  .number-control>div>button{height:34px;width:34px;flex-shrink:0;border-radius:10px;background:#ffffff04;color:#9aaac0}
  .number-control>div>button:hover{background:rgb(var(--accent-rgb,255 183 197) / 0.06667);color:#ffd0dc}
  label{display:flex!important;flex-direction:row!important;align-items:baseline;justify-content:center;gap:4px!important;min-width:0}
  .number-control input{appearance:textfield;-moz-appearance:textfield;width:80px!important;height:36px!important;padding:0!important;border:0!important;background:none!important;border-radius:5px!important;text-align:center;font-size:23px!important;font-weight:450;color:#eee3db;font-variant-numeric:tabular-nums}
  input::-webkit-inner-spin-button,input::-webkit-outer-spin-button{-webkit-appearance:none;margin:0}label>span{font-size:10px;color:#798da7}
  button:disabled,input:disabled{opacity:.35}
  small{display:block;text-align:center;font-size:9px;color:#687d98;margin-top:5px}
.value-pad{position:relative;display:block;width:100%;height:32px;margin-top:8px;border-radius:7px;touch-action:none;cursor:ew-resize;background:repeating-linear-gradient(90deg,#ffffff18 0 1px,transparent 1px 8px),linear-gradient(#ffffff03,#ffffff03);overflow:hidden}.value-pad span{position:absolute;inset:0 auto 0 0;width:var(--amount);background:linear-gradient(90deg,#54bad318,rgb(var(--accent-rgb,255 183 197) / 0.29020))}.value-pad i{position:absolute;top:5px;bottom:5px;left:clamp(2px,var(--amount),calc(100% - 3px));width:2px;background:var(--accent);box-shadow:0 0 8px rgb(var(--accent-rgb,255 183 197) / 0.35294)}.value-pad:disabled{cursor:default}
</style>
