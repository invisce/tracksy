<script lang="ts">
  import FolderPlus from '@lucide/svelte/icons/folder-plus';
  import type {Crate} from '../lib/model';
  let {ids,crates,onsave,oncancel}:{ids:string[];crates:Crate[];onsave:(crate:string,ids:string[])=>void;oncancel:()=>void}=$props();
  let over=$state<string|null>(null);
  let targets=$derived([{id:'',name:'Saved tracks'},...crates.filter(c=>!c.rule).slice(0,2)]);
  function accepts(e:DragEvent){return ids.length>0 && !!e.dataTransfer?.types.includes('tracksy/track');}
  function hover(e:DragEvent,id:string){if(!accepts(e))return;e.preventDefault();if(e.dataTransfer)e.dataTransfer.dropEffect='copy';over=id;}
  function drop(e:DragEvent,id:string){
    if(!accepts(e))return;
    e.preventDefault();e.stopPropagation();
    if(e.dataTransfer?.getData('tracksy/track')===ids[0])onsave(id,[...ids]);
    over=null;oncancel();
  }
</script>

<div class="crate-drop-shell" class:open={ids.length>0} inert={!ids.length} aria-hidden={!ids.length}>
 <div class="crate-drop-clip">
  <section class="crate-drop-shelf" aria-label="Playlist drop targets">
    <span>Save {ids.length===1?'this track':ids.length+' tracks'} <small>Drop to save · Esc to cancel</small></span>
    <div>{#each targets as target (target.id)}<button class:over={over===target.id} title={target.name} ondragover={e=>hover(e,target.id)} ondragenter={e=>hover(e,target.id)} ondragleave={()=>over=null} ondrop={e=>drop(e,target.id)} onclick={()=>{onsave(target.id,[...ids]);oncancel();}} aria-label={'Save dragged tracks to '+target.name}><FolderPlus size={16}/><span>{target.name}</span></button>{/each}</div>
  </section>
 </div>
</div>

<style>
  .crate-drop-shelf button{min-width:0;max-width:100%}.crate-drop-shelf button span{min-width:0;max-width:170px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}.crate-drop-shelf button :global(svg){flex:none}
  .crate-drop-shell{position:sticky;top:0;z-index:8;display:grid;grid-template-rows:0fr;opacity:0;transition:grid-template-rows .18s ease,opacity .18s ease}.crate-drop-shell.open{grid-template-rows:1fr;opacity:1}.crate-drop-clip{min-height:0;overflow:hidden}@media(prefers-reduced-motion:reduce){.crate-drop-shell{transition:none}}
  .crate-drop-shelf{padding:14px 16px;margin:8px 0;background:#151b24;border:1px solid rgb(var(--accent-rgb,255 183 197) / 0.16863);border-radius:16px;box-shadow:0 8px 24px #0003;display:flex;align-items:center;gap:20px}.crate-drop-shelf>span{font-size:12px;color:#ead7df}.crate-drop-shelf small{display:block;margin-top:4px;font-size:10px;color:#8798ad}.crate-drop-shelf>div{display:flex;gap:8px;flex:1;flex-wrap:wrap}.crate-drop-shelf button{display:flex;align-items:center;justify-content:center;gap:8px;min-height:44px;padding:9px 14px;font-size:12px;color:#d3bcc7;border:1px solid rgb(var(--accent-rgb,255 183 197) / 0.14902);border-radius:12px;transition:background .16s,border-color .16s,transform .16s}.crate-drop-shelf button.over,.crate-drop-shelf button:focus-visible{color:var(--accent);background:rgb(var(--accent-rgb,255 183 197) / 0.10196);border-color:rgb(var(--accent-rgb,255 183 197) / 0.50588);transform:translateY(-2px)}@media(prefers-reduced-motion:reduce){.crate-drop-shelf button{transition:none;transform:none!important}}@media(max-width:800px){.crate-drop-shelf{gap:10px;align-items:flex-start;flex-direction:column}.crate-drop-shelf button{padding:8px 10px}}
</style>
