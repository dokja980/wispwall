//! SQLite-backed wallpaper library.
//!
//! Schema migrations are additive and tracked with `PRAGMA user_version`,
//! so future phases can add collections, playlists and monitor mappings
//! without ever destroying user data.

use crate::error::AppError;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const SCHEMA_VERSION: i64 = 2;

/// Every extension Wispwall can import. Static/animated images and videos.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "bmp", "webp", "gif", "mp4", "webm", "mkv",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperKind {
    Static,
    Animated,
    Video,
}

impl WallpaperKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Animated => "animated",
            Self::Video => "video",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "static" => Some(Self::Static),
            "animated" => Some(Self::Animated),
            "video" => Some(Self::Video),
            _ => None,
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "png" | "bmp" | "webp" => Some(Self::Static),
            "gif" => Some(Self::Animated),
            "mp4" | "webm" | "mkv" => Some(Self::Video),
            _ => None,
        }
    }

    /// Whether the image crate can decode this kind (thumbnails/dimensions).
    pub fn is_image(self) -> bool {
        matches!(self, Self::Static | Self::Animated)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wallpaper {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub kind: WallpaperKind,
    pub ext: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub file_size: i64,
    pub thumb_path: Option<String>,
    pub favorite: bool,
    pub added_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewWallpaper {
    pub path: String,
    pub hash: String,
    pub name: String,
    pub kind: WallpaperKind,
    pub ext: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub file_size: i64,
    pub thumb_path: Option<String>,
    pub added_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SortKey {
    Name,
    #[default]
    AddedAt,
    Kind,
    LastUsedAt,
}

impl SortKey {
    /// Whitelisted ORDER BY expression; user input never reaches SQL text.
    fn order_by(self) -> &'static str {
        match self {
            Self::Name => "name COLLATE NOCASE",
            Self::AddedAt => "added_at",
            Self::Kind => "kind",
            Self::LastUsedAt => "COALESCE(last_used_at, 0)",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryQuery {
    pub search: Option<String>,
    pub kind: Option<WallpaperKind>,
    pub favorites_only: bool,
    pub sort: SortKey,
    pub descending: bool,
}

const SELECT_COLUMNS: &str = "id, path, name, kind, ext, width, height, file_size, thumb_path, favorite, added_at, last_used_at";
const SELECT_COLUMNS_QUALIFIED: &str = "w.id, w.path, w.name, w.kind, w.ext, w.width, w.height, w.file_size, w.thumb_path, w.favorite, w.added_at, w.last_used_at";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Wallpaper> {
    let kind: String = row.get(3)?;
    Ok(Wallpaper {
        id: row.get(0)?,
        path: row.get(1)?,
        name: row.get(2)?,
        kind: WallpaperKind::parse(&kind).unwrap_or(WallpaperKind::Static),
        ext: row.get(4)?,
        width: row.get(5)?,
        height: row.get(6)?,
        file_size: row.get(7)?,
        thumb_path: row.get(8)?,
        favorite: row.get::<_, i64>(9)? != 0,
        added_at: row.get(10)?,
        last_used_at: row.get(11)?,
    })
}

/// Open the library database and make sure the schema is current.
pub fn open(path: &Path) -> Result<Connection, AppError> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrate(&conn)?;
    Ok(conn)
}

/// Apply pending schema migrations. Idempotent and additive only.
pub fn migrate(conn: &Connection) -> Result<(), AppError> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version < 1 {
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE IF NOT EXISTS wallpapers (
               id           INTEGER PRIMARY KEY,
               path         TEXT NOT NULL UNIQUE,
               hash         TEXT NOT NULL UNIQUE,
               name         TEXT NOT NULL,
               kind         TEXT NOT NULL,
               ext          TEXT NOT NULL,
               width        INTEGER,
               height       INTEGER,
               file_size    INTEGER NOT NULL,
               thumb_path   TEXT,
               favorite     INTEGER NOT NULL DEFAULT 0,
               added_at     INTEGER NOT NULL,
               last_used_at INTEGER
             );
             CREATE INDEX IF NOT EXISTS idx_wallpapers_kind ON wallpapers(kind);
             CREATE INDEX IF NOT EXISTS idx_wallpapers_added ON wallpapers(added_at);
             PRAGMA user_version = 1;
             COMMIT;",
        )?;
    }
    if version < 2 {
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE IF NOT EXISTS collections (
               id         INTEGER PRIMARY KEY,
               name       TEXT NOT NULL UNIQUE,
               created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS collection_items (
               collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
               wallpaper_id  INTEGER NOT NULL REFERENCES wallpapers(id) ON DELETE CASCADE,
               added_at      INTEGER NOT NULL,
               PRIMARY KEY (collection_id, wallpaper_id)
             );
             CREATE TABLE IF NOT EXISTS playlists (
               id         INTEGER PRIMARY KEY,
               name       TEXT NOT NULL UNIQUE,
               created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS playlist_items (
               playlist_id  INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
               wallpaper_id INTEGER NOT NULL REFERENCES wallpapers(id) ON DELETE CASCADE,
               position     INTEGER NOT NULL,
               PRIMARY KEY (playlist_id, wallpaper_id)
             );
             PRAGMA user_version = 2;
             COMMIT;",
        )?;
    }
    Ok(())
}

/// A named group of wallpapers (a collection) or an ordered playlist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: i64,
    pub name: String,
    pub count: i64,
    pub created_at: i64,
}

pub fn create_collection(conn: &Connection, name: &str, now: i64) -> Result<i64, AppError> {
    conn.execute(
        "INSERT INTO collections (name, created_at) VALUES (?1, ?2)",
        params![name.trim(), now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_collections(conn: &Connection) -> Result<Vec<Group>, AppError> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name, COUNT(ci.wallpaper_id), c.created_at
         FROM collections c LEFT JOIN collection_items ci ON ci.collection_id = c.id
         GROUP BY c.id ORDER BY c.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], group_from_row)?;
    let mut groups = Vec::new();
    for row in rows {
        groups.push(row?);
    }
    Ok(groups)
}

pub fn add_to_collection(
    conn: &Connection,
    collection_id: i64,
    wallpaper_id: i64,
    now: i64,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT OR IGNORE INTO collection_items (collection_id, wallpaper_id, added_at)
         VALUES (?1, ?2, ?3)",
        params![collection_id, wallpaper_id, now],
    )?;
    Ok(())
}

pub fn remove_from_collection(
    conn: &Connection,
    collection_id: i64,
    wallpaper_id: i64,
) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM collection_items WHERE collection_id = ?1 AND wallpaper_id = ?2",
        params![collection_id, wallpaper_id],
    )?;
    Ok(())
}

