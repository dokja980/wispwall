import { useEffect, useRef, useState } from "react";
import { getThumbnail } from "../api";
import type { Group, Wallpaper } from "../types";

interface WallpaperCardProps {
  wallpaper: Wallpaper;
  onApply: (wallpaper: Wallpaper) => void;
  onFavorite: (wallpaper: Wallpaper) => void;
  onRemove: (wallpaper: Wallpaper) => void;
  onOpenLocation: (wallpaper: Wallpaper) => void;
  collections?: Group[];
  playlists?: Group[];
  onAddToCollection?: (wallpaper: Wallpaper, collectionId: number) => void;
  onAddToPlaylist?: (wallpaper: Wallpaper, playlistId: number) => void;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes;
  let unit = -1;
  do {
    value /= 1024;
    unit += 1;
  } while (value >= 1024 && unit < units.length - 1);
  return `${value.toFixed(value >= 10 ? 0 : 1)} ${units[unit]}`;
}

export function WallpaperCard({
  wallpaper,
  onApply,
  onFavorite,
  onRemove,
  onOpenLocation,
  collections = [],
  playlists = [],
  onAddToCollection,
  onAddToPlaylist,
}: WallpaperCardProps) {
  const cardRef = useRef<HTMLDivElement>(null);
  const [thumb, setThumb] = useState<string | null>(null);
  const [visible, setVisible] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);

  // Only fetch thumbnails for cards that actually come near the viewport,
  // so a library with hundreds of entries stays responsive.
  useEffect(() => {
    const element = cardRef.current;
    if (!element) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setVisible(true);
          observer.disconnect();
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!visible) return;
    let cancelled = false;
    void getThumbnail(wallpaper.id)
      .then((result) => {
        if (!cancelled) setThumb(result);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [visible, wallpaper.id]);

  useEffect(() => {
    if (!menuOpen) return;
    const close = () => setMenuOpen(false);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, [menuOpen]);

  const dimensions =
    wallpaper.width && wallpaper.height
      ? `${wallpaper.width}×${wallpaper.height}`
      : wallpaper.kind === "video"
        ? "Video"
        : "Unknown size";

  return (
    <div className="wallpaper-card" ref={cardRef}>
      <div className="wallpaper-thumb">
        {thumb ? (
          <img src={thumb} alt={wallpaper.name} loading="lazy" />
        ) : (
          <div className={`thumb-placeholder kind-${wallpaper.kind}`}>
            <span>{wallpaper.ext.toUpperCase()}</span>
          </div>
        )}
        <span className={`kind-badge kind-${wallpaper.kind}`}>{wallpaper.kind}</span>
        <button
          type="button"
          className={`favorite-button${wallpaper.favorite ? " active" : ""}`}
          title={wallpaper.favorite ? "Remove from favorites" : "Add to favorites"}
          onClick={() => onFavorite(wallpaper)}
        >
          {wallpaper.favorite ? "★" : "☆"}
        </button>
        <div className="thumb-actions">
          <button type="button" className="primary small" onClick={() => onApply(wallpaper)}>
            Apply
          </button>
          <div className="menu-anchor">
            <button
              type="button"
              className="ghost small"
              aria-label="More actions"
              onClick={(event) => {
                event.stopPropagation();
                setMenuOpen((open) => !open);
              }}
            >
              ⋯
            </button>
            {menuOpen && (
              <div className="context-menu" onClick={(event) => event.stopPropagation()}>
                <button type="button" onClick={() => { onOpenLocation(wallpaper); setMenuOpen(false); }}>
                  Open file location
                </button>
                {collections.length > 0 && onAddToCollection && (
                  <>
                    <div className="context-menu-label">Add to collection</div>
                    {collections.map((collection) => (
                      <button
                        key={`c-${collection.id}`}
                        type="button"
                        onClick={() => { onAddToCollection(wallpaper, collection.id); setMenuOpen(false); }}
                      >
                        {collection.name}
                      </button>
                    ))}
                  </>
                )}
                {playlists.length > 0 && onAddToPlaylist && (
                  <>
                    <div className="context-menu-label">Add to playlist</div>
                    {playlists.map((playlist) => (
                      <button
                        key={`p-${playlist.id}`}
                        type="button"
                        onClick={() => { onAddToPlaylist(wallpaper, playlist.id); setMenuOpen(false); }}
                      >
                        {playlist.name}
                      </button>
                    ))}
                  </>
                )}
                <button type="button" className="danger" onClick={() => { onRemove(wallpaper); setMenuOpen(false); }}>
                  Remove from library
                </button>
              </div>
            )}
          </div>
        </div>
      </div>
      <div className="wallpaper-meta">
        <div className="wallpaper-name" title={wallpaper.path}>
          {wallpaper.name}
        </div>
        <div className="wallpaper-sub">
          {dimensions} · {formatBytes(wallpaper.fileSize)}
        </div>
      </div>
    </div>
  );
}
