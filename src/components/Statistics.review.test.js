import {readFileSync,readdirSync,writeFileSync} from 'node:fs';
import {fireEvent,render,screen} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
vi.mock('../lib/client',()=>({native:true,history:vi.fn(),artistHistory:vi.fn(),artwork:(path)=>path}));
import {history} from '../lib/client';
import {demoTracks} from '../lib/demo';
import {Workspace} from '../lib/workspace.svelte';
import {appearanceDefaults} from '../lib/appearance';
import Statistics from './Statistics.svelte';
import AppearanceSettings from './AppearanceSettings.svelte';
import PlaylistTransfer from './PlaylistTransfer.svelte';
import {capsuleForPlaylist,serializeCapsule} from '../lib/capsule';

function markup(node){
  const copy=node.cloneNode(true),controls=node.querySelectorAll('input,textarea'),copies=copy.querySelectorAll('input,textarea');
  controls.forEach((source,i)=>{const target=copies[i];if(source.tagName==='TEXTAREA')target.textContent=source.value;else if(source.type==='checkbox'||source.type==='radio')target.toggleAttribute('checked',source.checked);else target.setAttribute('value',source.value);});
  return copy.innerHTML;
}

// Explicit artifact generation uses actual component markup and the current production CSS.
it.skipIf(!process.env.TRACKSY_REVIEW)('exports a static design review with illustrative history',async()=>{
  const tracks=demoTracks(),w=new Workspace();w.tracks=tracks;
  vi.mocked(history).mockResolvedValue({listened_ms:18360000,play_count:68,early_skips:6,started_at:1790000000000,
    top_tracks:tracks.slice(0,5).map((t,i)=>({...t,plays:14-i*2,listened_ms:2400000-i*300000,last_played_at:1790000000000})),
    top_artists:[{artist:'Mira Sol',plays:23,listened_ms:7200000},{artist:'Vesper',plays:18,listened_ms:5400000},{artist:'Studio North',plays:12,listened_ms:3600000}],
    hours:Array.from({length:24},(_,hour)=>({hour,listened_ms:[0,0,0,0,0,0,1,2,4,6,3,2,1,2,3,4,2,5,7,9,10,8,4,1][hour]*60000,plays:hour>6?3:0,top_artist:hour>6?'Mira Sol':null})),
    learned_preferences:tracks.slice(0,3).map((t,i)=>({...t,score:.81-i*.07,examples:8-i,listens:7-i,skips:1})),
    instant_skips:[],obsessions:[],ghost_favorites:[],sessions:[]});
  const view=render(Statistics,{w,onback:vi.fn()});
  await screen.findByRole('button',{name:'Play '+tracks[0].title});
  await fireEvent.click(screen.getByRole('button',{name:'Listening at 20:00'}));
  const statistics=markup(view.container);view.unmount();
  const appearance=render(AppearanceSettings,{value:{...appearanceDefaults},onchange:vi.fn()});
  const settings=markup(appearance.container);appearance.unmount();
  const list={id:'review-playlist',name:'Evening rotation',ids:[tracks[0].id,tracks[2].id]};
  const capsule=capsuleForPlaylist(list,tracks,w.snapshot(),new Map(),true);
  capsule.entries.push({title:'Unreleased recording',artist:'Vesper',album:'Test pressing',duration_ms:180000,bookmarks:[]});
  const transfer=render(PlaylistTransfer,{w,list});
  await fireEvent.click(screen.getByRole('button',{name:'Paste capsule'}));
  await fireEvent.input(screen.getByRole('textbox',{name:'Playlist capsule JSON'}),{target:{value:serializeCapsule(capsule)}});
  await fireEvent.click(screen.getByRole('button',{name:'Review references'}));
  const transfers=markup(transfer.container);transfer.unmount();
  const cssFile=readdirSync('dist/assets').find(name=>name.endsWith('.css'));
  expect(cssFile).toBeTruthy();
  let css=readFileSync('dist/assets/'+cssFile,'utf8');
  for(const name of new Set((statistics+settings+transfers).match(/svelte-[a-z0-9]+/g)))expect(css).toContain(name);
  css=css.replaceAll('url(/artwork/','url(../public/artwork/').replaceAll('url("/artwork/','url("../public/artwork/');
  css=css.replace(/url\((['"]?)([^)'"\s]+\.woff2)\1\)/g,(_all,quote,path)=>`url(${quote}../dist/assets/${path.split('/').pop()}${quote})`);
  const html=`<!doctype html><html lang="en" data-motion="off"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Tracksy design review</title><style>${css}</style><style>body{overflow:auto}.review-note{padding:16px 30px;background:#1c222b;color:#acb7c7;font-size:12px}.review-note a{color:#ffb7c5;margin-left:16px}.review-section{max-width:1300px;margin:auto}.settings-view{padding:35px!important}#appearance{border-top:1px solid #ffffff18}#appearance h1{font-size:32px;margin-bottom:25px}</style><body><div class="review-note">Static layout preview · Illustrative data · Controls are not active<a href="#statistics">Statistics</a><a href="#appearance">Appearance</a><a href="#transfers">Playlist capsules</a></div><main class="review-section"><div id="statistics">${statistics}</div><section id="appearance" class="settings-view"><h1>Settings</h1>${settings}</section><section id="transfers" class="settings-view">${transfers}</section></main></body></html>`;
  writeFileSync('design/statistics-and-appearance.html',html);
});
