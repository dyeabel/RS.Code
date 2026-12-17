//! base/parts/storage/node/storage.ts: `SQLiteStorageDatabase` with the `Storage` cache in front of it, the
//! `state.vscdb` files of the global and workspace storage scopes. The cache is the source of truth and rebuilds a
//! database that broke at runtime; changes reach the file from a writer thread in batches of 100 ms (storage.ts
//! `flushDelay`), so the UI thread never waits on the disk. Reads of the file wait for the writes before them.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rusqlite::types::{ToSql, ValueRef};
use rusqlite::{Connection, params};

pub mod profiles;
pub mod state;

/// storage.ts `DEFAULT_FLUSH_DELAY`: how long the writer gathers changes before it writes them together.
const FLUSH_DELAY: Duration = Duration::from_millis(100);

pub struct Storage {
    items: BTreeMap<String, String>,
    /// `None` once dropped. The writer thread shares it.
    connection: Option<Arc<Mutex<Connection>>>,
    /// The thread that writes the changes; `None` for a storage in memory.
    writer: Option<Writer>,
    /// The database file; `None` for a storage that lives in memory by request.
    path: Option<PathBuf>,
    /// The file could not be opened or created and the data lives in memory until close.
    in_memory_fallback: bool,
    /// An SQLite call failed, so the file is rebuilt from `items` on close. The writer thread sets it too.
    erroneous: Arc<AtomicBool>,
}

/// The senders of every storage's writer, for `flush_all`.
static WRITERS: Mutex<Vec<(u64, mpsc::Sender<Write>)>> = Mutex::new(Vec::new());
/// The id of the next writer in `WRITERS`.
static NEXT_WRITER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Waits until every open storage has written its changes: the app exits without dropping its storages, so it
/// calls this once it has stored its state (storage.ts `close` flushes the same way).
pub fn flush_all() {
    let mut writers = WRITERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut answers = Vec::new();
    // A writer that ended cannot answer: its sender goes.
    writers.retain(|(_, writer)| {
        let (sender, receiver) = mpsc::channel();
        let sent = writer.send(Write::Flush(sender)).is_ok();
        if sent {
            answers.push(receiver);
        }
        sent
    });
    drop(writers);
    for answer in answers {
        let _ = answer.recv_timeout(Duration::from_secs(5));
    }
}

/// A change for the writer thread, or a request to answer once the changes before it are written.
enum Write {
    Set(String, String),
    Delete(String),
    Flush(mpsc::Sender<()>),
}

struct Writer {
    /// Its entry in `WRITERS`, which holds a sender too.
    id: u64,
    sender: mpsc::Sender<Write>,
    thread: JoinHandle<()>,
}

impl Storage {
    /// Opens or creates the database at `path`. A corrupt file is replaced by its `.backup`, else by an empty
    /// database; a path that cannot be written falls back to memory.
    pub fn open(path: &Path) -> Storage {
        let (connection, in_memory_fallback) = connect(path);
        let connection = Arc::new(Mutex::new(connection));
        let mut storage = Storage { items: BTreeMap::new(), connection: Some(connection.clone()), writer: None, path: Some(path.to_owned()), in_memory_fallback, erroneous: Arc::default() };
        storage.items = storage.stored_items();
        let (sender, receiver) = mpsc::channel();
        let (erroneous, name) = (storage.erroneous.clone(), storage.name());
        let thread = std::thread::Builder::new().name("storage writer".into()).spawn(move || write_changes(&connection, &receiver, &erroneous, &name)).expect("a thread starts");
        let id = NEXT_WRITER.fetch_add(1, Ordering::Relaxed);
        WRITERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((id, sender.clone()));
        storage.writer = Some(Writer { id, sender, thread });
        storage
    }

    pub fn in_memory() -> Storage {
        Storage { items: BTreeMap::new(), connection: None, writer: None, path: None, in_memory_fallback: false, erroneous: Arc::default() }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.items.get(key).map(String::as_str)
    }

    pub fn items(&self) -> impl Iterator<Item = (&str, &String)> {
        self.items.iter().map(|(key, value)| (key.as_str(), value))
    }

