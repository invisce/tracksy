import {motionDuration} from './motion';
export function finishBoot(resumed: boolean) {
  const boot = document.getElementById('boot');
  if (!boot) return;
  const wave = boot.querySelector('i'), target = document.querySelector('.ribbon-timeline');
  if (resumed || !wave?.animate || !target || motionDuration(400)===0) { boot.remove(); return; }
  const from = wave.getBoundingClientRect(), to = target.getBoundingClientRect();
  if (!from.width || !from.height) { boot.remove(); return; }
  const transform = `translate(${to.x+to.width/2-from.x-from.width/2}px,${to.y+to.height/2-from.y-from.height/2}px) scale(${to.width/from.width},${to.height/from.height})`;
  wave.animate([{transform:'none'},{transform}],{duration:400,easing:'cubic-bezier(.22,1,.36,1)',fill:'forwards'});
  const fade = boot.animate([{opacity:1},{opacity:0}],{duration:400,fill:'forwards'});
  void fade.finished.catch(()=>{}).finally(()=>boot.remove());
}
