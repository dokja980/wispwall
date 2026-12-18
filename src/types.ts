export type WallpaperKind = "static" | "animated" | "video";

export interface Wallpaper {
  id: number;
  path: string;
  name: string;
  kind: WallpaperKind;
  ext: string;
  width: number | null;
  height: number | null;
  fileSize: number;
  thumbPath: string | null;
  favorite: boolean;
  addedAt: number;
  lastUsedAt: number | null;
}

export interface ImportFailure {
  path: string;
  reason: string;
}

export interface ImportReport {
  imported: Wallpaper[];
  duplicates: string[];
  failed: ImportFailure[];
}

export type PerformanceMode = "batterySaver" | "balanced" | "performance";
export type Theme = "dark" | "light" | "system";
export type PlaylistMode = "sequential" | "random";

export interface Profile {
  name: string;
  performanceMode: PerformanceMode;
  fps: number;
  pauseDuringFullscreen: boolean;
  smartPerformance: boolean;
  staticFallback: boolean;
}

export interface MonitorAssignment {
  monitorId: string;
  wallpaperId: number | null;
}

export interface Group {
  id: number;
  name: string;
  count: number;
  createdAt: number;
}

export interface AppSettings {
  version: number;
  fps: number;
  performanceMode: PerformanceMode;
  pauseDuringFullscreen: boolean;
  smartPerformance: boolean;
  launchAtStartup: boolean;
  minimizeToTray: boolean;
  theme: Theme;
  selectedWallpaperId: number | null;
  audioEnabled: boolean;
  volume: number;
  staticFallback: boolean;
  defaultImportDir: string | null;
  profiles: Profile[];
  activeProfile: string | null;
  monitorWallpapers: MonitorAssignment[];
  playlistId: number | null;
  playlistIntervalMinutes: number;
  playlistMode: PlaylistMode;
}

export type SortKey = "name" | "addedAt" | "kind" | "lastUsedAt";

export interface HostStatus {
  paused: boolean;
  pauseReason: string | null;
  fullscreen: boolean;
  fallbackActive: boolean;
  fpsCap: number;
  cpuPercent: number;
  memoryMb: number;
  monitorCount: number;
}

export interface LibraryQuery {
  search?: string | null;
  kind?: WallpaperKind | null;
  favoritesOnly?: boolean;
  sort?: SortKey;
  descending?: boolean;
}
