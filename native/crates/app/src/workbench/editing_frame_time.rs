//! Fork (D10): frame time of editing large JSON files in a 1440x900 workbench with every built-in extension installed
//! and running, without a window. The files have the shape of the fork's manual test files: `pretty_200k` the 228k
//! lines that are still tokenized, `pretty_8mb` 760k lines (past `LARGE_FILE_LINE_COUNT_THRESHOLD`, so no
//! tokenization), `minified_4mb` 4 MB of JSON on one line, `minified_czech_12mb` 12 MB of Czech JSON with links on
//! one line.
//!
//! Each step is timed in two parts:
//! - the frame: one keystroke dispatched as the platform does (keybindings, then the focused editor's input handler)
//!   and the frame the flush draws;
//! - the follow-up: the work the step leaves, run until parked, then 100 ms of timers (a typing pace of 10 keys a
//!   second) and their work. The test dispatcher runs background tasks on this thread, so this is the main thread's
//!   later frames plus the off-thread work: an upper bound of what follows a key, not latency.
//!
//! Text is shaped by the platform's text system (DirectWrite, cosmic-text), except on macOS, where CoreText needs the
//! main thread that libtest never gives. Nothing reaches the GPU. No gate: the numbers are compared between commits on
//! one machine. Run in release, one test at a time:
//! `cargo gc test --release -p app --bin rscode -- --ignored editing_frame_time --nocapture --test-threads=1`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use config::registry::Registry;
use config::service::Settings;
use config::workspace::Workspace;
use exthost::extension_management::UserExtensions;
use gpui::{AppContext, HeadlessAppContext, Keystroke, WindowHandle, px, size};
use serde_json::{Value, json};

use super::Workbench;
use crate::editor::Position;
use crate::host_sync::HostSync;
use crate::languages::Languages;
use crate::theme::load_theme;

/// Virtual time the follow-up of a step lets pass.
const FOLLOW_UP: Duration = Duration::from_millis(100);
/// Virtual time after opening a file, in follow-up steps: background tokenization and the first diagnostics settle.
const SETTLE_STEPS: usize = 20;

fn text_system() -> Arc<dyn gpui::PlatformTextSystem> {
    if cfg!(target_os = "macos") { Arc::new(gpui::NoopTextSystem) } else { gpui_platform::current_text_system() }
}

/// `{"id", "name", "tags", "value", "nested": {"x", "y", "ok"}}`, the record of the fork's test files, with a
/// deterministic `value`.
fn record(id: usize, seed: &mut u64) -> Value {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    let value = (*seed >> 11) as f64 / (1u64 << 53) as f64;
    json!({ "id": id, "name": format!("item {id}"), "tags": ["a", "b", "c"], "value": value, "nested": { "x": id, "y": [1, 2, 3], "ok": true } })
}

/// The records indented by two spaces, 19 lines each.
fn pretty_json(records: usize) -> String {
    let mut seed = 0x2545_f491_4f6c_dd1d;
    serde_json::to_string_pretty(&Value::Array((0..records).map(|id| record(id, &mut seed)).collect())).unwrap()
}