    /// The items whose keys start with `prefix`, in key order, without walking the others.
    pub fn items_with_prefix<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a String)> {
        self.items.range::<str, _>((std::ops::Bound::Included(prefix), std::ops::Bound::Unbounded)).take_while(move |(key, _)| key.starts_with(prefix)).map(|(key, value)| (key.as_str(), value))
    }

    pub fn set(&mut self, key: &str, value: String) {
        if self.items.get(key) == Some(&value) {
            return;
        }
        if let Some(writer) = &self.writer {
            let _ = writer.sender.send(Write::Set(key.to_owned(), value.clone()));
        }
        self.items.insert(key.to_owned(), value);
    }

    pub fn delete(&mut self, key: &str) {
        if self.items.remove(key).is_none() {
            return;
        }
        if let Some(writer) = &self.writer {
            let _ = writer.sender.send(Write::Delete(key.to_owned()));
        }
    }

    /// Waits until the writer has written every change made so far.
    pub fn flush(&self) {
        let Some(writer) = &self.writer else { return };
        let (sender, receiver) = mpsc::channel();
        if writer.sender.send(Write::Flush(sender)).is_ok() {
            let _ = receiver.recv();
        }
    }

    /// Whether an SQLite call failed, the writes so far included.
    pub fn erroneous(&self) -> bool {
        self.flush();
        self.erroneous.load(Ordering::Relaxed)
    }

    /// The database file; `None` for a storage in memory.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The cache takes a value that another window's `Storage` of the same file already wrote (storage.ts
    /// `onDidChangeValue` of another window).
    pub fn take_written(&mut self, key: &str, value: String) {
        self.items.insert(key.to_owned(), value);
    }

    /// Rereads the cache from the file, which another process may have written.
    pub fn refresh(&mut self) {
        if self.connection.is_some() {
            // The file holds this storage's own changes first.
            self.flush();
            self.items = self.stored_items();
        }
    }

    /// `checkIntegrity(full)`: SQLite's verdict, `ok` for a healthy file.
    pub fn check_integrity(&mut self, full: bool) -> String {
        if self.connection.is_none() {
            return "ok".into();
        }
        self.flush();
        let sql = if full { "PRAGMA integrity_check" } else { "PRAGMA quick_check" };
        let result = self.connection().query_row(sql, [], |row| row.get::<_, String>(0));
        self.check(result, "checkIntegrity()").unwrap_or_else(|| "error".into())
    }

    /// `getItems()` read from the database, not the cache.
    fn stored_items(&mut self) -> BTreeMap<String, String> {
        self.flush();
        let result = read_items(&self.connection());
        self.check(result, "getItems()").unwrap_or_default()
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection.as_ref().expect("the connection lives until drop").lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// `handleSQLiteError`: logs the failure and marks the file for a rebuild on close.
    fn check<T>(&mut self, result: rusqlite::Result<T>, operation: &str) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                eprintln!("[storage {}] {operation}: {error}", self.name());
                self.erroneous.store(true, Ordering::Relaxed);
                None
            }
        }
    }

    fn name(&self) -> String {
        self.path.as_deref().map_or(":memory:".into(), |path| path.display().to_string())
    }
}

/// `close(recovery)`: a healthy file is copied to `.backup`; a broken one, or data that only lived in memory,
/// is written to a fresh file from the cache.
impl Drop for Storage {
    fn drop(&mut self) {
        // The writer writes what is queued once its sender is gone, then ends and lets go of the connection.
        if let Some(Writer { id, sender, thread }) = self.writer.take() {
            WRITERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|(writer, _)| *writer != id);
            drop(sender);
            let _ = thread.join();
        }
        let Some(connection) = self.connection.take() else { return };
        let Ok(connection) = Arc::try_unwrap(connection) else { return };
        let closed = connection.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).close();
        let Some(path) = self.path.clone() else { return };
        if let Err((_, error)) = closed {
            eprintln!("[storage {}] close(): {error}", path.display());
            self.erroneous.store(true, Ordering::Relaxed);
        }
        let result = match self.erroneous.load(Ordering::Relaxed) || self.in_memory_fallback {
            false => fs::copy(&path, backup_path(&path)).map(drop).map_err(Box::from),
            true => recover(&path, &self.items),
        };
        if let Err(error) = result {
            eprintln!("[storage {}] close(): {error}", path.display());
        }
    }
}

