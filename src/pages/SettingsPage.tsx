import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { applyMonitorWallpapers, getSettings, listMonitors, listWallpapers, saveSettings, setMonitorWallpaper } from "../api";
import type { ToastMessage } from "../components/Toast";
import type { AppSettings, PerformanceMode, Theme, Wallpaper } from "../types";

interface SettingsPageProps {
  settings: AppSettings;
  onSettingsChange: (settings: AppSettings) => void;
  notify: (text: string, kind?: ToastMessage["kind"]) => void;
}

const PERFORMANCE_MODES: Array<{ value: PerformanceMode; label: string; description: string }> = [
  {
    value: "batterySaver",
    label: "Battery Saver",
    description: "Pause live wallpapers when possible, prefer a static frame, minimal background work.",
  },
  {
    value: "balanced",
    label: "Balanced",
    description: "Normal playback that pauses during fullscreen apps and adapts to system load.",
  },
  {
    value: "performance",
    label: "Performance",
    description: "Smooth playback at your chosen FPS unless you enable fullscreen pausing.",
  },
];

function Toggle({
  checked,
  onChange,
  label,
  hint,
}: {
  checked: boolean;
  onChange: (value: boolean) => void;
  label: string;
  hint?: string;
}) {
  return (
    <label className="setting-row">
      <span className="setting-text">
        <span className="setting-label">{label}</span>
        {hint && <span className="setting-hint">{hint}</span>}
      </span>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        className={`switch${checked ? " on" : ""}`}
        onClick={() => onChange(!checked)}
      >
        <span className="switch-knob" />
      </button>
    </label>
  );
}

export function SettingsPage({ settings, onSettingsChange, notify }: SettingsPageProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [profileName, setProfileName] = useState("");

  const dirty = useMemo(() => JSON.stringify(draft) !== JSON.stringify(settings), [draft, settings]);

  const update = <K extends keyof AppSettings>(key: K, value: AppSettings[K]) =>
    setDraft((current) => ({ ...current, [key]: value }));

  const save = async () => {
    setSaving(true);
    try {
      const persisted = await saveSettings(draft);
      onSettingsChange(persisted);
      notify("Settings saved", "success");
    } catch (error) {
      notify(String(error), "error");
    } finally {
      setSaving(false);
    }
  };

  const pickImportDir = async () => {
    const selected = await open({ multiple: false, directory: true });
    if (typeof selected === "string") update("defaultImportDir", selected);
  };

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>Settings</h1>
          <p className="page-subtitle">Everything persists between restarts.</p>
        </div>
        <div className="header-actions">
          <button type="button" className="ghost" disabled={!dirty} onClick={() => setDraft(settings)}>
            Reset
          </button>
          <button type="button" className="primary" disabled={!dirty || saving} onClick={() => void save()}>
            {saving ? "Saving…" : "Save changes"}
          </button>
        </div>
      </header>

      <section className="settings-group card">
        <h3>General</h3>
        <Toggle
          label="Start with Windows"
          hint="Launch Wispwall when you sign in (wired up in a later phase)."
          checked={draft.launchAtStartup}
          onChange={(value) => update("launchAtStartup", value)}
        />
        <Toggle
          label="Minimize to system tray"
          hint="Keep running when the window is closed (tray arrives in a later phase)."
          checked={draft.minimizeToTray}
          onChange={(value) => update("minimizeToTray", value)}
        />
        <div className="setting-row">
          <span className="setting-text">
            <span className="setting-label">Default wallpaper directory</span>
            <span className="setting-hint">{draft.defaultImportDir ?? "Not set"}</span>
          </span>
          <div className="inline-actions">
            <button type="button" className="ghost" onClick={() => void pickImportDir()}>
              Choose…
            </button>
            {draft.defaultImportDir && (
              <button type="button" className="ghost" onClick={() => update("defaultImportDir", null)}>
                Clear
              </button>
            )}
          </div>
        </div>
      </section>

      <section className="settings-group card">
        <h3>Appearance</h3>
        <div className="setting-row">
          <span className="setting-text">
            <span className="setting-label">Theme</span>
            <span className="setting-hint">Dark is the default; light and system-follow are available.</span>
          </span>
          <select
            className="select"
            value={draft.theme}
            onChange={(event) => update("theme", event.target.value as Theme)}
          >
            <option value="dark">Dark</option>
            <option value="light">Light</option>
            <option value="system">Follow system</option>
          </select>
        </div>
      </section>

      <section className="settings-group card">
        <h3>Performance</h3>
        <div className="mode-options">
          {PERFORMANCE_MODES.map((mode) => (
            <button
              key={mode.value}
              type="button"
              className={`mode-option${draft.performanceMode === mode.value ? " selected" : ""}`}
              onClick={() => update("performanceMode", mode.value)}
            >
              <span className="mode-title">{mode.label}</span>
              <span className="mode-description">{mode.description}</span>
            </button>
          ))}
        </div>
        <div className="setting-row">
          <span className="setting-text">
            <span className="setting-label">Profiles</span>
            <span className="setting-hint">
              Load a preset into these settings, or save the current values as one.
            </span>
          </span>
          <div className="profile-row">
            {draft.profiles.map((profile) => (
              <button
                key={profile.name}
                type="button"
                className={`profile-chip${draft.activeProfile === profile.name ? " active" : ""}`}
                onClick={() => {
                  setDraft((current) => ({
                    ...current,
                    activeProfile: profile.name,
                    performanceMode: profile.performanceMode,
                    fps: profile.fps,
                    pauseDuringFullscreen: profile.pauseDuringFullscreen,
                    smartPerformance: profile.smartPerformance,
                    staticFallback: profile.staticFallback,
                  }));
                }}
              >
                {profile.name}
              </button>
            ))}
          </div>
        </div>
        <div className="setting-row">
          <span className="setting-text">
            <span className="setting-label">Save current values as a profile</span>
          </span>
          <div className="inline-actions">
            <input
              className="search-input compact"
              placeholder="Profile name…"
              value={profileName}
              onChange={(event) => setProfileName(event.target.value)}
            />
            <button
              type="button"
              className="ghost"
              disabled={!profileName.trim()}
              onClick={() => {
                const name = profileName.trim();
                setDraft((current) => {
                  const profile = {
                    name,
                    performanceMode: current.performanceMode,
                    fps: current.fps,
                    pauseDuringFullscreen: current.pauseDuringFullscreen,
                    smartPerformance: current.smartPerformance,
                    staticFallback: current.staticFallback,
                  };
                  const profiles = [
                    ...current.profiles.filter((p) => p.name.toLowerCase() !== name.toLowerCase()),
                    profile,
                  ].sort((a, b) => a.name.localeCompare(b.name));
                  return { ...current, profiles, activeProfile: name };
                });
                setProfileName("");
              }}
            >
              Save profile
            </button>
          </div>
        </div>
        <div className="setting-row">
          <span className="setting-text">
            <span className="setting-label">Live wallpaper FPS</span>
            <span className="setting-hint">Applies to animated and video wallpapers.</span>
          </span>
          <select
            className="select"
            value={draft.fps}
            onChange={(event) => update("fps", Number(event.target.value))}
          >
            {[15, 24, 30, 60].map((fps) => (
              <option key={fps} value={fps}>
                {fps} FPS
              </option>
            ))}
          </select>
        </div>
        <Toggle
          label="Pause during fullscreen apps"
          hint="Stop playback while games or fullscreen apps are running."
          checked={draft.pauseDuringFullscreen}
          onChange={(value) => update("pauseDuringFullscreen", value)}
        />
        <Toggle
          label="Smart performance"
          hint="Reduce FPS automatically when the system is under heavy load."
          checked={draft.smartPerformance}
          onChange={(value) => update("smartPerformance", value)}
        />
      </section>

      <section className="settings-group card">
        <h3>Wallpaper</h3>
        <Toggle
          label="Audio for video wallpapers"
          checked={draft.audioEnabled}
          onChange={(value) => update("audioEnabled", value)}
        />
        <div className="setting-row">
          <span className="setting-text">
            <span className="setting-label">Volume</span>
          </span>
          <input
            type="range"
            min={0}
            max={100}
            value={draft.volume}
            disabled={!draft.audioEnabled}
            onChange={(event) => update("volume", Number(event.target.value))}
          />
        </div>
        <Toggle
          label="Automatic static fallback"
          hint="Show a cached still frame instead of live playback in saver modes."
          checked={draft.staticFallback}
          onChange={(value) => update("staticFallback", value)}
        />
      </section>

      <section className="settings-group card">
        <h3>Display</h3>
        <MonitorSettings notify={notify} />
      </section>
    </div>
  );
}

