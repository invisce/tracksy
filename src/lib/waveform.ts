import type { WaveReady } from './client';

export class WaveCache {
  private entries = new Map<string, WaveReady>();
  get(id: string) {
    const entry = this.entries.get(id);
    if (entry) { this.entries.delete(id); this.entries.set(id, entry); }
    return entry;
  }
  put(entry: WaveReady) {
    this.entries.delete(entry.id);
    this.entries.set(entry.id, entry);
    if (this.entries.size > 32) this.entries.delete(this.entries.keys().next().value!);
  }
}

/** Fixed sample positions let each stroke interpolate without replacing the SVG. */
export function waveSamples(wave: number[][], bins = 384): number[][] {
  return Array.from({ length: bins }, (_, i) => {
    const at = i * Math.max(0, wave.length - 1) / Math.max(1, bins - 1);
    const low = wave[Math.floor(at)], high = wave[Math.ceil(at)];
    return [0, 1, 2].map(band => {
      const a = low?.[band] || 0, b = high?.[band] || 0;
      return Math.max(0, Math.min(1, a + (b - a) * (at % 1)));
    });
  });
}

export const blendWave = (from: number[][], to: number[][], progress: number) => to.map((p, i) => p.map((v, b) => from[i][b] + (v - from[i][b]) * progress));

export function waveSegment(wave:number[][],start:number,end:number,duration:number,bins=140) {
  if(!wave.length || duration<=0 || end<=start)return [];
  const first=Math.max(0,Math.min(wave.length-1,Math.floor(start/duration*wave.length)));
  const last=Math.max(first+1,Math.min(wave.length,Math.ceil(end/duration*wave.length)));
  return waveSamples(wave.slice(first,last),bins);
}