/// The writer thread: each change waits up to `FLUSH_DELAY` for the ones after it, or a flush request, then they
/// are written in one transaction (storage.ts `doFlush` with SQLiteStorageDatabase `updateItems`). It ends once the
/// storage drops its sender, after writing what was queued.
fn write_changes(connection: &Mutex<Connection>, receiver: &mpsc::Receiver<Write>, erroneous: &AtomicBool, name: &str) {
    while let Ok(first) = receiver.recv() {
        let (mut changes, mut answers) = (Vec::new(), Vec::new());
        let gather = |write, changes: &mut Vec<Write>, answers: &mut Vec<mpsc::Sender<()>>| match write {
            Write::Flush(answer) => answers.push(answer),
            change => changes.push(change),
        };
        gather(first, &mut changes, &mut answers);
        let deadline = Instant::now() + FLUSH_DELAY;
        let mut ended = false;
        while answers.is_empty() {
            match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(write) => gather(write, &mut changes, &mut answers),
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    ended = true;
                    break;
                }
            }
        }
        if !changes.is_empty() {
            let mut connection = connection.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Err(error) = write_batch(&mut connection, &changes) {
                eprintln!("[storage {name}] updateItems(): {error}");
                erroneous.store(true, Ordering::Relaxed);
            }
        }
        for answer in answers {
            let _ = answer.send(());
        }
        if ended {
            return;
        }
    }
}

fn write_batch(connection: &mut Connection, changes: &[Write]) -> rusqlite::Result<()> {
    let transaction = connection.transaction()?;
    for change in changes {
        match change {
            Write::Set(key, value) => {
                let sql = "INSERT INTO ItemTable VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value WHERE value != excluded.value";
                transaction.execute(sql, params![key, value])?;
            }
            Write::Delete(key) => {
                transaction.execute("DELETE FROM ItemTable WHERE key = ?1", params![key])?;
            }
            Write::Flush(_) => {}
        }
    }
    transaction.commit()
}

/// One item of a database another app owns (an import): opened read-only, so neither the file nor its journal
/// changes; `None` when the file or the key is missing or the database is locked.
pub fn read_item(path: &Path, key: &str) -> Option<String> {
    let connection = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    connection.query_row("SELECT value FROM ItemTable WHERE key = ?1", params![key], |row| row.get_ref(0).map(text)).ok()
}

fn connect(path: &Path) -> (Connection, bool) {
    let error = match do_connect(path) {
        Ok(connection) => return (connection, false),
        Err(error) => error,
    };
    eprintln!("[storage {}] open(): {error}", path.display());
    let from_backup = fs::remove_file(path).map_err(Box::<dyn Error>::from).and_then(|()| {
        let _ = fs::rename(backup_path(path), path);
        do_connect(path).map_err(Box::from)
    });
    match from_backup {
        Ok(connection) => (connection, false),
        Err(error) => {
            eprintln!("[storage {}] open(): Unable to use backup due to {error}", path.display());
            (do_connect(Path::new(":memory:")).expect("SQLite opens an in-memory database"), true)
        }
    }
}

/// Opens the file and runs the statements that create the table and prove the file is a database.
fn do_connect(path: &Path) -> rusqlite::Result<Connection> {
    let connection = Connection::open(path)?;
    connection.execute_batch("PRAGMA user_version = 1;CREATE TABLE IF NOT EXISTS ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);")?;
    Ok(connection)
}

fn read_items(connection: &Connection) -> rusqlite::Result<BTreeMap<String, String>> {
    let mut statement = connection.prepare("SELECT * FROM ItemTable")?;
    let rows = statement.query_map([], |row| Ok((text(row.get_ref(0)?), text(row.get_ref(1)?))))?;
    rows.collect()
}

