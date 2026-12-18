import { useCallback, useEffect, useState } from "react";
import { applyWallpaper, createCollection, deleteCollection, listCollectionWallpapers, listCollections, openInExplorer, removeFromCollection, setFavorite } from "../api";
import type { ToastMessage } from "../components/Toast";
import { WallpaperCard } from "../components/WallpaperCard";
import type { Group, Wallpaper } from "../types";

interface CollectionsPageProps {
  libraryRefresh: number;
  notify: (text: string, kind?: ToastMessage["kind"]) => void;
  onChanged: () => void;
}

export function CollectionsPage({ libraryRefresh, notify, onChanged }: CollectionsPageProps) {
  const [collections, setCollections] = useState<Group[]>([]);
  const [selected, setSelected] = useState<Group | null>(null);
  const [items, setItems] = useState<Wallpaper[]>([]);
  const [newName, setNewName] = useState("");

  const refreshGroups = useCallback(async () => {
    const groups = await listCollections();
    setCollections(groups);
    setSelected((current) => (current ? groups.find((g) => g.id === current.id) ?? null : null));
  }, []);

  const refreshItems = useCallback(async (collection: Group | null) => {
    setItems(collection ? await listCollectionWallpapers(collection.id) : []);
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
      await createCollection(name);
      setNewName("");
      await refreshGroups();
      onChanged();
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const removeCollection = async () => {
    if (!selected) return;
    if (!window.confirm(`Delete the collection "${selected.name}"? Wallpapers stay in your library.`)) return;
    try {
      await deleteCollection(selected.id);
      setSelected(null);
      await refreshGroups();
      onChanged();
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const removeItem = async (wallpaper: Wallpaper) => {
    if (!selected) return;
    try {
      await removeFromCollection(selected.id, wallpaper.id);
      await refreshItems(selected);
      await refreshGroups();
    } catch (error) {
      notify(String(error), "error");
    }
  };

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>Collections</h1>
          <p className="page-subtitle">Group wallpapers by mood, theme or project.</p>
        </div>
        <div className="header-actions">
          <input
            className="search-input compact"
            placeholder="New collection name…"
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
          {collections.length === 0 && <p className="setting-hint">No collections yet.</p>}
          {collections.map((collection) => (
            <button
              key={collection.id}
              type="button"
              className={`group-row${selected?.id === collection.id ? " active" : ""}`}
              onClick={() => setSelected(collection)}
            >
              <span>{collection.name}</span>
              <span className="group-count">{collection.count}</span>
            </button>
          ))}
        </div>

        <div className="group-content">
          {selected ? (
            <>
              <div className="section-header">
                <h3>{selected.name}</h3>
                <button type="button" className="ghost" onClick={() => void removeCollection()}>
                  Delete collection
                </button>
              </div>
              {items.length === 0 ? (
                <div className="empty-state">
                  <p>Empty. Add wallpapers from My Wallpapers → ⋯ → Add to collection.</p>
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
                      onRemove={(w) => void removeItem(w)}
                      onOpenLocation={(w) => void openInExplorer(w.path).catch((e) => notify(String(e), "error"))}
                    />
                  ))}
                </div>
              )}
            </>
          ) : (
            <div className="empty-state">
              <div className="empty-title">Pick a collection</div>
              <p>Or create one to start grouping wallpapers.</p>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
