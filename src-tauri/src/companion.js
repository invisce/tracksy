'use strict';
const $ = id => document.getElementById(id);
const pairing = location.hash.slice(1);
const token = /^[a-f0-9]{64}$/.test(pairing) ? pairing : sessionStorage.getItem('tracksyPocketToken') || '';
if (/^[a-f0-9]{64}$/.test(pairing)) sessionStorage.setItem('tracksyPocketToken', pairing);
if (location.hash) history.replaceState(null, '', location.pathname);
const headers = {Authorization: `Bearer ${token}`};
let snapshot = {playing:false,position_ms:0,duration_ms:0,lyrics:[],xy:[0,0]};
let received = performance.now(), connected = false, lyricKey = '', active = -1, seekDragging = false, lastXy = 0, idle;
const xyPointers = new Map();
const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
const time = ms => `${Math.floor(ms/60000)}:${String(Math.floor(ms/1000)%60).padStart(2,'0')}`;
function awake(){document.body.classList.remove('idle');clearTimeout(idle);idle=setTimeout(()=>{if(connected&&snapshot.playing&&!document.querySelector('details[open]'))document.body.classList.add('idle');},3500);}
for(const event of ['pointermove','pointerdown','keydown','touchstart']) addEventListener(event,awake,{passive:true});
function connection(value,message){const changed=connected!==value;connected=value;$('status').textContent=message;for(const id of ['play','prev','next','seek','reset'])$(id).disabled=!value;$('pad').setAttribute('aria-disabled',String(!value));if(changed||!value)awake();}
function drawXy(x,y){$('dot').style.left=`${(x+1)*50}%`;$('dot').style.top=`${(1-y)*50}%`;$('xy-value').textContent=`Warm to airy ${Math.round(x*100)} · Bass punch ${Math.round(y*100)}`;}
function update(next){
  const changed=snapshot.playing!==next.playing;snapshot=next;if(changed)awake();received=performance.now();$('title').textContent=next.title||'No track selected';$('artist').textContent=next.artist;$('play').textContent=next.playing?'Pause':'Play';$('seek').max=String(Math.max(1,next.duration_ms));$('duration').textContent=time(next.duration_ms);if(!xyPointers.size)drawXy(...next.xy);
  const key=JSON.stringify(next.lyrics);
  if(key!==lyricKey){lyricKey=key;active=-1;$('lyrics').replaceChildren();const plain=next.lyrics.every(line=>line.at_ms===null);$('lyrics').classList.toggle('plain',plain);for(const line of next.lyrics){const p=document.createElement('p');p.textContent=line.text;$('lyrics').append(p);}if(!next.lyrics.length){const p=document.createElement('p');p.className='empty';p.textContent='No lyrics available.';$('lyrics').append(p);}}
  connection(true,'');
}
async function command(command){
  if(!connected)return;
  try{const response=await fetch('/control',{method:'POST',headers:{...headers,'Content-Type':'application/json'},body:JSON.stringify(command)});if(!response.ok)throw Error(response.status===401||response.status===410?'Pair again from the desktop.':'This control could not be applied.');}
  catch(error){$('status').textContent=error.message;}
}
$('play').addEventListener('click',()=>command({kind:snapshot.playing?'pause':'play'}));
$('prev').addEventListener('click',()=>command({kind:'prev'}));$('next').addEventListener('click',()=>command({kind:'next'}));
$('seek').addEventListener('pointerdown',()=>{seekDragging=true;});$('seek').addEventListener('input',()=>{$('elapsed').textContent=time(Number($('seek').value));});$('seek').addEventListener('change',()=>{seekDragging=false;command({kind:'seek',position_ms:Number($('seek').value)});});$('seek').addEventListener('pointerup',()=>{seekDragging=false;});$('seek').addEventListener('pointercancel',()=>{seekDragging=false;});
function sendXy(x,y,force=false){if(!connected)return;x=Math.max(-1,Math.min(1,x));y=Math.max(-1,Math.min(1,y));drawXy(x,y);snapshot.xy=[x,y];if(force||performance.now()-lastXy>80){lastXy=performance.now();command({kind:'xy',x,y});}}
function point(force=false){const points=[...xyPointers.values()];if(!points.length||(points[0].type==='touch'&&points.length<2))return;const pair=points.slice(0,points[0].type==='touch'?2:1);const x=pair.reduce((sum,p)=>sum+p.x,0)/pair.length,y=pair.reduce((sum,p)=>sum+p.y,0)/pair.length;const box=$('pad').getBoundingClientRect();sendXy(2*(x-box.left)/box.width-1,1-2*(y-box.top)/box.height,force);}
$('pad').addEventListener('pointerdown',event=>{if(!connected)return;xyPointers.set(event.pointerId,{x:event.clientX,y:event.clientY,type:event.pointerType});$('pad').setPointerCapture(event.pointerId);point(true);});$('pad').addEventListener('pointermove',event=>{if(xyPointers.has(event.pointerId)){xyPointers.set(event.pointerId,{x:event.clientX,y:event.clientY,type:event.pointerType});point();}});$('pad').addEventListener('pointerup',event=>{if(xyPointers.has(event.pointerId)){point(true);xyPointers.delete(event.pointerId);if($('pad').hasPointerCapture(event.pointerId))$('pad').releasePointerCapture(event.pointerId);}});$('pad').addEventListener('lostpointercapture',event=>xyPointers.delete(event.pointerId));$('pad').addEventListener('pointercancel',event=>xyPointers.delete(event.pointerId));
$('pad').addEventListener('keydown',event=>{let[x,y]=snapshot.xy;const delta=event.shiftKey?.2:.05;if(event.key==='ArrowLeft')x-=delta;else if(event.key==='ArrowRight')x+=delta;else if(event.key==='ArrowUp')y+=delta;else if(event.key==='ArrowDown')y-=delta;else if(event.key==='Home'){x=0;y=0;}else return;event.preventDefault();sendXy(x,y,true);});$('reset').addEventListener('click',()=>sendXy(0,0,true));
$('fullscreen').hidden=!document.fullscreenEnabled;$('fullscreen').addEventListener('click',async()=>{try{if(document.fullscreenElement)await document.exitFullscreen();else await document.documentElement.requestFullscreen();}catch{$('status').textContent='Full screen is unavailable in this browser.';}});document.addEventListener('fullscreenchange',()=>{$('fullscreen').textContent=document.fullscreenElement?'Exit fullscreen':'Fullscreen';});
function animate(){let position=Math.min(snapshot.duration_ms,snapshot.position_ms+(snapshot.playing&&connected?Math.min(750,performance.now()-received):0));if(snapshot.phrase_loop){const [a,b]=snapshot.phrase_loop;if(b>a&&position>=b)position=a+(position-a)%(b-a);}if(!seekDragging){$('seek').value=String(position);$('elapsed').textContent=time(position);}let index=-1;for(let i=0;i<snapshot.lyrics.length;i++)if(snapshot.lyrics[i].at_ms!==null&&snapshot.lyrics[i].at_ms<=position)index=i;if(index!==active){active=index;const nodes=$('lyrics').children;for(let i=0;i<nodes.length;i++)nodes[i].classList.toggle('active',i===active);const row=nodes[active];if(row)$('lyrics').scrollTo({top:row.offsetTop-$('lyrics').offsetTop-$('lyrics').clientHeight/2+row.clientHeight/2,behavior:reduced?'instant':'smooth'});}requestAnimationFrame(animate);}
async function connect(){
  if(!/^[a-f0-9]{64}$/.test(token)){connection(false,'Open the pairing QR code in Tracksy’s Audio studio.');return;}
  while(true){
    let reader;
    try{
      const response=await fetch('/events',{headers,cache:'no-store'});if(response.status===401||response.status===410){sessionStorage.removeItem('tracksyPocketToken');connection(false,'This pairing has ended. Start Pocket Stage again on the desktop.');return;}if(!response.ok||!response.body)throw Error('Connection unavailable');reader=response.body.getReader();const decoder=new TextDecoder();let pending='';
      while(true){const{done,value}=await reader.read();if(done)break;pending+=decoder.decode(value,{stream:true});if(pending.length>600000)throw Error('Invalid stream');let end;while((end=pending.indexOf('\n\n'))!==-1){const event=pending.slice(0,end);pending=pending.slice(end+2);const data=event.split('\n').find(line=>line.startsWith('data: '));if(data){const state=JSON.parse(data.slice(6));if(state.ended){sessionStorage.removeItem('tracksyPocketToken');connection(false,'This pairing has ended. Start Pocket Stage again on the desktop.');return;}update(state);}}}
    }catch{connection(false,'Reconnecting to your desktop…');}
    finally{if(reader)try{await reader.cancel();}catch{}}
    connection(false,'Reconnecting to your desktop…');await new Promise(resolve=>setTimeout(resolve,2000));
  }
}
awake();animate();connect();
