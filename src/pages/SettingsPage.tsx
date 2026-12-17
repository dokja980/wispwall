import { useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { saveSettings } from "../api";
import type { ToastMessage } from "../components/Toast";
import type { AppSettings, PerformanceMode, Theme } from "../types";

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
        <div className="setting-row">
          <span className="setting-text">
            <span className="setting-label">Multi-monitor support</span>
            <span className="setting-hint">
              Per-monitor wallpapers and independent FPS arrive in Phase 4. Settings here are stored
              now so nothing is lost.
            </span>
          </span>
          <span className="status-chip">Planned</span>
        </div>
      </section>
    </div>
  );
}
