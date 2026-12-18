import { useCallback, useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { addToCollection, addToPlaylist, applyWallpaper, listCollections, listPlaylists, listWallpapers, openInExplorer, removeWallpaper, setFavorite } from "../api";
import type { ToastMessage } from "../components/Toast";
import { WallpaperCard } from "../components/WallpaperCard";
import type { Group, SortKey, Wallpaper, WallpaperKind } from "../types";

interface LibraryPageProps {
  libraryImportDir: string | null;
  libraryRefresh: number;
  onImport: (paths: string[]) => Promise<void>;
  notify: (text: string, kind?: ToastMessage["kind"]) => void;
}

const KIND_FILTERS: Array<{ value: WallpaperKind | null; label: string }> = [
  { value: null, label: "All" },
  { value: "static", label: "Static" },
  { value: "animated", label: "Animated" },
  { value: "video", label: "Video" },
];

const SORTS: Array<{ value: SortKey; label: string }> = [
  { value: "addedAt", label: "Date added" },
  { value: "name", label: "Name" },
  { value: "kind", label: "File type" },
  { value: "lastUsedAt", label: "Recently used" },
];

export function LibraryPage({ libraryImportDir, libraryRefresh, onImport, notify }: LibraryPageProps) {
  const [items, setItems] = useState<Wallpaper[]>([]);
  const [loading, setLoading] = useState(true);
  const [search, setSearch] = useState("");
  const [kind, setKind] = useState<WallpaperKind | null>(null);
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [sort, setSort] = useState<SortKey>("addedAt");
  const [descending, setDescending] = useState(true);
  const [collections, setCollections] = useState<Group[]>([]);
  const [playlists, setPlaylists] = useState<Group[]>([]);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const result = await listWallpapers({
        search: search || null,
        kind,
        favoritesOnly,
        sort,
        descending,
      });
      setItems(result);
    } finally {
      setLoading(false);
    }
  }, [search, kind, favoritesOnly, sort, descending]);

  // Debounce typing so every keystroke does not hit the database.
  useEffect(() => {
    const timer = setTimeout(() => {
      void refresh().catch((error) => notify(String(error), "error"));
    }, 150);
    return () => clearTimeout(timer);
  }, [refresh, libraryRefresh, notify]);

  useEffect(() => {
    void listCollections().then(setCollections).catch(() => {});
    void listPlaylists().then(setPlaylists).catch(() => {});
  }, [libraryRefresh]);

  const handleAddToCollection = async (wallpaper: Wallpaper, collectionId: number) => {
    try {
      await addToCollection(collectionId, wallpaper.id);
      notify(`Added "${wallpaper.name}" to the collection`, "success");
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const handleAddToPlaylist = async (wallpaper: Wallpaper, playlistId: number) => {
    try {
      await addToPlaylist(playlistId, wallpaper.id);
      notify(`Added "${wallpaper.name}" to the playlist`, "success");
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const importFiles = async () => {
    const selected = await open({
      multiple: true,
      directory: false,
      defaultPath: libraryImportDir ?? undefined,
      filters: [
        {
          name: "Wallpapers",
          extensions: ["jpg", "jpeg", "png", "bmp", "webp", "gif", "mp4", "webm", "mkv"],
        },
      ],
    });
    const paths = Array.isArray(selected) ? selected : selected ? [selected] : [];
    await onImport(paths);
  };

  const importFolder = async () => {
    const selected = await open({
      multiple: false,
      directory: true,
      defaultPath: libraryImportDir ?? undefined,
    });
    if (typeof selected === "string") await onImport([selected]);
  };

  const handleApply = async (wallpaper: Wallpaper) => {
    try {
      await applyWallpaper(wallpaper.id);
      notify(`Applied "${wallpaper.name}"`, "success");
      await refresh();
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const handleFavorite = async (wallpaper: Wallpaper) => {
    try {
      await setFavorite(wallpaper.id, !wallpaper.favorite);
      await refresh();
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const handleRemove = async (wallpaper: Wallpaper) => {
    if (!window.confirm(`Remove "${wallpaper.name}" from the library?\nThe original file is not deleted.`)) return;
    try {
      await removeWallpaper(wallpaper.id);
      notify(`Removed "${wallpaper.name}"`, "success");
      await refresh();
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const handleOpenLocation = (wallpaper: Wallpaper) => {
    void openInExplorer(wallpaper.path).catch((error) => notify(String(error), "error"));
  };

  const empty = useMemo(() => !loading && items.length === 0, [loading, items]);

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>My Wallpapers</h1>
          <p className="page-subtitle">Import from anywhere on your PC. Originals are never touched.</p>
        </div>
        <div className="header-actions">
          <button type="button" className="ghost" onClick={() => void importFolder()}>
            Import folder
          </button>
          <button type="button" className="primary" onClick={() => void importFiles()}>
            Import wallpapers
          </button>
        </div>
      </header>

      <div className="toolbar">
        <input
          className="search-input"
          type="search"
          placeholder="Search wallpapers…"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
        <div className="segmented">
          {KIND_FILTERS.map((filter) => (
            <button
              key={filter.label}
              type="button"
              className={kind === filter.value ? "active" : ""}
              onClick={() => setKind(filter.value)}
            >
              {filter.label}
            </button>
          ))}
        </div>
        <button
          type="button"
          className={`ghost${favoritesOnly ? " active" : ""}`}
          onClick={() => setFavoritesOnly((value) => !value)}
        >
          ★ Favorites
        </button>
        <select
          className="select"
          value={sort}
          onChange={(event) => setSort(event.target.value as SortKey)}
          aria-label="Sort wallpapers"
        >
          {SORTS.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
        <button
          type="button"
          className="ghost icon"
          title={descending ? "Descending" : "Ascending"}
          onClick={() => setDescending((value) => !value)}
        >
          {descending ? "↓" : "↑"}
        </button>
      </div>

      {loading && items.length === 0 ? (
        <div className="empty-state">Loading library…</div>
      ) : empty ? (
        <div className="empty-state">
          <div className="empty-title">Nothing here yet</div>
          <p>
            {search || kind || favoritesOnly
              ? "No wallpapers match the current filters."
              : "Import images, GIFs or videos to get started."}
          </p>
          <button type="button" className="primary" onClick={() => void importFiles()}>
            Import wallpapers
          </button>
        </div>
      ) : (
        <div className="wallpaper-grid">
          {items.map((wallpaper) => (
            <WallpaperCard
              key={wallpaper.id}
              wallpaper={wallpaper}
              onApply={handleApply}
              onFavorite={handleFavorite}
              onRemove={handleRemove}
              onOpenLocation={handleOpenLocation}
              collections={collections}
              playlists={playlists}
              onAddToCollection={handleAddToCollection}
              onAddToPlaylist={handleAddToPlaylist}
            />
          ))}
        </div>
      )}
    </div>
  );
}
