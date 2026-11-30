export const frequencies = [31,63,125,250,500,1000,2000,4000,8000,16000];
export function radar(x:number,y:number) {
  x=Math.max(-1,Math.min(1,x)); y=Math.max(-1,Math.min(1,y));
  const tilt=[-1,-1,-2,-3,-2,0,1,3,4,5], punch=[6,5,3,1,0,0,0,0,0,0];
  return tilt.map((v,i)=>Number((x*v+y*punch[i]).toPrecision(12)));
}
export function tonePosition(gains:number[]) {
  const tilt=[-1,-1,-2,-3,-2,0,1,3,4,5],punch=[6,5,3,1,0,0,0,0,0,0];
  const a=gains.reduce((n,g,i)=>n+g*tilt[i],0),b=gains.reduce((n,g,i)=>n+g*punch[i],0);
  const x=Math.max(-1,Math.min(1,(71*a+20*b)/4570)),y=Math.max(-1,Math.min(1,(20*a+70*b)/4570));
  return {x,y,custom:radar(x,y).some((g,i)=>Math.abs(g-gains[i])>.11)};
}
// Matches the engine's 48 kHz, Q=1.4 peaking filters; excludes overall headroom/preamp.
export function response(gains:number[],hz:number) {
  const w=2*Math.PI*hz/48000, c=Math.cos(w),s=Math.sin(w),c2=Math.cos(2*w),s2=Math.sin(2*w);
  return gains.reduce((sum,gain,i)=>{
    const a=10**(gain/40), omega=2*Math.PI*frequencies[i]/48000, alpha=Math.sin(omega)/(2*1.4);
    const b=[1+alpha*a,-2*Math.cos(omega),1-alpha*a], d=[1+alpha/a,-2*Math.cos(omega),1-alpha/a];
    const norm=(v:number[]) => (v[0]+v[1]*c+v[2]*c2)**2+(v[1]*s+v[2]*s2)**2;
    return sum+10*Math.log10(norm(b)/norm(d));
  },0);
}
export function responsePath(gains:number[]) {
  return Array.from({length:181},(_,i)=>{
    const hz=31*(16000/31)**(i/180);
    return `${i?'L':'M'}${50+i*5},${100-Math.max(-18,Math.min(18,response(gains,hz)))*5.2}`;
  }).join(' ');
}
