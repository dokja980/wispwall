import { useCallback, useEffect, useState } from "react";
import { applyProfile, applyWallpaper, getActiveWallpaper, getThumbnail, listWallpapers, openInExplorer, pauseHost, removeWallpaper, resumeHost, setFavorite, stopHost } from "../api";
import { WallpaperCard } from "../components/WallpaperCard";
import type { ToastMessage } from "../components/Toast";
import type { AppSettings, Wallpaper } from "../types";

interface HomePageProps {
  settings: AppSettings | null;
  libraryRefresh: number;
  onNavigate: (page: "library") => void;
  notify: (text: string, kind?: ToastMessage["kind"]) => void;
  onSettingsChange: (settings: AppSettings) => void;
}

const MODE_LABELS: Record<string, string> = {
  batterySaver: "Battery Saver",
  balanced: "Balanced",
  performance: "Performance",
};

export function HomePage({ settings, libraryRefresh, onNavigate, notify, onSettingsChange }: HomePageProps) {
  const [active, setActive] = useState<Wallpaper | null>(null);
  const [activeThumb, setActiveThumb] = useState<string | null>(null);
  const [recent, setRecent] = useState<Wallpaper[]>([]);
  const [favorites, setFavorites] = useState<Wallpaper[]>([]);

  const refresh = useCallback(async () => {
    const [current, recentItems, favoriteItems] = await Promise.all([
      getActiveWallpaper(),
      listWallpapers({ sort: "lastUsedAt", descending: true }),
      listWallpapers({ favoritesOnly: true, sort: "addedAt", descending: true }),
    ]);
    setActive(current);
    setRecent(recentItems.slice(0, 4));
    setFavorites(favoriteItems.slice(0, 4));
    setActiveThumb(current ? await getThumbnail(current.id) : null);
  }, []);

  useEffect(() => {
    void refresh().catch((error) => notify(String(error), "error"));
  }, [refresh, libraryRefresh, notify]);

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

  const handleHostControl = async (action: "pause" | "resume" | "stop") => {
    try {
      if (action === "pause") await pauseHost();
      else if (action === "resume") await resumeHost();
      else await stopHost();
      notify(
        action === "pause" ? "Live wallpaper paused" : action === "resume" ? "Live wallpaper resumed" : "Live wallpaper stopped",
        "success",
      );
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const handleProfile = async (name: string) => {
    try {
      const updated = await applyProfile(name);
      onSettingsChange(updated);
      notify(`Profile "${name}" applied`, "success");
    } catch (error) {
      notify(String(error), "error");
    }
  };

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>Home</h1>
          <p className="page-subtitle">Your desktop, at a glance.</p>
        </div>
        {settings && (
          <span className={`mode-chip mode-${settings.performanceMode}`}>
            {MODE_LABELS[settings.performanceMode]} mode
          </span>
        )}
      </header>

      {settings && settings.profiles.length > 0 && (
        <div className="profile-row">
          {settings.profiles.map((profile) => (
            <button
              key={profile.name}
              type="button"
              className={`profile-chip${settings.activeProfile === profile.name ? " active" : ""}`}
              title={`${MODE_LABELS[profile.performanceMode]} · ${profile.fps} FPS`}
              onClick={() => void handleProfile(profile.name)}
            >
              {profile.name}
            </button>
          ))}
        </div>
      )}

      <section className="hero card">
        {active ? (
          <>
            <div className="hero-preview">
              {activeThumb ? (
                <img src={activeThumb} alt={active.name} />
              ) : (
                <div className={`thumb-placeholder kind-${active.kind}`}>
                  <span>{active.ext.toUpperCase()}</span>
                </div>
              )}
            </div>
            <div className="hero-body">
              <div className="eyebrow">Currently applied</div>
              <h2>{active.name}</h2>
              <p className="hero-path" title={active.path}>{active.path}</p>
              <div className="hero-actions">
                <button type="button" className="primary" onClick={() => onNavigate("library")}>
                  Browse library
                </button>
                {active.kind !== "static" && (
                  <>
                    <button type="button" className="ghost" onClick={() => void handleHostControl("pause")}>
                      Pause
                    </button>
                    <button type="button" className="ghost" onClick={() => void handleHostControl("resume")}>
                      Resume
                    </button>
                    <button type="button" className="ghost" onClick={() => void handleHostControl("stop")}>
                      Stop
                    </button>
                  </>
                )}
                <button type="button" className="ghost" onClick={() => handleOpenLocation(active)}>
                  Open location
                </button>
              </div>
            </div>
          </>
        ) : (
          <div className="hero-empty">
            <h2>No wallpaper applied yet</h2>
            <p>Import your own wallpapers, then apply one from the library.</p>
            <button type="button" className="primary" onClick={() => onNavigate("library")}>
              My Wallpapers
            </button>
          </div>
        )}
      </section>

      {favorites.length > 0 && (
        <section className="section">
          <div className="section-header">
            <h3>Favorites</h3>
          </div>
          <div className="wallpaper-grid compact">
            {favorites.map((wallpaper) => (
              <WallpaperCard
                key={wallpaper.id}
                wallpaper={wallpaper}
                onApply={handleApply}
                onFavorite={handleFavorite}
                onRemove={handleRemove}
                onOpenLocation={handleOpenLocation}
              />
            ))}
          </div>
        </section>
      )}

      {recent.length > 0 && (
        <section className="section">
          <div className="section-header">
            <h3>Recently used</h3>
          </div>
          <div className="wallpaper-grid compact">
            {recent.map((wallpaper) => (
              <WallpaperCard
                key={wallpaper.id}
                wallpaper={wallpaper}
                onApply={handleApply}
                onFavorite={handleFavorite}
                onRemove={handleRemove}
                onOpenLocation={handleOpenLocation}
              />
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
