export function AboutPage() {
  return (
    <div className="page">
      <header className="page-header">
        <div>
          <h1>About Wispwall</h1>
          <p className="page-subtitle">Beautiful wallpapers. Smarter performance. Zero unnecessary bloat.</p>
        </div>
      </header>

      <section className="card about-card">
        <div className="about-hero">
          <div className="brand-mark large" aria-hidden="true" />
          <div>
            <h2>Wispwall</h2>
            <p className="about-version">Version 0.1.0 · Phase 1 foundation</p>
          </div>
        </div>

        <p>
          A lightweight, modern wallpaper engine alternative for Windows 10 and 11. Wispwall
          manages your own wallpaper collection, applies static wallpapers through the native
          Windows mechanism, and is being built up to animated and video wallpapers with smart
          performance management.
        </p>

        <h3>Principles</h3>
        <ul>
          <li>Maximum functionality, minimum resource consumption.</li>
          <li>Your files are yours: originals are never moved or modified.</li>
          <li>Local only: no telemetry, no accounts, no network calls.</li>
          <li>Honest status: features are labeled implemented only when they work.</li>
        </ul>

        <h3>Built with</h3>
        <p className="about-stack">
          Rust · Tauri 2 · React · TypeScript · SQLite · Win32 APIs
        </p>

        <h3>Repository</h3>
        <p>
          <a href="https://github.com/dokja980/wispwall" target="_blank" rel="noreferrer">
            github.com/dokja980/wispwall
          </a>
        </p>
      </section>
    </div>
  );
}
