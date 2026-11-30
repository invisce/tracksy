import type { Track } from './model';
const records = [
  ['Notes from the Blue Hour', 'Vesper', 'After the Light', 283, 'FLAC'],
  ['Slow Architecture', 'The Quiet Forms', 'Soft Structures', 246, 'FLAC'],
  ['A Place Between', 'Mira Sol', 'Open Water', 312, 'FLAC'],
  ['Porcelain', 'Studio North', 'Objects in Motion', 228, 'FLAC'],
  ['Everything, Almost', 'Vesper', 'After the Light', 264, 'FLAC'],
  ['Tidal Memory', 'Mira Sol', 'Open Water', 351, 'VORBIS'],
  ['The Shape of Silence', 'The Quiet Forms', 'Soft Structures', 294, 'WAV'],
  ['Parallel Lines', 'Oren Vale', 'Distance Studies', 217, 'FLAC'],
  ['Sunday, 4:17 PM', 'Studio North', 'Objects in Motion', 198, 'MP3'],
  ['Glasshouse', 'Oren Vale', 'Distance Studies', 305, 'FLAC'],
  ['Last Light on the Wall', 'Vesper', 'After the Light', 276, 'FLAC'],
  ['Stay a Little Longer', 'Mira Sol', 'Open Water', 323, 'VORBIS'],
] as const;
export function demoTracks(count = 12): Track[] {
  return Array.from({ length: count }, (_, i) => {
    const [title, artist, album, duration, codec] = records[i % records.length];
    return { id: `preview-${i}`, title: i < 12 ? title : `${title} · ${Math.floor(i / 12) + 1}`, artist, album,
      duration_ms: duration * 1000, codec, sample_rate: i % 12 === 2 ? 96000 : codec === 'VORBIS' ? 44100 : 48000,
      bit_depth: codec === 'FLAC' || codec === 'WAV' ? 24 : 0, bitrate: codec === 'VORBIS' ? 320 : codec === 'MP3' ? 256 : 0,
      file_size: duration * (codec === 'MP3' ? 32000 : codec === 'VORBIS' ? 40000 : 150000), track_gain: -4.2, album_gain: -3.6, track_peak: .97, album_peak: .99,
      artwork_url: null, sleeve: [2, 1, 0, 5, 2, 4, 1, 3, 5, 3, 2, 0][i % 12],
      source: codec === 'VORBIS' ? { type: 'Spotify', data: { uri: '', track_id: `preview-${i}` } } : { type: 'Local', data: { path: '' } },
    };
  });
}
// Preview-only envelopes; native playback uses decoded PCM analysis.
export const demoWave = Array.from({ length: 384 }, (_, i) => {
  const envelope = .15 + Math.abs(Math.sin(i * .027) * Math.cos(i * .041)) * .65;
  return [envelope * (.4 + Math.abs(Math.sin(i * 1.7)) * .6), envelope * (.3 + Math.abs(Math.cos(i * 2.3)) * .6), envelope * (.1 + Math.abs(Math.sin(i * 3.1)) * .4)];
});

