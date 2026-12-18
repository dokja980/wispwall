import { useCallback, useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getSettings, importPaths } from "./api";
import { Sidebar, type PageId } from "./components/Sidebar";
import { Toast, type ToastMessage } from "./components/Toast";
import { AboutPage } from "./pages/AboutPage";
import { CollectionsPage } from "./pages/CollectionsPage";
import { HomePage } from "./pages/HomePage";
import { LibraryPage } from "./pages/LibraryPage";
import { PerformancePage } from "./pages/PerformancePage";
import { PlaylistsPage } from "./pages/PlaylistsPage";
import { SettingsPage } from "./pages/SettingsPage";
import type { AppSettings, ImportReport, Theme } from "./types";

function resolveTheme(theme: Theme | undefined): "dark" | "light" {
  if (theme === "light") return "light";
  if (theme === "system") {
    return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }
  return "dark";
}

export default function App() {
  const [page, setPage] = useState<PageId>("home");
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [dropping, setDropping] = useState(false);
  const [libraryRefresh, setLibraryRefresh] = useState(0);

  const notify = useCallback((text: string, kind: ToastMessage["kind"] = "info") => {
    const id = Date.now() + Math.random();
    setToasts((current) => [...current, { id, text, kind }]);
    setTimeout(() => {
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, 4200);
  }, []);

  useEffect(() => {
    void getSettings()
      .then(setSettings)
      .catch((error) => notify(String(error), "error"));
  }, [notify]);

  useEffect(() => {
    document.documentElement.dataset.theme = resolveTheme(settings?.theme);
  }, [settings?.theme]);

  const handleImport = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      try {
        const report: ImportReport = await importPaths(paths);
        const parts = [`Imported ${report.imported.length}`];
        if (report.duplicates.length) {
          parts.push(
            `${report.duplicates.length} duplicate${report.duplicates.length === 1 ? "" : "s"} skipped`,
          );
        }
        if (report.failed.length) parts.push(`${report.failed.length} failed`);
        notify(parts.join(" · "), report.failed.length ? "warning" : "success");
        if (report.failed.length) {
          for (const failure of report.failed.slice(0, 3)) {
            notify(`${failure.path}: ${failure.reason}`, "error");
          }
        }
        setLibraryRefresh((value) => value + 1);
      } catch (error) {
        notify(String(error), "error");
      }
    },
    [notify],
  );

  // Drag-and-drop wallpapers onto the window.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "over") {
          setDropping(true);
        } else if (event.payload.type === "drop") {
          setDropping(false);
          void handleImport(event.payload.paths);
        } else {
          setDropping(false);
        }
      })
      .then((stop) => {
        unlisten = stop;
      });
    return () => unlisten?.();
  }, [handleImport]);

  return (
    <div className="app">
      <Sidebar page={page} onNavigate={setPage} />
      <main className="content">
        {page === "home" && (
          <HomePage
            settings={settings}
            libraryRefresh={libraryRefresh}
            onNavigate={setPage}
            notify={notify}
            onSettingsChange={setSettings}
          />
        )}
        {page === "library" && (
          <LibraryPage
            libraryImportDir={settings?.defaultImportDir ?? null}
            libraryRefresh={libraryRefresh}
            onImport={handleImport}
            notify={notify}
          />
        )}
        {page === "collections" && (
          <CollectionsPage
            libraryRefresh={libraryRefresh}
            notify={notify}
            onChanged={() => setLibraryRefresh((value) => value + 1)}
          />
        )}
        {page === "playlists" && (
          <PlaylistsPage
            settings={settings}
            onSettingsChange={setSettings}
            libraryRefresh={libraryRefresh}
            notify={notify}
            onChanged={() => setLibraryRefresh((value) => value + 1)}
          />
        )}
        {page === "performance" && <PerformancePage settings={settings} notify={notify} />}
        {page === "settings" &&
          (settings ? (
            <SettingsPage settings={settings} onSettingsChange={setSettings} notify={notify} />
          ) : (
            <div className="page empty-state">Loading settings…</div>
          ))}
        {page === "about" && <AboutPage />}
      </main>
      {dropping && <div className="drop-overlay">Drop wallpapers to import</div>}
      <Toast toasts={toasts} />
    </div>
  );
}
