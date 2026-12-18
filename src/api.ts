import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  HostStatus,
  ImportReport,
  LibraryQuery,
  Wallpaper,
} from "./types";

export const getSettings = () => invoke<AppSettings>("get_settings");

export const saveSettings = (settings: AppSettings) =>
  invoke<AppSettings>("save_settings", { settings });

export const importPaths = (paths: string[]) =>
  invoke<ImportReport>("import_paths", { paths });

export const listWallpapers = (query: LibraryQuery) =>
  invoke<Wallpaper[]>("list_wallpapers", { query });

export const getThumbnail = (id: number) =>
  invoke<string | null>("get_thumbnail", { id });

export const setFavorite = (id: number, favorite: boolean) =>
  invoke<void>("set_favorite", { id, favorite });

export const removeWallpaper = (id: number) =>
  invoke<void>("remove_wallpaper", { id });

export const applyWallpaper = (id: number) =>
  invoke<void>("apply_wallpaper", { id });

export const getActiveWallpaper = () =>
  invoke<Wallpaper | null>("get_active_wallpaper");

export const openInExplorer = (path: string) =>
  invoke<void>("open_in_explorer", { path });

export const stopHost = () => invoke<void>("stop_host");

export const pauseHost = () => invoke<void>("pause_host");

export const resumeHost = () => invoke<void>("resume_host");

export const getHostStatus = () => invoke<HostStatus | null>("get_host_status");
