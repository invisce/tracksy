<script lang="ts">
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import {shortcuts} from '../lib/shortcuts';
  import {panelFocus} from '../lib/focus';
  let {onclose}:{onclose:()=>void}=$props();
</script>

<section class="shortcuts-view" aria-label="Keyboard shortcuts" use:panelFocus>
  <header><h1>Keyboard shortcuts</h1><button onclick={onclose}><ArrowLeft size={16}/>Back to music</button></header>
  <p>Available while Tracksy is focused. Text fields and sliders keep their normal controls. Space activates a focused button; K always controls playback outside text fields.</p>
  <dl>{#each shortcuts as shortcut}<div><dt>{shortcut.label}</dt><dd><kbd>{shortcut.keys}</kbd></dd></div>{/each}<div><dt>Close panel / exit fullscreen</dt><dd><kbd>Esc</kbd></dd></div></dl>
</section>

<style>
.shortcuts-view{padding:24px 0 40px;max-width:850px;width:100%;align-self:flex-start}.shortcuts-view header{display:flex;align-items:center;justify-content:space-between;gap:20px}.shortcuts-view h1{font-size:30px}.shortcuts-view header button{min-height:44px;font-size:12px;color:#adb9c9}.shortcuts-view p{font-size:12px;line-height:1.8;color:#91a0b4;margin:18px 0 24px;max-width:650px}.shortcuts-view dl{margin:0}.shortcuts-view dl>div{display:flex;justify-content:space-between;align-items:center;gap:20px;padding:13px 0;border-bottom:1px solid #ffffff0b}.shortcuts-view dt{font-size:13px}.shortcuts-view dd{margin:0}.shortcuts-view kbd{font-size:12px;color:var(--accent);background:rgb(var(--accent-rgb,255 183 197) / 0.04314);border:1px solid rgb(var(--accent-rgb,255 183 197) / 0.13333);border-radius:7px;padding:5px 9px;white-space:nowrap}@media(max-width:700px){.shortcuts-view h1{font-size:23px}.shortcuts-view header{align-items:flex-start}}
</style>
