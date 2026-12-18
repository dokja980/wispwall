export type PageId = "home" | "library" | "collections" | "playlists" | "performance" | "settings" | "about";

interface SidebarProps {
  page: PageId;
  onNavigate: (page: PageId) => void;
}

const ITEMS: Array<{ id: PageId; label: string; icon: string }> = [
  { id: "home", label: "Home", icon: "M3 10.5 12 3l9 7.5V21h-6v-6h-6v6H3z" },
  { id: "library", label: "My Wallpapers", icon: "M3 5h8v6H3zm10 0h8v6h-8zM3 13h8v6H3zm10 0h8v6h-8z" },
  {
    id: "collections",
    label: "Collections",
    icon: "M4 4h6v6H4zm10 0h6v6h-6zM4 14h6v6H4zm10 3a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
  },
  {
    id: "playlists",
    label: "Playlists",
    icon: "M4 5h16v2H4zm0 6h16v2H4zm0 6h10v2H4zm14-1 5 3-5 3z",
  },
  {
    id: "performance",
    label: "Performance",
    icon: "M12 3a9 9 0 0 0-9 9h4.5a4.5 4.5 0 1 1 9 0H21a9 9 0 0 0-9-9zm0 6a3 3 0 0 0-3 3c0 1 .5 1.9 1.2 2.5l6.6-6.6A3 3 0 0 0 12 9z",
  },
  {
    id: "settings",
    label: "Settings",
    icon: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm9 4-2.1-.6a7 7 0 0 0-.6-1.5l1.1-1.9-2.5-2.5-1.9 1.1a7 7 0 0 0-1.5-.6L11 3H8l-.6 2.1a7 7 0 0 0-1.5.6L4 4.6 1.6 7.1l1.1 1.9a7 7 0 0 0-.6 1.5L0 11v3l2.1.6a7 7 0 0 0 .6 1.5l-1.1 1.9 2.5 2.5 1.9-1.1a7 7 0 0 0 1.5.6L8 22h3l.6-2.1a7 7 0 0 0 1.5-.6l1.9 1.1 2.5-2.5-1.1-1.9a7 7 0 0 0 .6-1.5L21 14z",
  },
  {
    id: "about",
    label: "About",
    icon: "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm1 15h-2v-6h2zm0-8h-2V7h2z",
  },
];

export function Sidebar({ page, onNavigate }: SidebarProps) {
  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark" aria-hidden="true" />
        <div>
          <div className="brand-name">Wispwall</div>
          <div className="brand-tagline">Beautiful. Light. Yours.</div>
        </div>
      </div>

      <nav className="nav">
        {ITEMS.map((item) => (
          <button
            key={item.id}
            type="button"
            className={`nav-item${page === item.id ? " active" : ""}`}
            onClick={() => onNavigate(item.id)}
          >
            <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
              <path d={item.icon} fill="currentColor" />
            </svg>
            {item.label}
          </button>
        ))}
      </nav>

      <div className="sidebar-footer">
        <span className="version-chip">v0.5.0</span>
      </div>
    </aside>
  );
}
