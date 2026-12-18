import { useCallback, useEffect, useState } from "react";
import { getHostStatus, pauseHost, resumeHost, stopHost } from "../api";
import type { ToastMessage } from "../components/Toast";
import type { AppSettings, HostStatus } from "../types";

interface PerformancePageProps {
  settings: AppSettings | null;
  notify: (text: string, kind?: ToastMessage["kind"]) => void;
}

const MODE_LABELS: Record<string, string> = {
  batterySaver: "Battery Saver",
  balanced: "Balanced",
  performance: "Performance",
};

const REASON_LABELS: Record<string, string> = {
  fullscreen: "Fullscreen app",
  lowPower: "Low power / battery",
  manual: "Paused manually",
};

function Stat({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <div className="stat-card">
      <div className="stat-label">{label}</div>
      <div className="stat-value">{value}</div>
      {hint && <div className="stat-hint">{hint}</div>}
    </div>
  );
}

export function PerformancePage({ settings, notify }: PerformancePageProps) {
  const [status, setStatus] = useState<HostStatus | null>(null);
  const [checked, setChecked] = useState(false);
  const [hostError, setHostError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setStatus(await getHostStatus());
      setHostError(null);
    } catch (error) {
      setStatus(null);
      setHostError(String(error));
    } finally {
      setChecked(true);
    }
  }, []);

  // Poll the host once every two seconds; it reports its own state.
  useEffect(() => {
    void refresh();
    const timer = setInterval(() => void refresh(), 2000);
    return () => clearInterval(timer);
  }, [refresh]);

  const control = async (action: "pause" | "resume" | "stop") => {
    try {
      if (action === "pause") await pauseHost();
      else if (action === "resume") await resumeHost();
      else await stopHost();
      await refresh();
    } catch (error) {
      notify(String(error), "error");
    }
  };

  const mode = settings?.performanceMode ?? "balanced";
  const running = status !== null;

  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>Performance</h1>
          <p className="page-subtitle">
            What Wispwall measures and how it backs off when you need your machine.
          </p>
        </div>
        <span className={`mode-chip mode-${mode}`}>{MODE_LABELS[mode]} mode</span>
      </header>

      {hostError ? (
        <div className="empty-state">
          <div className="empty-title">The live wallpaper stopped</div>
          <p>{hostError}</p>
        </div>
      ) : !running && checked ? (
        <div className="empty-state">
          <div className="empty-title">No live wallpaper is running</div>
          <p>Apply a GIF or video from My Wallpapers to see live performance data.</p>
        </div>
      ) : (
        <>
          <div className="stat-grid">
            <Stat
              label="Playback"
              value={status ? (status.paused ? "Paused" : "Playing") : "…"}
              hint={status?.pauseReason ? REASON_LABELS[status.pauseReason] ?? status.pauseReason : undefined}
            />
            <Stat label="FPS cap" value={status ? `${status.fpsCap}` : "…"} hint="Configured limit" />
            <Stat
              label="Fullscreen app"
              value={status ? (status.fullscreen ? "Detected" : "None") : "…"}
              hint="Pauses playback when detected"
            />
            <Stat
              label="Static fallback"
              value={status ? (status.fallbackActive ? "Active" : "Off") : "…"}
              hint="Still frame in saver modes"
            />
            <Stat
              label="Wispwall CPU"
              value={status ? `${status.cpuPercent.toFixed(1)}%` : "…"}
              hint="Host process only"
            />
            <Stat
              label="Wispwall memory"
              value={status ? `${status.memoryMb.toFixed(0)} MB` : "…"}
              hint="Working set of the host"
            />
            <Stat
              label="Monitors"
              value={status ? `${status.monitorCount}` : "…"}
              hint="Connected displays"
            />
          </div>

          <div className="card">
            <h3>Playback controls</h3>
            <div className="header-actions">
              <button type="button" className="ghost" disabled={!running} onClick={() => void control("pause")}>
                Pause
              </button>
              <button type="button" className="ghost" disabled={!running} onClick={() => void control("resume")}>
                Resume
              </button>
              <button type="button" className="ghost" disabled={!running} onClick={() => void control("stop")}>
                Stop
              </button>
            </div>
            <p className="setting-hint">
              Numbers come from the wallpaper host process itself. Change the performance mode and FPS
              in Settings. Host log: %APPDATA%\com.wispwall.app\logs\host.log
            </p>
          </div>
        </>
      )}
    </div>
  );
}
