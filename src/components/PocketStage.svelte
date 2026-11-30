<script lang="ts">
  import {onMount} from 'svelte';
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import {native,pocket,type PocketStatus} from '../lib/client';
  let status=$state<PocketStatus|null>(null),busy=$state(false),error=$state('');
  async function run(action:'start'|'stop'|'status'){if(!native)return;busy=action!=='status';try{status=await pocket(action);error='';}catch(e){error=String(e);}finally{busy=false;}}
  onMount(()=>{void run('status');const timer=setInterval(()=>run('status'),5000);return()=>clearInterval(timer);});
</script>
<section class="pocket-stage" aria-label="PocketStage"><div><Smartphone size={26}/><span class="view-label">PocketStage</span><h3>Phone controls</h3><p>Control playback, lyrics and EQ over local Wi-Fi.</p><button disabled={!native||busy} onclick={()=>run(status?.running?'stop':'start')}>{status?.running?'Stop sharing':busy?'Starting…':'Connect a phone'}</button><small>{!native?'Available in the desktop app.':status?.running?'Sharing on your local network · '+Math.ceil(status.expires_in_seconds/60)+' min remaining':'Off until you turn it on. No account or cloud.'}</small>{#if error}<p role="alert">{error}</p>{/if}</div>
  {#if status?.running}<div class="pairing"><div class="pairing-code">{@html status.qr_svg || ''}</div><p>Scan to pair · {status.clients} connected</p><input aria-label="Phone pairing link" readonly value={status.pairing_url || ''} onfocus={e=>e.currentTarget.select()}/><small>Anyone with this pairing link can control playback until sharing stops. Use a trusted Wi-Fi network.</small></div>{/if}
</section>
<style>
.pocket-stage{display:flex;justify-content:space-between;gap:32px;padding:30px 8px;border-top:1px solid #ffffff0d}.pocket-stage :global(svg){color:var(--accent);display:inline-block;vertical-align:middle}.pocket-stage .view-label{display:inline-block;margin:0 10px;vertical-align:top}.pocket-stage h3{font-size:25px;margin:14px 0}.pocket-stage p{color:#96a4b6;font-size:13px;line-height:1.5;max-width:350px}.pocket-stage button{padding:11px 18px;border:1px solid rgb(var(--accent-rgb,255 183 197) / 0.20000);border-radius:12px;color:var(--accent);background:rgb(var(--accent-rgb,255 183 197) / 0.04706)}.pocket-stage small{display:block;margin-top:12px;font-size:11px;color:#7e8c9e;max-width:330px}.pairing{flex:none;width:210px}.pairing-code{background:white;width:170px;height:170px;border-radius:16px;padding:8px}.pairing-code :global(svg){width:100%;height:100%}.pairing p{font-size:11px}.pairing input{font-size:10px;width:100%;box-sizing:border-box;background:#171d24;border:1px solid #ffffff15;border-radius:8px;color:#c7b2bc;padding:9px}@media(max-width:700px){.pocket-stage{flex-wrap:wrap}}
</style>