/// Upstream writes strings, which SQLite stores as TEXT; a BLOB written by another tool is read as UTF-8.
fn text(value: ValueRef) -> String {
    match value {
        ValueRef::Text(bytes) | ValueRef::Blob(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        ValueRef::Integer(number) => number.to_string(),
        ValueRef::Real(number) => number.to_string(),
        ValueRef::Null => String::new(),
    }
}

/// Recreates the file from `items` and backs it up, as upstream's recovery connection does on its own close.
fn recover(path: &Path, items: &BTreeMap<String, String>) -> Result<(), Box<dyn Error>> {
    fs::remove_file(path)?;
    let mut connection = do_connect(path)?;
    let transaction = connection.transaction()?;
    for (key, value) in items {
        let row: [&dyn ToSql; 2] = [key, value];
        transaction.execute("INSERT INTO ItemTable VALUES (?1, ?2)", row.as_slice())?;
    }
    transaction.commit()?;
    connection.close().map_err(|(_, error)| error)?;
    fs::copy(path, backup_path(path))?;
    Ok(())
}

fn backup_path(path: &Path) -> PathBuf {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".backup");
    PathBuf::from(backup)
}

/// The SQLiteStorageDatabase and Storage cases of base/parts/storage/test/node/storage.integrationTest.ts.
/// Left out: event, flush-timing and concurrency cases and `optimize`.
#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("code-gpui-storage-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_items() -> Vec<(String, String)> {
        vec![("foo".into(), "bar".into()), ("some/foo/path".into(), "some/bar/path".into()), (r#"{"foo":"bar"}"#.into(), r#"{"bar":"foo"}"#.into())]
    }

    fn insert(storage: &mut Storage, items: &[(String, String)]) {
        for (key, value) in items {
            storage.set(key, value.clone());
        }
    }

    /// `testDBBasics`, checked against the file rather than the cache.
    fn db_basics(path: &Path) -> bool {
        let mut storage = Storage::open(path);
        let opened_erroneous = storage.erroneous() || storage.in_memory_fallback;
        assert_eq!(storage.stored_items().len(), 0);
        let items = sample_items();
        insert(&mut storage, &items);
        let stored = storage.stored_items();
        assert_eq!(stored.len(), 3);
        assert_eq!(stored["foo"], "bar");
        assert_eq!(stored["some/foo/path"], "some/bar/path");
        assert_eq!(stored[r#"{"foo":"bar"}"#], r#"{"bar":"foo"}"#);

        storage.delete("foo");
        let stored = storage.stored_items();
        assert_eq!(stored.len(), 2);
        assert!(!stored.contains_key("foo"));

        insert(&mut storage, &items);
        storage.set("foo", "otherbar".into());
        assert_eq!(storage.stored_items()["foo"], "otherbar");

        for key in ["foo", "bar", "some/foo/path", r#"{"foo":"bar"}"#] {
            storage.delete(key);
        }
        assert_eq!(storage.stored_items().len(), 0);
        assert!(!storage.erroneous());
        opened_erroneous
    }

    #[test]
    fn basics() {
        let dir = test_dir("basics");
        assert!(!db_basics(&dir.join("storage.db")));
        assert!(!db_basics(&dir.join("storage.db")), "open multiple times");
    }

    #[test]
    fn corrupt_db_falls_back_to_empty_db() {
        let dir = test_dir("corrupt");
        let path = dir.join("broken.db");
        fs::write(&path, "This is a broken DB").unwrap();
        let mut storage = Storage::open(&path);
        assert!(!storage.in_memory_fallback);
        assert_eq!(storage.stored_items().len(), 0);
        drop(storage);
        db_basics(&path);
    }

    #[test]
    fn corrupt_db_restores_from_previous_backup() {
        let dir = test_dir("backup");
        let path = dir.join("storage.db");
        insert(&mut Storage::open(&path), &sample_items());
        fs::write(&path, "This is now a broken DB").unwrap();
        let mut storage = Storage::open(&path);
        let stored = storage.stored_items();
        assert_eq!(stored.len(), 3);
        assert_eq!(stored["some/foo/path"], "some/bar/path");
        assert!(!storage.erroneous());
    }

    #[test]
    fn corrupt_db_falls_back_to_empty_db_if_backup_is_corrupt() {
        let dir = test_dir("backup-corrupt");
        let path = dir.join("storage.db");
        insert(&mut Storage::open(&path), &sample_items());
        fs::write(&path, "This is now a broken DB").unwrap();
        fs::write(backup_path(&path), "This is now also a broken DB").unwrap();
        assert_eq!(Storage::open(&path).stored_items().len(), 0);
        db_basics(&path);
    }

    #[test]
    fn db_that_becomes_corrupt_during_runtime_stores_all_state_from_cache_on_close() {
        let dir = test_dir("runtime-corrupt");
        let path = dir.join("storage.db");
        insert(&mut Storage::open(&path), &sample_items());
        assert!(backup_path(&path).exists());

        let mut storage = Storage::open(&path);
        fs::write(&path, "This is now a broken DB").unwrap();
        assert_ne!(storage.check_integrity(true), "ok");
        assert!(storage.erroneous());
        fs::remove_file(backup_path(&path)).unwrap();
        drop(storage);
        assert!(backup_path(&path).exists());

        let mut storage = Storage::open(&path);
        let stored = storage.stored_items();
        assert_eq!(stored.len(), 3);
        assert_eq!(stored["foo"], "bar");
        assert_eq!(stored[r#"{"foo":"bar"}"#], r#"{"bar":"foo"}"#);
        assert!(!storage.erroneous());
    }

    #[test]
    fn values_survive_reopen_and_pass_integrity_checks() {
        let dir = test_dir("reopen");
        let path = dir.join("storage.db");
        let mut storage = Storage::open(&path);
        storage.set("workbench.panel.height", "419".into());
        storage.set(&"very.long.key.".repeat(40), "is long".into());
        assert_eq!(storage.check_integrity(true), "ok");
        assert_eq!(storage.check_integrity(false), "ok");
        drop(storage);
        let storage = Storage::open(&path);
        assert_eq!(storage.get("workbench.panel.height"), Some("419"));
        assert_eq!(storage.get(&"very.long.key.".repeat(40)), Some("is long"));
    }

    #[test]
    fn very_large_item_value() {
        let dir = test_dir("large");
        let mut storage = Storage::open(&dir.join("storage.db"));
        let large: String = (0..3_600_000u32).map(|index| char::from(b'a' + (index % 26) as u8)).collect();
        storage.set("super.large.string", large.clone());
        storage.set("colorthemedata", "{}".into());
        assert_eq!(storage.stored_items()["super.large.string"], large);
        storage.delete("super.large.string");
        let stored = storage.stored_items();
        assert!(!stored.contains_key("super.large.string"));
        assert_eq!(stored["colorthemedata"], "{}");
    }

    #[test]
    fn lots_of_insert_and_delete() {
        let dir = test_dir("many");
        let mut storage = Storage::open(&dir.join("storage.db"));
        for index in 0..400 {
            storage.set(&format!("key{index}"), format!("value{index}"));
        }
        assert_eq!(storage.stored_items().len(), 400);
        for index in 0..400 {
            storage.delete(&format!("key{index}"));
        }
        assert_eq!(storage.stored_items().len(), 0);
    }

    /// The app exits without dropping its storages: `flush_all` puts what they hold on the disk, where another
    /// connection reads it.
    #[test]
    fn flush_all_writes_every_storage() {
        let dir = test_dir("flush-all");
        let path = dir.join("storage.db");
        let mut storage = Storage::open(&path);
        storage.set("workbench.panel.height", "419".into());
        flush_all();
        assert_eq!(read_item(&path, "workbench.panel.height").as_deref(), Some("419"));
        std::mem::forget(storage);
    }

    #[test]
    fn invalid_path_falls_back_to_memory() {
        let dir = test_dir("invalid");
        let mut storage = Storage::open(&dir.join("nonexist/storage.db"));
        assert!(storage.in_memory_fallback);
        storage.set("foo", "bar".into());
        assert_eq!(storage.get("foo"), Some("bar"));
    }
}
