import { useCallback, useEffect, useState } from "react";
import { applyWallpaper, createPlaylist, deletePlaylist, listPlaylistWallpapers, listPlaylists, openInExplorer, removeFromPlaylist, saveSettings, setFavorite } from "../api";
import type { ToastMessage } from "../components/Toast";
import { WallpaperCard } from "../components/WallpaperCard";
import type { AppSettings, Group, PlaylistMode, Wallpaper } from "../types";

interface PlaylistsPageProps {
  settings: AppSettings | null;
  onSettingsChange: (settings: AppSettings) => void;
  libraryRefresh: number;
  notify: (text: string, kind?: ToastMessage["kind"]) => void;
  onChanged: () => void;
}

const INTERVALS = [
  { value: 30, label: "30 minutes" },
  { value: 60, label: "1 hour" },
  { value: 180, label: "3 hours" },
  { value: 360, label: "6 hours" },
  { value: 720, label: "12 hours" },
  { value: 1440, label: "24 hours" },
];

export function PlaylistsPage({ settings, onSettingsChange, libraryRefresh, notify, onChanged }: PlaylistsPageProps) {
  const [playlists, setPlaylists] = useState<Group[]>([]);
  const [selected, setSelected] = useState<Group | null>(null);
  const [items, setItems] = useState<Wallpaper[]>([]);
  const [newName, setNewName] = useState("");
  const [customInterval, setCustomInterval] = useState("");

  const refreshGroups = useCallback(async () => {
    const groups = await listPlaylists();
    setPlaylists(groups);
    setSelected((current) => (current ? groups.find((g) => g.id === current.id) ?? null : null));
  }, []);

  const refreshItems = useCallback(async (playlist: Group | null) => {
    setItems(playlist ? await listPlaylistWallpapers(playlist.id) : []);
  }, []);

  useEffect(() => {
    void refreshGroups().catch((error) => notify(String(error), "error"));
  }, [refreshGroups, libraryRefresh, notify]);

  useEffect(() => {
    void refreshItems(selected).catch((error) => notify(String(error), "error"));
  }, [selected, refreshItems, notify]);

  const create = async () => {
    const name = newName.trim();
    if (!name) return;
    try {
      await createPlaylist(name);
      setNewName("");
      await refreshGroups();
      onChanged();
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const removePlaylist = async () => {
    if (!selected) return;
    if (!window.confirm(`Delete the playlist "${selected.name}"? Wallpapers stay in your library.`)) return;
    try {
      await deletePlaylist(selected.id);
      setSelected(null);
      await refreshGroups();
      onChanged();
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const updateRotation = async (changes: Partial<Pick<AppSettings, "playlistId" | "playlistIntervalMinutes" | "playlistMode">>) => {
    if (!settings) return;
    try {
      const saved = await saveSettings({ ...settings, ...changes });
      onSettingsChange(saved);
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const rotationActive = settings?.playlistId != null && settings.playlistId === selected?.id;

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>Playlists</h1>
          <p className="page-subtitle">Rotate wallpapers automatically on a schedule.</p>
        </div>
        <div className="header-actions">
          <input
            className="search-input compact"
            placeholder="New playlist name…"
            value={newName}
            onChange={(event) => setNewName(event.target.value)}
            onKeyDown={(event) => event.key === "Enter" && void create()}
          />
          <button type="button" className="primary" disabled={!newName.trim()} onClick={() => void create()}>
            Create
          </button>
        </div>
      </header>

      <div className="split">
        <div className="group-list card">
          {playlists.length === 0 && <p className="setting-hint">No playlists yet.</p>}
          {playlists.map((playlist) => (
            <button
              key={playlist.id}
              type="button"
              className={`group-row${selected?.id === playlist.id ? " active" : ""}`}
              onClick={() => setSelected(playlist)}
            >
              <span>
                {playlist.name}
                {settings?.playlistId === playlist.id ? " ▶" : ""}
              </span>
              <span className="group-count">{playlist.count}</span>
            </button>
          ))}
        </div>

        <div className="group-content">
          {selected ? (
            <>
              <div className="section-header">
                <h3>{selected.name}</h3>
                <button type="button" className="ghost" onClick={() => void removePlaylist()}>
                  Delete playlist
                </button>
              </div>

              <div className="card rotation-card">
                <div className="setting-row">
                  <span className="setting-text">
                    <span className="setting-label">Rotation</span>
                    <span className="setting-hint">Changes wallpapers while Wispwall is running.</span>
                  </span>
                  <button
                    type="button"
                    className={rotationActive ? "ghost active" : "primary"}
                    onClick={() =>
                      void updateRotation({ playlistId: rotationActive ? null : selected.id })
                    }
                  >
                    {rotationActive ? "Stop rotation" : "Start rotation"}
                  </button>
                </div>
                <div className="setting-row">
                  <span className="setting-label">Interval</span>
                  <div className="inline-actions">
                    <select
                      className="select"
                      value={settings?.playlistIntervalMinutes ?? 60}
                      onChange={(event) => void updateRotation({ playlistIntervalMinutes: Number(event.target.value) })}
                    >
                      {INTERVALS.map((option) => (
                        <option key={option.value} value={option.value}>
                          {option.label}
                        </option>
                      ))}
                      <option value={0} disabled>
                        Custom…
                      </option>
                    </select>
                    <input
                      className="search-input compact custom-interval"
                      type="number"
                      min={5}
                      placeholder="Custom min"
                      value={customInterval}
                      onChange={(event) => setCustomInterval(event.target.value)}
                      onBlur={() => {
                        const minutes = Number(customInterval);
                        if (Number.isFinite(minutes) && minutes >= 5) {
                          void updateRotation({ playlistIntervalMinutes: minutes });
                        }
                      }}
                    />
                  </div>
                </div>
                <div className="setting-row">
                  <span className="setting-label">Order</span>
                  <select
                    className="select"
                    value={settings?.playlistMode ?? "sequential"}
                    onChange={(event) => void updateRotation({ playlistMode: event.target.value as PlaylistMode })}
                  >
                    <option value="sequential">Sequential</option>
                    <option value="random">Random (no repeats)</option>
                  </select>
                </div>
              </div>

              {items.length === 0 ? (
                <div className="empty-state">
                  <p>Empty. Add wallpapers from My Wallpapers → ⋯ → Add to playlist.</p>
                </div>
              ) : (
                <div className="wallpaper-grid">
                  {items.map((wallpaper) => (
                    <WallpaperCard
                      key={wallpaper.id}
                      wallpaper={wallpaper}
                      onApply={async (w) => {
                        try {
                          await applyWallpaper(w.id);
                          notify(`Applied "${w.name}"`, "success");
                        } catch (error) {
                          notify(String(error), "error");
                        }
                      }}
                      onFavorite={async (w) => {
                        try {
                          await setFavorite(w.id, !w.favorite);
                          await refreshItems(selected);
                        } catch (error) {
                          notify(String(error), "error");
                        }
                      }}
                      onRemove={async (w) => {
                        try {
                          await removeFromPlaylist(selected.id, w.id);
                          await refreshItems(selected);
                          await refreshGroups();
                        } catch (error) {
                          notify(String(error), "error");
                        }
                      }}
                      onOpenLocation={(w) => void openInExplorer(w.path).catch((e) => notify(String(e), "error"))}
                    />
                  ))}
                </div>
              )}
            </>
          ) : (
            <div className="empty-state">
              <div className="empty-title">Pick a playlist</div>
              <p>Or create one, add wallpapers, and start rotation.</p>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