/// The records on one line, with a space after each `,` and `:` as Python's `json.dumps` writes them, until `bytes`.
fn minified_json(bytes: usize) -> String {
    let mut seed = 0x2545_f491_4f6c_dd1d;
    let mut text = String::from("[");
    let mut id = 0;
    while text.len() < bytes {
        if id > 0 {
            text.push_str(", ");
        }
        let record = record(id, &mut seed);
        let value = record["value"].as_f64().unwrap();
        text.push_str(&format!(r#"{{"id": {id}, "name": "item {id}", "tags": ["a", "b", "c"], "value": {value}, "nested": {{"x": {id}, "y": [1, 2, 3], "ok": true}}}}"#));
        id += 1;
    }
    text.push(']');
    text
}

/// One line of Czech JSON until `bytes`, the shape of a file that hung the app: a link in each record, an ambiguous
/// character (`´ ’ “ „ –`, which the unicode highlighter marks) every 40th, a kennel name in CJK every 2000th.
fn czech_minified_json(bytes: usize) -> String {
    const NAMES: [&str; 6] = ["Bára z Ďáblic", "Čert od Řeky", "Šťastná Žofie", "Ťapka ze Stráně", "Ůla Kůň", "Eliška Měsíční"];
    const BREEDS: [&str; 4] = ["Český fousek", "Československý vlčák", "Pražský krysařík", "Chodský pes"];
    const AMBIGUOUS: [char; 5] = ['\u{b4}', '\u{2019}', '\u{201c}', '\u{201e}', '\u{2013}'];
    let mut text = String::from("{\"rok\": 2026, \"psi\": [");
    let mut id = 0;
    while text.len() < bytes {
        if id > 0 {
            text.push_str(", ");
        }
        let note = if id % 40 == 0 { format!("pozn{}mka", AMBIGUOUS[id / 40 % AMBIGUOUS.len()]) } else { "bez poznámky".to_string() };
        let kennel = if id % 2000 == 0 { "金普犬舍" } else { "z Chodska" };
        text.push_str(&format!(
            r#"{{"id": {id}, "jméno": "{} {kennel}", "plemeno": "{}", "body": {}, "foto": "https://psi.example.cz/foto/{id}-{}.jpg", "poznámka": "{note}"}}"#,
            NAMES[id % NAMES.len()],
            BREEDS[id % BREEDS.len()],
            id % 97,
            id % 13
        ));
        id += 1;
    }
    text.push_str("]}");
    text
}

struct Fixture {
    name: &'static str,
    dir: PathBuf,
    file: PathBuf,
    cx: HeadlessAppContext,
    window: WindowHandle<Workbench>,
}

/// A folder holding `file_name` with `contents`, opened with the built-in extensions, as `code <folder>`.
fn fixture(name: &'static str, file_name: &str, contents: &str) -> Fixture {
    let app_root = Path::new(env!("VSCODE_SRC")).to_path_buf();
    let extensions = exthost::scan::scan_builtin_extensions(&app_root.join("extensions")).unwrap();
    let theme = load_theme(&extensions, "Dark Modern").unwrap();
    let described: Vec<(&str, &Value)> = extensions.iter().map(|extension| (extension.id.as_str(), &*extension.description)).collect();
    let dir = std::env::temp_dir().join(format!("rscode-editing-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let folder = dir.join("folder");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(dir.join("User")).unwrap();
    std::fs::write(dir.join("User/settings.json"), "{}").unwrap();
    let file = folder.join(file_name);
    std::fs::write(&file, contents).unwrap();
    let settings = Arc::new(Mutex::new(Settings::load(Registry::with_extensions(&described), dir.join("User"), Some(Workspace::folder(folder.clone())))));
    let languages = Languages::new(&extensions);
    let mut cx = HeadlessAppContext::new(text_system());
    let user = UserExtensions::new(dir.join("extensions"), "1.147.0");
    let window = cx
        .open_window(size(px(1440.), px(900.)), |window, cx| {
            cx.new(|cx| {
                let mut workbench = Workbench::new(theme, app_root.clone(), Some(Workspace::folder(folder.clone())), languages, settings, HostSync::new(std::sync::mpsc::channel().0), cx);
                workbench.skip_dialogs = true;
                workbench.load_keybindings(crate::keybindings::default_keybindings(&extensions), dir.join("User/keybindings.json"));
                workbench.host.set_running_extensions(&extensions);
                workbench.extensions = extensions.clone();
                workbench.set_installed_extensions(extensions.clone(), user, Vec::new(), cx);
                workbench.watch_editor_focus(window, cx);
                workbench
            })
        })
        .unwrap();
    cx.run_until_parked();
    Fixture { name, dir, file, cx, window }
}

fn report(file: &str, step: &str, times: &mut [f64]) {
    times.sort_by(f64::total_cmp);
    let count = times.len();
    let total: f64 = times.iter().sum();
    eprintln!(
        "D10 {file} {step}: n {count}, median {:.2} ms, p95 {:.2} ms, max {:.2} ms, total {total:.0} ms",
        times[count / 2],
        times[(count * 95 / 100).min(count - 1)],
        times[count - 1]
    );
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}

impl Fixture {
    fn read<R>(&mut self, read: impl FnOnce(&Workbench) -> R) -> R {
        self.window.update(&mut self.cx, |workbench, _, _| read(workbench)).unwrap()
    }

    fn head(&mut self) -> Position {
        self.read(|workbench| workbench.editors.active().unwrap().selection().head)
    }

    /// The work a step left, then `FOLLOW_UP` of timers and theirs.
    fn follow_up(&mut self) -> f64 {
        let start = Instant::now();
        self.cx.run_until_parked();
        self.cx.advance_clock(FOLLOW_UP);
        self.cx.run_until_parked();
        ms(start)
    }

    /// Opens the file and focuses its editor as a click in the Explorer does: the frame, then `SETTLE_STEPS`
    /// follow-ups.
    fn open(&mut self) {
        let file = self.file.clone();
        let start = Instant::now();
        self.window
            .update(&mut self.cx, |workbench, window, cx| {
                workbench.open_file(file, true, window, cx);
                window.focus(&workbench.editor_focus, cx);
            })
            .unwrap();
        let open = ms(start);
        let settle: f64 = (0..SETTLE_STEPS).map(|_| self.follow_up()).sum();
        let lines = self.read(|workbench| workbench.editors.active().unwrap().document().lines.len());
        report(self.name, &format!("open {lines} lines, frame"), &mut [open]);
        report(self.name, &format!("open, follow-up of {} ms", FOLLOW_UP.as_millis() * SETTLE_STEPS as u128), &mut [settle]);
    }

    /// Redraws `count` times with nothing changed: the workbench view notified, or the whole window refreshed.
    fn redraw(&mut self, count: usize, refresh: bool) {
        let mut times: Vec<f64> = (0..count)
            .map(|_| {
                let start = Instant::now();
                self.window.update(&mut self.cx, |_, window, cx| if refresh { window.refresh() } else { cx.notify() }).unwrap();
                ms(start)
            })
            .collect();
        self.cx.run_until_parked();
        let step = if refresh { "redraw, window refreshed" } else { "redraw, workbench notified" };
        report(self.name, step, &mut times);
    }

    /// Puts the cursor at `position` without timing it.
    fn place(&mut self, position: Position) {
        self.window
            .update(&mut self.cx, |workbench, window, cx| {
                workbench.editors.active_mut().unwrap().move_to(position, false);
                window.focus(&workbench.editor_focus, cx);
                cx.notify();
            })
            .unwrap();
        self.follow_up();
    }

    /// Presses `key` `count` times; reports the frames and the follow-ups.
    fn keys(&mut self, key: &'static str, count: usize) {
        let keystroke = Keystroke::parse(key).unwrap();
        let mut frames = Vec::with_capacity(count);
        let mut follow_ups = Vec::with_capacity(count);
        for _ in 0..count {
            let keystroke = keystroke.clone();
            let start = Instant::now();
            self.cx.update_window(self.window.into(), |_, window, cx| {
                window.dispatch_keystroke(keystroke, cx);
            }).unwrap();
            frames.push(ms(start));
            follow_ups.push(self.follow_up());
        }
        report(self.name, &format!("{key} x{count}, frame"), &mut frames);
        report(self.name, &format!("{key} x{count}, follow-up"), &mut follow_ups);
    }

    fn line(&mut self, line: usize) -> String {
        self.read(|workbench| workbench.editors.active().unwrap().document().lines[line].to_string())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Moves and types in the middle of a pretty-printed file of `records` records.
fn measure_pretty(name: &'static str, records: usize) {
    let mut fixture = fixture(name, "data.json", &pretty_json(records));
    fixture.open();
    fixture.redraw(120, false);
    fixture.redraw(60, true);
    let middle = records * 19 / 2;
    fixture.place(Position::new(middle, 0));
    fixture.keys("down", 120);
    assert_eq!(fixture.head().line, middle + 120, "each down moved a line");
    fixture.keys("right", 120);
    fixture.keys("pagedown", 30);
    assert!(fixture.head().line > middle + 120 + 30 * 20, "each page down moved a page");
    let at = fixture.head().line;
    fixture.place(Position::new(at, 0));
    fixture.keys("x", 120);
    assert!(fixture.line(at).starts_with(&"x".repeat(120)), "each key typed an x");
}

#[test]
#[ignore]
fn editing_frame_time_pretty_200k() {
    // 12000 records are 228002 lines, the size of `pretty-200k.json`.
    measure_pretty("pretty_200k", 12_000);
}

#[test]
#[ignore]
fn editing_frame_time_pretty_8mb() {
    // 40000 records are 760002 lines, the size of `pretty-8mb.json`.
    measure_pretty("pretty_8mb", 40_000);
}

#[test]
#[ignore]
fn editing_frame_time_minified_4mb() {
    let text = minified_json(4_200_000);
    let middle = text.len() / 2;
    let mut fixture = fixture("minified_4mb", "data.json", &text);
    fixture.open();
    fixture.redraw(120, false);
    fixture.redraw(60, true);
    fixture.place(Position::new(0, middle));
    fixture.keys("right", 120);
    assert_eq!(fixture.head(), Position::new(0, middle + 120), "each right moved a column");
    fixture.keys("end", 1);
    fixture.keys("home", 1);
    fixture.place(Position::new(0, middle));
    fixture.keys("x", 120);
    assert_eq!(&fixture.line(0)[middle..middle + 120], "x".repeat(120), "each key typed an x");
}

/// A 12 MB line of Czech text with 70 000 links and the unicode highlighter's marks across it: the frames hung for
/// 3.4 s each and the links' columns never finished before the fork converted columns in one walk of the line.
#[test]
#[ignore]
fn editing_frame_time_minified_czech_12mb() {
    let text = czech_minified_json(12_000_000);
    let middle = text.chars().count() / 2;
    let mut fixture = fixture("minified_czech_12mb", "data.json", &text);
    fixture.open();
    fixture.redraw(120, false);
    fixture.redraw(60, true);
    fixture.place(Position::new(0, middle));
    fixture.keys("right", 120);
    assert_eq!(fixture.head(), Position::new(0, middle + 120), "each right moved a char");
    fixture.keys("end", 1);
    fixture.keys("home", 1);
    fixture.place(Position::new(0, middle));
    fixture.keys("x", 120);
    assert_eq!(fixture.line(0).chars().skip(middle).take(120).collect::<String>(), "x".repeat(120), "each key typed an x");
}

#[test]
fn the_generated_files_have_the_shape_of_the_test_files() {
    let pretty = pretty_json(3);
    assert_eq!(pretty.lines().count(), 3 * 19 + 2);
    assert!(pretty.starts_with("[\n  {\n    \"id\": 0,\n    \"name\": \"item 0\",\n    \"tags\": [\n      \"a\","));
    let minified = minified_json(300);
    assert_eq!(minified.lines().count(), 1);
    assert!(minified.starts_with(r#"[{"id": 0, "name": "item 0", "tags": ["a", "b", "c"], "value": "#));
    assert!(serde_json::from_str::<Value>(&minified).unwrap().as_array().unwrap().len() >= 2);
    assert_eq!(pretty_json(2), pretty_json(2), "deterministic");
    let czech = czech_minified_json(30_000);
    assert_eq!(czech.lines().count(), 1);
    let dogs = serde_json::from_str::<Value>(&czech).unwrap()["psi"].as_array().unwrap().len();
    assert!(dogs >= 100, "{dogs} records");
    assert_eq!(czech.matches("https://").count(), dogs, "a link in each record");
    assert!(czech.contains('\u{b4}') && czech.contains('\u{2019}') && czech.contains("金普犬舍"));
}