/// Per-monitor wallpaper assignment (Phase 4).
function MonitorSettings({ notify }: { notify: (text: string, kind?: ToastMessage["kind"]) => void }) {
  const [monitors, setMonitors] = useState<string[]>([]);
  const [wallpapers, setWallpapers] = useState<Wallpaper[]>([]);
  const [assignments, setAssignments] = useState<Record<string, number | null>>({});
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    void (async () => {
      try {
        const [monitorIds, items, current] = await Promise.all([
          listMonitors(),
          listWallpapers({}),
          getSettings(),
        ]);
        setMonitors(monitorIds);
        setWallpapers(items);
        const map: Record<string, number | null> = {};
        for (const id of monitorIds) {
          map[id] = current.monitorWallpapers.find((entry) => entry.monitorId === id)?.wallpaperId ?? null;
        }
        setAssignments(map);
      } catch (error) {
        notify(String(error), "error");
      } finally {
        setLoading(false);
      }
    })();
  }, [notify]);

  const assign = async (monitorId: string, value: string) => {
    const wallpaperId = value ? Number(value) : null;
    setAssignments((current) => ({ ...current, [monitorId]: wallpaperId }));
    try {
      await setMonitorWallpaper(monitorId, wallpaperId);
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const applyAll = async () => {
    try {
      await applyMonitorWallpapers();
      notify("Monitor wallpapers applied", "success");
    } catch (error) {
      notify(String(error), "error");
    }
  };

  if (loading) return <p className="setting-hint">Detecting displays…</p>;
  return (
    <>
      {monitors.length === 0 && <p className="setting-hint">No monitors detected.</p>}
      {monitors.map((monitorId, index) => (
        <div className="setting-row" key={monitorId}>
          <span className="setting-text">
            <span className="setting-label">Display {index + 1}</span>
            <span className="setting-hint monitor-path">{monitorId}</span>
          </span>
          <select
            className="select"
            value={assignments[monitorId] ?? ""}
            onChange={(event) => void assign(monitorId, event.target.value)}
          >
            <option value="">Same as everywhere</option>
            {wallpapers.map((wallpaper) => (
              <option key={wallpaper.id} value={wallpaper.id}>
                {wallpaper.name}
              </option>
            ))}
          </select>
        </div>
      ))}
      <div className="setting-row">
        <span className="setting-text">
          <span className="setting-label">Apply monitor wallpapers</span>
          <span className="setting-hint">
            Static images can differ per monitor; a live wallpaper covers all monitors.
          </span>
        </span>
        <button type="button" className="primary" onClick={() => void applyAll()}>
          Apply
        </button>
      </div>
    </>
  );
}