pub fn delete_collection(conn: &Connection, collection_id: i64) -> Result<(), AppError> {
    conn.execute("DELETE FROM collections WHERE id = ?1", [collection_id])?;
    Ok(())
}

pub fn list_collection_wallpapers(
    conn: &Connection,
    collection_id: i64,
) -> Result<Vec<Wallpaper>, AppError> {
    let sql = format!(
        "SELECT {SELECT_COLUMNS_QUALIFIED} FROM wallpapers w
         JOIN collection_items ci ON ci.wallpaper_id = w.id
         WHERE ci.collection_id = ?1 ORDER BY ci.added_at DESC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([collection_id], from_row)?;
    let mut wallpapers = Vec::new();
    for row in rows {
        wallpapers.push(row?);
    }
    Ok(wallpapers)
}

pub fn create_playlist(conn: &Connection, name: &str, now: i64) -> Result<i64, AppError> {
    conn.execute(
        "INSERT INTO playlists (name, created_at) VALUES (?1, ?2)",
        params![name.trim(), now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_playlists(conn: &Connection) -> Result<Vec<Group>, AppError> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, COUNT(pi.wallpaper_id), p.created_at
         FROM playlists p LEFT JOIN playlist_items pi ON pi.playlist_id = p.id
         GROUP BY p.id ORDER BY p.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], group_from_row)?;
    let mut groups = Vec::new();
    for row in rows {
        groups.push(row?);
    }
    Ok(groups)
}

pub fn add_to_playlist(
    conn: &Connection,
    playlist_id: i64,
    wallpaper_id: i64,
) -> Result<(), AppError> {
    let next: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position), 0) + 1 FROM playlist_items WHERE playlist_id = ?1",
        [playlist_id],
        |row| row.get(0),
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO playlist_items (playlist_id, wallpaper_id, position)
         VALUES (?1, ?2, ?3)",
        params![playlist_id, wallpaper_id, next],
    )?;
    Ok(())
}

