<p align="center">
  <img src="port/assets/icon.png" alt="" width="128" height="128">
</p>

<h1 align="center">RS.Code</h1>

<p align="center">
  A personal fork of <a href="https://github.com/rokartur/rscode"><b>RSCode</b></a>, Visual Studio Code rebuilt in Rust
</p>

<p align="center">
  <a href="https://github.com/rokartur/rscode"><b>Original repository</b></a>
  &nbsp;·&nbsp;
  <a href="#what-this-fork-changes">What this fork changes</a>
  &nbsp;·&nbsp;
  <a href="#build">Build</a>
</p>

> [!NOTE]
> **This is a fork.** All the credit for the port goes to [RSCode by Artur Rok](https://github.com/rokartur/rscode). This repository holds that code plus fixes made mainly for Windows, aimed at making it work as close to VS Code as possible with the extensions in daily use (Claude Code, GitLens, Office Viewer and others). It is not an official release.
>
> Benchmarks, coverage and translation figures, the project's cost and official releases are in the [original repository](https://github.com/rokartur/rscode#readme).

![RSCode with the VS Code source open, dark theme](port/assets/screenshot.png)

RSCode is VS Code 1.150.0 rebuilt as a native app in Rust on [GPUI](https://www.gpui.rs). The workbench, editor and services are written in Rust. Extensions run unchanged in VS Code's own extension host, on Bun. The look, keyboard, mouse, settings and extension API match VS Code. Extensions come from Open VSX.

## What this fork changes

The fork's branch is based on the original's `main`, last merged at RSCode 1.151.0.5 (VS Code 1.151.0) and the original's `main` of 22 December 2026. Fixes with a number answer the issue with that number in the [original repository](https://github.com/rokartur/rscode/issues).

**Windows**
- Fixed the extension host, webviews and extensions not working on Windows.
- Fixed the crash when opening a folder in a new window (the original now shares one hot-key window between them).
- Hidden the console windows that popped up from background `curl`/`git` calls.
- Keyboard shortcuts show Windows labels and the shell's name.
- The Recent list on the Welcome page and Open Recent (Ctrl+R) show a folder's name with its parent path beside it, as in VS Code, instead of the whole path followed by a dot.
- Background blur (backdrop blur) now draws on Direct3D 11.
- Custom editors whose patterns include a scheme now open, for example `file:/**/*.docx` in Office Viewer.
- A portable folder (a `data` folder beside `rscode.exe`, the original's portable mode) updates itself: the app finds a new release, downloads only the parts that changed (the executable, about 37 MB, and the rest of the app only when VS Code or the extensions changed), checks their SHA-256, and Restart to Update swaps them in while `data` stays. What it replaced is kept until the new version is in, and put back if anything fails; the helper writes `data\update.log`.
- Copy and paste work in webviews (Claude Code and others), images included.
- A menu over a webview closes when you click into the webview, as on a click anywhere else.
- Menus, dialogs, the command palette, tooltips, suggestions and notifications now show over every webview (panels, the extension details page, notebooks, the walkthroughs), their border included, instead of hiding them or being hidden.

**Extensions**
- PNG icons of activity bar containers now show (#448).
- `workspaceContains` activation with a glob now works (#525).
- `enable-proposed-api` in `argv.json` is now read (#516).
- Extensions turned off in an untrusted workspace are marked as such.
- The webview panel's resource now names its view type, so Claude Code can open several tabs.
- The Test Explorer no longer crashes on an inconsistent test order (#466).
- An extension uninstalled while it runs stays listed with a Restart Extensions button until the restart.

**Editor and workbench**
- Restored `editor.fontLigatures`.
- `editor.bracketPairColorization` is honored: turning it off removes the bracket colors, and `independentColorPoolPerBracketType` gives each kind of bracket its own colors (#1506).
- `editor.cursorSmoothCaretAnimation` animates the cursor to its new place, as in VS Code (#1475).
- Mouse buttons 4 and 5 go back and forward (#1436).
- Go Back returns to the line you left also after Go to Definition inside one file, and extensions hear of that move (#1560).
- A file link in a hover opens at its line and column (#1567).
- A file that changes on disk while its diff hides unchanged regions no longer crashes the app (#1558).
- Moving the pointer over the window no longer draws the editor and the side bar again on every move, which kept the CPU and the GPU busy (#1225).
- The cursor stops blinking while the window is inactive.
- Reverting a hunk between the diff panes always writes into the modified file (#531).
- Long file names in the Explorer are shortened, and a Source Control change's action buttons take no room until the row is hovered or selected, so the status letters stay in one column.
- The empty editor shows the fork icon as its watermark.
- In a narrow window the menus that do not fit go into a "…" button, on Linux too.
- The search box in the title bar hides while the command palette is open over it, as in VS Code.
- With the activity bar at the top or bottom, clicking the active view's icon keeps the side bar open, as in VS Code.
- Ctrl+J moves focus into the panel and back to the editor (#474).
- The setting inputs in the Settings editor can be clicked and edited.
- Added a context menu in the Problems panel.
- Large files no longer freeze the window while you type. Word suggestions and links are computed off the main thread, and the outline and minimap section headers are built faster. A JSON file minified onto one long line used to hang the app.
- A very long line (a minified file) draws and scrolls smoothly: the minimap, the line layout and the syntax colors no longer walk the whole line several times every frame.
- Opening a large file is faster.
- Less work on every frame: cached glob patterns are matched in place, and the view layout and editor `when` clauses no longer copy the settings each time.
- Redrawing is cheaper while you type or move around: the context keys that menus, toolbars and keybindings check (asked for several times a frame) share the settings instead of copying a few thousand of them each time, and the view layout and the extensions' editor list are no longer read again on every frame.
- Typing into an extension's webview (such as Claude Code) no longer stops working while a progress animation runs, for example during a git sync: each redraw used to take the keyboard back from the view you had just clicked into.
- Typing in a minified file (one very long line) stays fast: the word under the cursor, its other occurrences, the matching bracket and the selection sent to extensions only read the text around the cursor, and auto-indent skips such a line as VS Code does. Once the line is tokenized, the indentation rules check its start alone: `^` and `$` in a language's patterns anchor the whole text, as in VS Code, instead of each of the line's offsets.
- On a minified file's line, a typed key no longer lays out the whole line again and an arrow key no longer copies it: an ASCII line without tabs, most code included, keeps no per-char layout, and Left and Right read only the chars next to the cursor.
- Typing and arrow keys on a minified file's line stay fast. The word under the cursor, the status bar's column, the replaced text and a change's offset are found without walking the line or the file from its start, and an edit changes its line in place. Word highlights stop at 999 occurrences, as VS Code's `findMatches` does, and auto-indent leaves alone a line past 20,000 chars, which has no tokens.
- A minified file of non-ASCII text full of links (a 27 MB JSON line with 42,000 URLs) no longer hangs the window or keeps the CPU busy for good. The links found, their underlines and the Unicode highlight marks take their columns in one walk of the line, where each counted from the line's start, and as in VS Code no decoration is drawn past the "Show more" cut. The text given to screen readers is trimmed to 500 chars around the selection as VS Code trims it unless screen reader mode is on, and is built again only when the text or the selection changes. A pointer move no longer measures the whole line under it. A line without tabs keeps no per-char layout even past ASCII, so that file takes 455 MB instead of 1.1 GB. Such a line is not shaped glyph by glyph either (the original shapes non-ASCII lines for exact cursor positions): it keeps the columns' widths.
- On a minified file's line the minimap keeps and compares only the start it can draw, the context keys and the light bulb no longer copy the line under the cursor, and the terminal environment that extensions set is written at most once a second, off the main thread, as VS Code throttles it, and at quit. Opening a 27 MB one-line JSON file no longer holds the window for over a second.
- Opening a folder in the current window works again on Windows: the webview overlay code no longer keeps the old window's workbench alive.
- A color the theme does not define is looked up once per key, not through several hundred comparisons each time a frame asks for it.
- Word-based suggestions in a large file keep the words of each chunk of lines. A key no longer copies the whole file on the main thread and scans it all again in the background: only the chunks edited since the last request are read again.
- Less work after each edit and on every frame in large files: the unicode and unusual line terminator checks, the indent guides and the color decorators no longer copy or rescan the document needlessly, and the extension page no longer rebuilds its theme and styles on each redraw. After an edit, the indent guides are worked out again only from the last non-blank line above it to the first one below it. The unicode highlights are kept per chunk of lines, so an edit reads its own chunk again rather than the whole file, and the unusual line terminator check reads the lines only after LS or PS was read or typed, as VS Code's `mightContainUnusualLineTerminators` does. The default color decorators find a file's colors in one pass with patterns compiled once, where each color counted the lines from the file's start again.
- Less work each time the side bar draws: the views' shown and hidden state is parsed once per stored value instead of every frame, view ids are looked up without a global lock, and one listing of the Explorer reads each expanded folder's modification time once instead of twice.
- Each redraw gathers the context keys once per part instead of once per menu, toolbar and title, parses each `when` clause once instead of every frame, and sorts menu items without allocating.
- Taken early from open pull requests of the original: editor navigation commands (#995); file icons matched by name on Windows (#1249). The others it took early are in the original now.
- Notifications have a solid, frosted background instead of a see-through one.

The full list is in the [commit history](https://github.com/dyeabel/RS.Code/commits/main).

## Download

Windows x64 builds are on this repository's [Releases](https://github.com/dyeabel/RS.Code/releases) page. GitHub Actions ([fork-release.yml](.github/workflows/fork-release.yml)) builds and publishes them when a release is started by hand.

- **Installer** (`RS.Code-<version>-win32-x64-setup.exe`): installs for the current user into `%LOCALAPPDATA%\Programs\RS.Code`, beside an installed original RSCode. It adds `rscode` to PATH and to the Start menu and updates itself from these releases.
- **Portable** (`RS.Code-<version>-win32-x64-portable.zip`): unpack it anywhere and run `rscode.exe`. The `data` folder beside it holds the settings, extensions and logs (VS Code's portable mode), so nothing goes into your user profile. From 1.151.0.3-rs.20 on it updates itself: the app downloads the parts of a new release that changed (usually the executable, about 37 MB) and Restart to Update installs them, keeping `data`. From an older version, unpack the new one and move `data` into its folder once.

The builds are unsigned, so SmartScreen may warn on the first run.

Other systems: build from source as [below](#build). Official signed builds of the original for macOS, Linux and Windows are on its [Releases](https://github.com/rokartur/rscode/releases) page.

## Build

RSCode implements the VS Code 1.151.0 workbench, editor and services in Rust with [GPUI](https://www.gpui.rs). Extensions run unchanged in VS Code’s extension host on Bun. The default gallery is Open VSX, and you can add other galleries as stores.

This repository contains the port. The build reads the original VS Code source from a separate checkout.

Rust (stable) with [cargo-gc](https://cargo-gc.leostera.dev) 0.2.0, [Bun](https://bun.sh) 1.4.5, Node.js 24 and [Zig](https://ziglang.org) 0.17 (it builds the terminal's libghostty-vt):

```sh
git clone --branch 1.151.0 --depth 1 https://github.com/microsoft/vscode upstream
(cd upstream && npx -y pnpm@12.26.0 install && npx -y pnpm@12.26.0 run compile)
cargo install cargo-gc --version 0.2.0 --locked
bun port/tools/build/build-exthost
(cd native && cargo gc build --release -p app)
native/target/release/rscode
```

This fork keeps its own workflows only. [PR build](.github/workflows/fork-pr-build.yml) builds, packages and smoke-runs the Windows app for each pull request into main, with the packages as the run's artifacts; a push to main builds nothing. [Release](.github/workflows/fork-release.yml), started by hand on main (`gh workflow run fork-release.yml --repo dyeabel/RS.Code --ref main`), does the same and publishes the latest GitHub release with a changelog of the changes since the previous one. A release is versioned as upstream's version with RS.Code's build after it, `1.151.0.3-rs.19` (tag `v1.151.0.3-rs.19`): the app shows it in About and in its updates, and Show Release Notes reads this fork's release of that tag. Both run [fork-windows-build.yml](.github/workflows/fork-windows-build.yml), which also cuts the portable package into its update parts (`…-core.zip`, `…-app.zip`, feed `win32-x64-portable.json`; port/tools/windows/portable-parts) and caches the app part: while VS Code, the extensions and the packaging stay the same, a build skips installing and compiling VS Code (about 10 minutes) and reuses that part as it is. Upstream's CI, Linux, macOS, Windows, Store and issue workflows were removed from the fork.

`port/tools/macos/package-app` (macOS) and `port/tools/linux/package-linux` make the release app. How the work is tracked and checked: [CONTRIBUTING.md](CONTRIBUTING.md). Security issues: [SECURITY.md](SECURITY.md). Community rules: [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## License

[Apache-2.0](LICENSE.txt), as in the original. The port is by Artur Rok ([rokartur/rscode](https://github.com/rokartur/rscode)), and this fork's changes are under the same license. It is derived from VS Code by Microsoft, whose MIT notice [NOTICE.txt](NOTICE.txt) keeps. Third-party notices: VS Code's `ThirdPartyNotices.txt` in `upstream/`, which the packaged app ships with the licenses of the packages it adds.

<sub>Not affiliated with Microsoft. Visual Studio Code is a trademark of Microsoft.</sub>

<a href="https://www.star-history.com/?repos=rokartur%2Frscode&amp;type=date&amp;legend=top-left">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=rokartur/rscode&amp;type=date&amp;legend=top-left&amp;theme=dark">
    <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=rokartur/rscode&amp;type=date&amp;legend=top-left">
  </picture>
</a>
