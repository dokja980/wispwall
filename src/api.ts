import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  Group,
  HostStatus,
  ImportReport,
  LibraryQuery,
  Profile,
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

// Collections

export const createCollection = (name: string) => invoke<number>("create_collection", { name });

export const listCollections = () => invoke<Group[]>("list_collections");

export const addToCollection = (collectionId: number, wallpaperId: number) =>
  invoke<void>("add_to_collection", { collectionId, wallpaperId });

export const removeFromCollection = (collectionId: number, wallpaperId: number) =>
  invoke<void>("remove_from_collection", { collectionId, wallpaperId });

export const deleteCollection = (collectionId: number) =>
  invoke<void>("delete_collection", { collectionId });

export const listCollectionWallpapers = (collectionId: number) =>
  invoke<Wallpaper[]>("list_collection_wallpapers", { collectionId });

// Playlists

export const createPlaylist = (name: string) => invoke<number>("create_playlist", { name });

export const listPlaylists = () => invoke<Group[]>("list_playlists");

export const addToPlaylist = (playlistId: number, wallpaperId: number) =>
  invoke<void>("add_to_playlist", { playlistId, wallpaperId });

export const removeFromPlaylist = (playlistId: number, wallpaperId: number) =>
  invoke<void>("remove_from_playlist", { playlistId, wallpaperId });

export const deletePlaylist = (playlistId: number) => invoke<void>("delete_playlist", { playlistId });

export const listPlaylistWallpapers = (playlistId: number) =>
  invoke<Wallpaper[]>("list_playlist_wallpapers", { playlistId });

// Profiles

export const listProfiles = () => invoke<Profile[]>("list_profiles");

export const applyProfile = (name: string) => invoke<AppSettings>("apply_profile", { name });

export const saveProfile = (name: string) => invoke<AppSettings>("save_profile", { name });

// Monitors

export const listMonitors = () => invoke<string[]>("list_monitors");

export const setMonitorWallpaper = (monitorId: string, wallpaperId: number | null) =>
  invoke<AppSettings>("set_monitor_wallpaper", { monitorId, wallpaperId });

export const applyMonitorWallpapers = () => invoke<void>("apply_monitor_wallpapers");