pub fn remove_from_playlist(
    conn: &Connection,
    playlist_id: i64,
    wallpaper_id: i64,
) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM playlist_items WHERE playlist_id = ?1 AND wallpaper_id = ?2",
        params![playlist_id, wallpaper_id],
    )?;
    Ok(())
}

pub fn delete_playlist(conn: &Connection, playlist_id: i64) -> Result<(), AppError> {
    conn.execute("DELETE FROM playlists WHERE id = ?1", [playlist_id])?;
    Ok(())
}

/// Playlist contents in rotation order.
pub fn list_playlist_wallpapers(
    conn: &Connection,
    playlist_id: i64,
) -> Result<Vec<Wallpaper>, AppError> {
    let sql = format!(
        "SELECT {SELECT_COLUMNS_QUALIFIED} FROM wallpapers w
         JOIN playlist_items pi ON pi.wallpaper_id = w.id
         WHERE pi.playlist_id = ?1 ORDER BY pi.position ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([playlist_id], from_row)?;
    let mut wallpapers = Vec::new();
    for row in rows {
        wallpapers.push(row?);
    }
    Ok(wallpapers)
}

fn group_from_row(row: &Row<'_>) -> rusqlite::Result<Group> {
    Ok(Group {
        id: row.get(0)?,
        name: row.get(1)?,
        count: row.get(2)?,
        created_at: row.get(3)?,
    })
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<Wallpaper>, AppError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLUMNS} FROM wallpapers WHERE id = ?1"
    ))?;
    Ok(stmt.query_row([id], from_row).optional()?)
}

pub fn find_by_path(conn: &Connection, path: &str) -> Result<Option<Wallpaper>, AppError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLUMNS} FROM wallpapers WHERE path = ?1"
    ))?;
    Ok(stmt.query_row([path], from_row).optional()?)
}

pub fn find_by_hash(conn: &Connection, hash: &str) -> Result<Option<Wallpaper>, AppError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLUMNS} FROM wallpapers WHERE hash = ?1"
    ))?;
    Ok(stmt.query_row([hash], from_row).optional()?)
}

