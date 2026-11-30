export interface HistoryTrack {id:string;title:string;artist:string;plays:number;listened_ms:number;last_played_at:number;repeats?:number}
export interface ArtistCursor {first_at:number;id:string}
export interface ArtistDiscovery {id:string;title:string;album:string;first_at:number;plays:number;listened_ms:number}
export interface ArtistHistory {artist:string;track_count:number;plays:number;listened_ms:number;tracks:ArtistDiscovery[];next:ArtistCursor|null}
export interface HistorySummary {
  learned_preferences?:{id:string;title:string;artist:string;score:number;examples:number;listens?:number;skips?:number}[];
  listened_ms:number;play_count:number;early_skips:number;started_at:number|null;
  top_tracks:HistoryTrack[]; top_artists:{artist:string;plays:number;listened_ms:number}[];
  hours:{hour:number;listened_ms:number;plays:number;top_artist:string|null}[];
  instant_skips:HistoryTrack[];obsessions:HistoryTrack[];ghost_favorites:HistoryTrack[];
  sessions:{id:string;started_at:number;ended_at:number;listened_ms:number;plays:number;track_count:number;restorable:boolean}[];
}
