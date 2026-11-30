<script lang="ts">
  import { onMount } from 'svelte';
  import { createAura } from '../lib/aura';
  import { neutralPalette, type Palette } from '../lib/palette';
  let {energy=0,playing=false,wide=false,colors=neutralPalette}:{energy?:number;playing?:boolean;wide?:boolean;colors?:Palette}=$props();
  let canvas:HTMLCanvasElement;
  onMount(()=>createAura(canvas,()=>({energy,playing,colors})));
</script>
<canvas bind:this={canvas} class="bass-aura" class:wide aria-hidden="true"></canvas>
<style>.bass-aura{position:absolute;inset:-25%;width:150%;height:150%;pointer-events:none;z-index:-1;filter:blur(10px);opacity:var(--glow,1)}.wide{inset:0;width:100%;height:100%;opacity:calc(.65 * var(--glow,1));z-index:0}</style>