pub fn insert(conn: &Connection, wallpaper: &NewWallpaper) -> Result<i64, AppError> {
    conn.execute(
        "INSERT INTO wallpapers
           (path, hash, name, kind, ext, width, height, file_size, thumb_path, added_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            wallpaper.path,
            wallpaper.hash,
            wallpaper.name,
            wallpaper.kind.as_str(),
            wallpaper.ext,
            wallpaper.width,
            wallpaper.height,
            wallpaper.file_size,
            wallpaper.thumb_path,
            wallpaper.added_at,
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list(conn: &Connection, query: &LibraryQuery) -> Result<Vec<Wallpaper>, AppError> {
    // Optional filters are expressed as "(?n IS NULL OR ...)" so a single
    // prepared statement covers every combination with bound parameters.
    let search = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", escape_like(s)));
    let kind = query.kind.map(|k| k.as_str().to_string());
    let favorites = i64::from(query.favorites_only);

    let sql = format!(
        "SELECT {SELECT_COLUMNS} FROM wallpapers
         WHERE (?1 IS NULL OR name LIKE ?1 ESCAPE '\\' COLLATE NOCASE)
           AND (?2 IS NULL OR kind = ?2)
           AND (?3 = 0 OR favorite = 1)
         ORDER BY {} {}, id ASC",
        query.sort.order_by(),
        if query.descending { "DESC" } else { "ASC" }
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![search, kind, favorites], from_row)?;
    let mut wallpapers = Vec::new();
    for row in rows {
        wallpapers.push(row?);
    }
    Ok(wallpapers)
}

pub fn set_favorite(conn: &Connection, id: i64, favorite: bool) -> Result<(), AppError> {
    conn.execute(
        "UPDATE wallpapers SET favorite = ?1 WHERE id = ?2",
        params![i64::from(favorite), id],
    )?;
    Ok(())
}

pub fn touch_last_used(conn: &Connection, id: i64, at: i64) -> Result<(), AppError> {
    conn.execute(
        "UPDATE wallpapers SET last_used_at = ?1 WHERE id = ?2",
        params![at, id],
    )?;
    Ok(())
}

/// Remove a wallpaper from the library. Returns the thumbnail path (if any)
/// so the caller can delete the cached file. The original file is never touched.
pub fn remove(conn: &Connection, id: i64) -> Result<Option<String>, AppError> {
    let thumb = get(conn, id)?.and_then(|w| w.thumb_path);
    conn.execute("DELETE FROM wallpapers WHERE id = ?1", [id])?;
    Ok(thumb)
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        conn
    }

    fn sample(path: &str, hash: &str, kind: WallpaperKind, added_at: i64) -> NewWallpaper {
        NewWallpaper {
            path: path.to_string(),
            hash: hash.to_string(),
            name: path.rsplit(['/', '\\']).next().unwrap_or(path).to_string(),
            kind,
            ext: "png".to_string(),
            width: Some(1920),
            height: Some(1080),
            file_size: 1024,
            thumb_path: Some(format!("{hash}.jpg")),
            added_at,
        }
    }

    #[test]
    fn migration_is_idempotent() {
        let conn = memory_db();
        migrate(&conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn insert_and_get_round_trip() {
        let conn = memory_db();
        let id = insert(
            &conn,
            &sample("C:/a.png", "hash-a", WallpaperKind::Static, 10),
        )
        .unwrap();
        let stored = get(&conn, id).unwrap().unwrap();
        assert_eq!(stored.path, "C:/a.png");
        assert_eq!(stored.kind, WallpaperKind::Static);
        assert!(!stored.favorite);
        assert_eq!(stored.width, Some(1920));
    }

    #[test]
    fn duplicate_path_and_hash_are_rejected() {
        let conn = memory_db();
        insert(
            &conn,
            &sample("C:/a.png", "hash-a", WallpaperKind::Static, 10),
        )
        .unwrap();
        assert!(insert(
            &conn,
            &sample("C:/a.png", "hash-b", WallpaperKind::Static, 10)
        )
        .is_err());
        assert!(insert(
            &conn,
            &sample("C:/b.png", "hash-a", WallpaperKind::Static, 10)
        )
        .is_err());
    }

    #[test]
    fn list_filters_by_kind_and_favorite() {
        let conn = memory_db();
        let a = insert(
            &conn,
            &sample("C:/a.png", "hash-a", WallpaperKind::Static, 1),
        )
        .unwrap();
        insert(
            &conn,
            &sample("C:/b.mp4", "hash-b", WallpaperKind::Video, 2),
        )
        .unwrap();
        set_favorite(&conn, a, true).unwrap();

        let videos = list(
            &conn,
            &LibraryQuery {
                kind: Some(WallpaperKind::Video),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].kind, WallpaperKind::Video);

        let favorites = list(
            &conn,
            &LibraryQuery {
                favorites_only: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(favorites.len(), 1);
        assert_eq!(favorites[0].id, a);

        let all = list(&conn, &LibraryQuery::default()).unwrap();
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn search_is_case_insensitive_and_escapes_wildcards() {
        let conn = memory_db();
        insert(
            &conn,
            &sample("C:/Sunset.png", "hash-a", WallpaperKind::Static, 1),
        )
        .unwrap();
        insert(
            &conn,
            &sample("C:/rain.png", "hash-b", WallpaperKind::Static, 2),
        )
        .unwrap();

        let found = list(
            &conn,
            &LibraryQuery {
                search: Some("sun".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(found.len(), 1);

        // "%" must be treated literally, not as a wildcard.
        let wildcard = list(
            &conn,
            &LibraryQuery {
                search: Some("%".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(wildcard.is_empty());
    }

    #[test]
    fn list_sorts_by_whitelisted_keys() {
        let conn = memory_db();
        insert(
            &conn,
            &sample("C:/b.png", "hash-b", WallpaperKind::Static, 2),
        )
        .unwrap();
        insert(
            &conn,
            &sample("C:/a.png", "hash-a", WallpaperKind::Static, 1),
        )
        .unwrap();

        let by_added = list(&conn, &LibraryQuery::default()).unwrap();
        assert_eq!(by_added[0].added_at, 1);

        let by_added_desc = list(
            &conn,
            &LibraryQuery {
                descending: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(by_added_desc[0].added_at, 2);

        let by_name = list(
            &conn,
            &LibraryQuery {
                sort: SortKey::Name,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(by_name[0].path, "C:/a.png");
    }

    #[test]
    fn remove_returns_thumbnail_and_deletes_row() {
        let conn = memory_db();
        let id = insert(
            &conn,
            &sample("C:/a.png", "hash-a", WallpaperKind::Static, 1),
        )
        .unwrap();
        let thumb = remove(&conn, id).unwrap();
        assert_eq!(thumb, Some("hash-a.jpg".to_string()));
        assert!(get(&conn, id).unwrap().is_none());
    }

    #[test]
    fn extension_classification() {
        assert_eq!(
            WallpaperKind::from_extension("PNG"),
            Some(WallpaperKind::Static)
        );
        assert_eq!(
            WallpaperKind::from_extension("gif"),
            Some(WallpaperKind::Animated)
        );
        assert_eq!(
            WallpaperKind::from_extension("mp4"),
            Some(WallpaperKind::Video)
        );
        assert_eq!(WallpaperKind::from_extension("exe"), None);
    }

    #[test]
    fn collections_group_wallpapers() {
        let conn = memory_db();
        let wallpaper = insert(
            &conn,
            &sample("C:/a.png", "hash-a", WallpaperKind::Static, 1),
        )
        .unwrap();
        let collection = create_collection(&conn, "Nature", 10).unwrap();

        add_to_collection(&conn, collection, wallpaper, 10).unwrap();
        // Adding the same wallpaper twice is a no-op, not an error.
        add_to_collection(&conn, collection, wallpaper, 11).unwrap();

        let groups = list_collections(&conn).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "Nature");
        assert_eq!(groups[0].count, 1);

        let contents = list_collection_wallpapers(&conn, collection).unwrap();
        assert_eq!(contents.len(), 1);
        assert_eq!(contents[0].id, wallpaper);

        remove_from_collection(&conn, collection, wallpaper).unwrap();
        assert!(list_collection_wallpapers(&conn, collection)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn deleting_a_collection_cascades() {
        let conn = memory_db();
        let wallpaper = insert(
            &conn,
            &sample("C:/a.png", "hash-a", WallpaperKind::Static, 1),
        )
        .unwrap();
        let collection = create_collection(&conn, "Tmp", 10).unwrap();
        add_to_collection(&conn, collection, wallpaper, 10).unwrap();
        delete_collection(&conn, collection).unwrap();
        assert!(list_collections(&conn).unwrap().is_empty());
        // The wallpaper itself survives.
        assert!(get(&conn, wallpaper).unwrap().is_some());
    }

    #[test]
    fn playlists_keep_insertion_order() {
        let conn = memory_db();
        let first = insert(
            &conn,
            &sample("C:/a.png", "hash-a", WallpaperKind::Static, 1),
        )
        .unwrap();
        let second = insert(
            &conn,
            &sample("C:/b.png", "hash-b", WallpaperKind::Static, 2),
        )
        .unwrap();
        let playlist = create_playlist(&conn, "Evening", 10).unwrap();

        add_to_playlist(&conn, playlist, first).unwrap();
        add_to_playlist(&conn, playlist, second).unwrap();

        let contents = list_playlist_wallpapers(&conn, playlist).unwrap();
        assert_eq!(
            contents.iter().map(|w| w.id).collect::<Vec<_>>(),
            vec![first, second]
        );

        let groups = list_playlists(&conn).unwrap();
        assert_eq!(groups[0].count, 2);

        remove_from_playlist(&conn, playlist, first).unwrap();
        assert_eq!(list_playlist_wallpapers(&conn, playlist).unwrap().len(), 1);
    }

    #[test]
    fn removing_a_wallpaper_cleans_up_groups() {
        let conn = memory_db();
        let wallpaper = insert(
            &conn,
            &sample("C:/a.png", "hash-a", WallpaperKind::Static, 1),
        )
        .unwrap();
        let collection = create_collection(&conn, "C", 10).unwrap();
        let playlist = create_playlist(&conn, "P", 10).unwrap();
        add_to_collection(&conn, collection, wallpaper, 10).unwrap();
        add_to_playlist(&conn, playlist, wallpaper).unwrap();

        remove(&conn, wallpaper).unwrap();

        assert!(list_collection_wallpapers(&conn, collection)
            .unwrap()
            .is_empty());
        assert!(list_playlist_wallpapers(&conn, playlist)
            .unwrap()
            .is_empty());
    }
}
