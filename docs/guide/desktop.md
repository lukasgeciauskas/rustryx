# The desktop: the tray, notifications, hiding to the tray and one instance

A desktop app built on Rustryx can do more than open windows. It can show an icon in the system tray with a menu. It can tell the person about something through a desktop notification. It can also keep running in the tray once its window closes. GPUI's fork adds the platform parts: the tray is R47 and notifications are R48 (`docs/gpui-fork.md`). Rustryx adds two helpers on top:

- `rustryx::icons::tray` draws the tray's picture: an icon or the app's logo, with a status dot or a tint in a token colour, at the tray's sizes.
- `rustryx::primitives::notify` shows an app alert in one call. It is a desktop notification where the app may show one, and a Toast in the window where it may not.
- `rustryx::primitives::single_instance` keeps one instance of the app per user: a second start hands its command line to the running one and ends.

LAM ASM's Windows app is the worked example. `examples/lam-asm/src/desktop.rs` rebuilds its Go tray and alerts (`connector/cmd/lamasm-desktop`: `tray.go`, `alerts.go`), and `examples/lam-asm/tests/desktop.rs` tests them.

## The tray icon

```rust
use gpui::{TrayEvent, TrayIcon, TrayMenuItem};

cx.set_tray_icon(
    TrayIcon::new(image)                          // a TrayIconImage: straight RGBA, or a PNG/ICO
        .tooltip("LAM ASM: 2 of 2 accounts connected")
        .menu([
            TrayMenuItem::action("open", "Open LAM ASM"),
            TrayMenuItem::action("dashboard", "Open dashboard"),
            TrayMenuItem::separator(),
            TrayMenuItem::action("notifications", "Notifications").checked(true),
            TrayMenuItem::action("quit", "Quit"),
        ]),
)?;                                               // Err where there is no tray
cx.on_tray_event(|event, cx| match event {
    TrayEvent::Click | TrayEvent::DoubleClick => show_window(cx),
    TrayEvent::MenuItem(id) => { /* match id.as_ref() */ }
});
```

- **Changing it.** Call `set_tray_icon` again, or `update_tray_icon(|icon| ..)`. An icon equal to the one shown reaches no platform, and a changed one passes on only what changed. Use this for a new status colour, a new tooltip or a ticked item.
- **Removing it.** Call `remove_tray_icon`. `tray_icon()` returns the icon now shown, and `tray_icon_supported()` says whether the platform has a tray.
- **Menus.** `TrayMenuItem::action(id, label)` makes an item; it can be `.enabled(false)`, or `.checked(bool)` for a check item. There are also `separator()` and `submenu(label, items)`. A choice reports `TrayEvent::MenuItem(id)` on the main thread.
- **Windows.** The icon sits in the taskbar's notification area. Right click or the menu key opens the menu. The icon comes back after Explorer restarts, and an app started at sign-in retries until the taskbar is up.
- **macOS.** The icon is an `NSStatusItem` in the menu bar, 18 points high. A right click or Control-click opens its menu. An app that lives only in the menu bar can drop its Dock icon with `cx.set_activation_policy(ActivationPolicy::Accessory)`.
- **Linux.** The icon is a StatusNotifierItem, with its menu over `com.canonical.dbusmenu`. It shows only where a StatusNotifierItem host runs: KDE Plasma and most panels have one, and GNOME needs the AppIndicator extension. Old XEmbed trays aren't supported, and there are no double clicks.
- **The web.** There is no tray, and `tray_icon_supported()` is false. Put the desktop code behind `#[cfg(not(target_family = "wasm"))]`, as the example's `desktop` module is.

## The tray's picture

```rust
use rustryx::icons::tray::{StatusBadge, TrayPicture, TRAY_SIZES};
use rustryx::theme::Appearance;

let (theme, _) = rustryx::theme::active(cx);
let t = theme.tokens(Appearance::Dark);           // LAM ASM is dark, as is Windows' taskbar
let image = TrayPicture::svg(LOGO_SVG.as_bytes()) // the app's logo, in its own colours
    .status_badge(StatusBadge::new(t.color.success).diameter(0.36))
    .tray_image(2.0)?;                            // this platform's tray size at 2x
```

- **Sources.**
  - `TrayPicture::svg(bytes)` takes any SVG. It is fitted to the square and centred.
  - `TrayPicture::icon(name)` takes an embedded icon: an asset path (what a theme's icon map gives), a core icon's name (`warning`) or a Lucide name (`triangle-alert`). These icons draw in `currentColor`, so give them `.tint(color)`; white or black suits a taskbar.
- **The status colour.** `.badge(color)` puts a dot in the bottom-right corner. It is cut out of the picture, so it reads on a light or a dark taskbar.
  - `StatusBadge` can paint the gap instead of cutting it out (`.ring(color)`), move the dot (`.corner(..)`) or resize it (`.diameter(share)`; the default is 0.44, LAM ASM's is 0.36).
  - `.tint(color)` paints the whole shape in one colour instead.
  - Use the theme's tokens: `t.color.success` (green, running), `t.color.warning` (amber, attention) and `t.color.error` (red, a problem).
  - Colour isn't enough on its own (WCAG 1.4.1). The tooltip names the state in words.
- **Sizes.** `TRAY_SIZES` is 16, 20, 24 and 32 pixels, Windows' small icon at 100, 125, 150 and 200 percent. `render(size, scale)` draws one, and `render_all()` draws all eight (the four sizes at 1x and 2x) for an installer's `.ico`.
  - GPUI scales whatever picture it is given to the tray's real size: on Windows that is the small icon at the system's DPI, and on macOS it is 18 points.
  - `tray_image(scale)` renders at `platform_tray_size()` (16 on Windows, 18 on macOS, 22 on Linux) times the scale. Pass 2.0 when the display's scale isn't known.

## Hiding to the tray

While a tray icon shows, GPUI's `QuitMode::Default` keeps the app running after its last window closes. (Without a tray icon, the app quits with its last window on Windows and Linux.) So the window's close button hides the app in the tray:

- **Keep the view.** Keep the window's root view (its `Entity`) so the app's state survives the window. A click on the icon then opens a window on the same view: `cx.open_window(options, move |_, _| view.clone()).detach_and_log_err(cx)`. Window creation is asynchronous since the GPUI of Rustryx 0.4: `open_window` returns a task, the window exists once it has run, and dropping the task before then cancels the window. If a window is already open, bring it forward with `window.activate_window()` and `cx.activate(true)`.
  - The example keeps the first view of the app's type (`desktop::install_with`, through `cx.observe_new`), however its window opened.
- **Quit.** Quit from the menu with `cx.quit()`; quitting removes the icon.
- **Keeping the window instead.** To hide without closing (for example, minimizing), return `false` from `window.on_window_should_close`. Closing the window frees its GPU resources, so a tray app usually closes it.

## Notifications

GPUI's own call shows a desktop notification:

```rust
let tag = cx.show_notification("FTMO-01 stopped reporting", "Check its MetaTrader terminal.",
    [SystemNotificationAction { id: "open".into(), label: "Open LAM ASM".into() }],
    |action, cx| { /* None: the body was clicked; Some(id): a button */ });
cx.dismiss_system_notification(&tag).detach();   // takes it back
```

- **Clicks.** Each notification calls its own callback once. A click that has no callback goes to `cx.on_system_notification_response`: one from an earlier run, or one older than the last 100 notifications. Register that handler at start-up.
- **Permission.** `cx.request_notification_permission()` resolves to `Granted`, `Denied` or `Unsupported`.

Rustryx's alert wraps all of this in one call:

```rust
use rustryx::primitives::notify::{Alert, Delivery, notify};

let handle = notify(
    Alert::new("LAM ASM is not running", "Open LAM ASM and press Restart connector.")
        .action("open", "Open LAM ASM")
        .urgent(true),                            // as a Toast: an error toast that stays
    cx,
    |_response, cx| show_window(cx),              // at most once: None (the body) or Some(id)
);
handle.delivered();                               // Pending, System(tag), InApp(window), Nowhere
handle.dismiss(cx);
```

- **`Delivery::Auto`**, the default, shows a desktop notification when the platform answers `Granted`. Otherwise it shows a Toast in the active window, or in the app's first window. With no window, the alert goes `Nowhere`.
- **`Delivery::InApp`** always shows a Toast. **`Delivery::System`** shows only the desktop notification, or nothing.
- **The Toast.** It shows the title over the body, with a button per action at its end. The window must render a `ToastViewport`. `rustryx::init` installs it as the in-app presenter (`rustryx_components::overlay::init_alert_toasts`); an app can install its own with `notify::set_in_app_presenter`.
- **Permission.** `notify::request_permission(cx)` asks the platform and keeps the answer, which `notify::permission(cx)` returns (a Settings page can show it).

| Platform | Desktop notifications |
|---|---|
| Windows | Toasts, with the actions as buttons. The app needs an identity (below). Focus Assist (Do not disturb) holds toasts by its automatic rules, which are on by default while a game plays: they wait in the notification center. Permission is the app's switch in Settings > Notifications. |
| macOS | `UNUserNotificationCenter`, inside an app bundle only: outside one, permission is `Unsupported` and the alert becomes a Toast. The first request asks the person. |
| Linux | `org.freedesktop.Notifications`. Permission means a notification server answered. The identity's name labels the notification. |
| Web | The Notification API, for page notifications. They have no action buttons; only a click on the body reports. Auto never asks, because browsers allow the question only inside a click's handler. Call `notify::request_permission` from a click (a Settings switch); until the person grants it, alerts are Toasts. |

## Windows: the app's identity and the notification activator

- **The identity.** Call `cx.set_app_identity("Company.Product", "Product")` once, early, before the window opens.
  - It sets the process's AppUserModelID, which groups the taskbar button and names the toasts.
  - An unpackaged app without one shows no toasts at all.
  - Windows keeps notification settings per AppUserModelID. An app that replaces an older one (LAM ASM's Rust app replacing its Go app, whose ID is `LAM ASM`) should keep the old ID, so the person's settings carry over.
- **The activator.** Without one, a toast's click reaches the app only while the toast's popup is up and the app runs. With one, a click in the notification center, or after the app quit, also reaches it. The installer registers it (or the app does at each start, which is cheap), before `set_app_identity`:

```rust
#[cfg(target_os = "windows")]
rustryx::gpui_platform::register_notification_activation(&rustryx::gpui_platform::NotificationActivation {
    app_identifier: "LAM ASM".into(),      // the identity's identifier
    display_name: "LAM ASM".into(),
    icon: Some(icon_png_path),             // an absolute .png or .ico path for its toasts
    executable: None,                      // the running program
})?;
```

- **What it writes.** It writes this user's registry (`HKCU`, so no administrator is needed, which matches LAM ASM's per-user install):
  - `Software\Classes\AppUserModelId\<identifier>`, with `DisplayName`, `IconUri` and `CustomActivator`;
  - `Software\Classes\CLSID\{clsid}\LocalServer32`, set to `"<exe>" --gpui-notification-activated`.
  - The CLSID is the version-5 UUID of the identifier (`notification_activator_clsid`). The uninstaller calls `unregister_notification_activation(identifier)`.
- **Starting from a click.** When the app isn't running, Windows starts it with `--gpui-notification-activated -Embedding`.
  - Start as usual: set the identity, register `on_system_notification_response` early, and handle the click it reports. LAM ASM opens its window.
  - Treat the two arguments as an ordinary start. Rustryx's headless argument parser ignores them.
- **Packaged apps.** An MSIX app declares its activator in its manifest and registers nothing.

## One instance per user

An app that is started again (from the Start menu, a shortcut or the taskbar) should bring its running window forward rather than start a second copy. `rustryx::primitives::single_instance` does this; LAM ASM's Go app has it from Wails (`SingleInstanceLock`).

```rust
use rustryx::primitives::single_instance::{self, Claim};

fn main() {
    // First thing, before the platform starts and before anything shows.
    let instance = match single_instance::claim("Company.Product") {
        Claim::Primary(instance) => instance,
        Claim::Secondary => return,                // the running instance has this start now
    };
    rustryx::gpui_platform::application().run(move |cx| {
        instance.listen(cx, |launch, cx| {        // each later start, on the main thread
            if let Some(path) = launch.value_of("--route") { /* open that page */ }
            show_window(cx);                       // bring it forward, or open it from the tray
        });
        // ... open the window
    });
}
```

- **What is handed over.** A `Launch`: the later start's arguments (without the program's name) and its working directory. `launch.value_of("--route")` reads `--route /x` or `--route=/x`, and `launch.has("--tray")` a switch. Starts that arrive while the first instance is still starting wait, and come in order once it listens.
- **The id.** One per app, the same in every version; the app's identity (`Company.Product`) is a good one. Each user has their own instance, and on Windows each sign-in session too (a Remote Desktop session runs its own).
- **Windows.** A named pipe per user and session is both the lock and the line: `\\.\pipe\rustryx-single-instance.<id>.<SID>.<session>`.
  - Only the first start can create it (`FILE_FLAG_FIRST_PIPE_INSTANCE`). It admits this user and nobody over the network, as LAM ASM's connector pipe does.
  - A later start checks that the pipe's server runs as the same user in the same session, then calls `AllowSetForegroundWindow` for it. Windows lets the program the person just started take the foreground, and that right passes to the running instance, whose `activate_window` then brings it forward.
  - The lock goes with the process, however it ends.
- **macOS and Linux.** A lock file (`flock`) and a Unix socket beside it, in `$XDG_RUNTIME_DIR` on Linux and the per-user `$TMPDIR` on macOS.
  - On macOS an app bundle started from the Finder or the Dock is single already: a second open goes to `cx.on_reopen`. The socket covers a binary started directly.
  - On Wayland the compositor decides whether a window may take the focus.
- **The web.** There is nothing to claim: `claim` returns a primary whose `listen` does nothing.
- **When the running instance can't be told** within 5 seconds (it hangs, or another user's process holds the name), the start runs on its own rather than not at all. `instance.is_single()` is false then, and `instance.unavailable()` says why.
- **Idle.** A thread waits on the pipe or socket and runs only when a start arrives.
- **Notifications.** A toast's click while the app runs reaches the app's activator, not a new process. If Windows does start one (`--gpui-notification-activated`), it hands over like any start: show the window.
- **Headless and off-screen runs.** Claim after the headless switches (`--snap` is a tool, not the app). Give an off-screen run an id of its own, so a measurement neither hands over to the app the person has open nor takes its starts (the example's `desktop::instance_id`). Never activate a window nobody sees: GPUI's activation on Windows presses Alt, which reaches the app in front.

## macOS and Linux

- **macOS:**
  - Ship an app bundle with a bundle identifier, signed for distribution; notifications work only inside one.
  - The status item needs nothing more.
  - Apps already keep running without windows (`QuitMode::Default` is explicit there).
  - A menu-bar-only app sets `ActivationPolicy::Accessory`.
- **Linux:**
  - The tray needs a StatusNotifierItem host on the session bus, and notifications need a notification server.
  - Install a `.desktop` file and an icon so the desktop names and shows the app.
  - Without a session bus there is neither.

## The web

- **No tray.** Keep the tray code out of the wasm build.
- **Alerts are Toasts in the page** until the person grants page notifications from a click. Page notifications show only while the page is open.
- **Web Push** reaches a person whose tab is closed. It goes through the PWA's service worker (`rustryx_primitives::web_push`, with the host page template in `tools/web-template`; `rustryx web serve` serves an app with it, `cargo xtask web --app <example>` an example here):
  - `web_push::subscribe(VAPID_PUBLIC_KEY)` asks for permission (call it from a click) and subscribes through the service worker's `PushManager`.
  - The app sends the subscription's JSON to its server, which pushes to the endpoint.
  - The service worker shows each push as a notification, and a click focuses the app.
  - LAM ASM's server would push the same alerts its Windows app raises.
- **The page shows a shell until the app has drawn.** The template's page paints plain HTML and CSS at once, with the download's progress, and takes it away at the app's first frame.
  - Call `rustryx::primitives::web_start::announce_first_frame(window)` in `open_window`'s build closure. It is the event the page waits for, and it does nothing natively.
  - Give the app its own frame as `web/shell.html` (`examples/lam-asm/web/shell.html`), with elements `#fill` (the bar) and `#status` (the text); without one the page shows the icon, the name and a bar.
  - `node tools/web-load.mjs --serve target/web/<app> --network fast4g --cpu 4` measures the load: first paint, interactive (that first frame), bytes, and the repeat visit.
  - `node tools/browser-check.mjs --host target/web/<app> --init tools/checks/first-frame-init.js --steps tools/checks/first-frame.json --no-console-errors --out page.png` fails unless the app draws its first frame with no panic, exception or console error, and keeps a picture of the page (`cargo xtask outside-app --web` runs it on the starter app).
  - `?diag` in the address shows a readout in a corner, for testing on a device: the context the app drew with and the GPU adapter, the module, the screen, the load marks, the frames of the last 10 s and what they cost, the memory, the battery and the time since load. Copy takes it as text, and a tap folds it (`tools/web-template/diag.js`). Without `diag` the page fetches and runs none of it.
- **On real devices:** `rustryx web deploy --scope <team> --preview` publishes the app's release web build to Vercel (the project is the package's name, or `--project <name>`), as `cargo xtask deploy --app <example> --preview --scope <team>` publishes an example to `rustryx-<example>`. `.wasm` is served as `application/wasm`, and the page and the service worker are revalidated on every load, so a phone takes a new version on its next load. `--no-deploy` assembles `target/site/<project>` and lists it.
- **The app's server on the same site** (`web/app.json`):
  - `"network_only": ["/api", "/auth", "/ws"]` lists the paths under the app's base that the service worker leaves to the network. It never answers them from its cache or keeps them, and a page there gets no offline fallback, so a download that fails fails. It also keeps no response marked `no-store` or `private`, on any path.
  - `"dev_proxy": {"target": "http://127.0.0.1:8787", "paths": ["/api", "/ws"]}` makes `rustryx web serve` (and `cargo xtask web --app <example>`) forward those paths to the backend running locally (`wrangler dev`'s address by default): every method with its headers, its body and the page's own `Host` (so a backend that checks `Origin` against `Host` sees one site, as when deployed; `"change_host": true` or `--proxy-change-host` sends the target's, the page's in `X-Forwarded-Host`), answers streamed, WebSockets passed through. `--proxy <url>` names another target and `--no-proxy` turns it off.
- **Keep the browser build small** when the app links crates of its own: `node tools/wasm-guard.mjs --package <pkg>` fails when one brings back a regex engine, jiff's zone database, `icu_datetime`, the SVG renderer or a PNG decoder. It says why each is out, what to use instead (`rustryx_regex`, `rustryx_intl`) and who pulls it in. Add `--no-default-features --webgpu-only` for a WebGPU-only module, which must not link naga, wgpu-core or wgpu-hal.

### An app's browser build: `rustryx web`

The `rustryx` CLI builds an app in any repository as `cargo xtask web --app <example>` builds this repository's examples: both run `crates/rustryx-web`, and the template's files are compiled into the CLI, so it needs no checkout. Install it from the tag the app pins (`cargo install --locked --git https://github.com/lukasgeciauskas/rustryx --tag <tag> rustryx-cli`), or run it from a checkout at that tag (`cargo run -q -p rustryx-cli -- web build --manifest-path ../my-app/Cargo.toml`).

- `rustryx web build [--release] [--split|--no-split] [--manifest-path <Cargo.toml>] [--out <dir>]`, in the app's directory: `cargo rustc` for `wasm32-unknown-unknown` (the `wasm-release` profile with `--release`), wasm-bindgen, the splitter when `app.json` asks, `wasm-opt -O1` when Binaryen is installed (on `PATH`, or `WASM_OPT`), then the page. Into `<target>/web/<package>` (`CARGO_TARGET_DIR` is honoured). Also `--page-only` (the page again, no build), `--features <a,b>` and `--without <feature>`.
- `rustryx web serve` takes the same options and `--port`, `--proxy <url>`, `--proxy-paths /a,/b` and `--no-proxy`; `rustryx web deploy` takes `--scope`, `--preview`, `--no-deploy` and `--project`. `rustryx web help` lists them.
- **wasm-bindgen:** the CLI must be the version of the wasm-bindgen library in the app's `Cargo.lock` (Rustryx pins it exactly). The build checks before it starts, and says which version to install when they differ.
- **Cargo runs in the app's workspace** on the toolchain its `rust-toolchain.toml` names. An app whose workspace has no `[profile.wasm-release]` gets Rustryx's settings through `--config` (`rustryx new` copies the section).
- **GPUI's WebGL prewarm files** (fork patch R67) come from gpui_wgpu's `web/` folder in the app's own `cargo metadata`, so they match the GPUI the app builds with.

`web/app.json`, beside the app's `Cargo.toml` (`examples/lam-asm/web/app.json` uses every field):

| Field | What it does |
|---|---|
| `name`, `short_name`, `description`, `lang` | The page's title, the installed app's names, its language |
| `theme_color`, `background_color`, `accent`, `color_scheme` | The browser's bar, the page and shell behind the app, the download's bar, `"dark"` or `"light"` |
| `package`, `bin` | The package and binary to build; by default the manifest's package and its one binary |
| `features` | The app's features every browser build turns on (`["browser-text"]`) |
| `webgpu_module` | `true`: a release build also makes a WebGPU-only module, built without default features, which the page loads where the browser has an adapter |
| `split` | `true`: a release build splits the pages the app marks (its `split` feature, `wasm_split::lazy_loader!`) into lazy parts. The split points must be in a library crate, the app a library with a thin binary as `examples/lam-asm` is: in a binary crate the splitter moves nothing (every part a few hundred bytes) |
| `fonts`, `fonts_later` | Font files, as paths from the app's folder, fetched beside the module and when the app asks (`rustryx::primitives::web_start`) |
| `network_only` | The paths the service worker leaves to the network (above) |
| `dev_proxy` | What `rustryx web serve` forwards to the app's backend (above) |

The app's own `web/shell.html` replaces the template's shell, and its `web/icons/` the template's icons (`icon.svg`, `icon-192.png`, `icon-512.png`, `maskable-512.png`).

### From another repository: the Node tools

The headless tools need only Node 22 or later and, for the browser ones, Chrome. Run them from a Rustryx checkout at the app's tag, or copy them into the app's repository, keeping `static-host.mjs` beside the tools that import it and `wasm-size.mjs` beside `wasm-guard.mjs`. Paths they take are from the directory they run in, so run them in the app's directory:

| Tool | In an app's directory |
|---|---|
| `browser-check.mjs` | `node ../rustryx/tools/browser-check.mjs --host target/web/<package> --init ../rustryx/tools/checks/first-frame-init.js --steps ../rustryx/tools/checks/first-frame.json --no-console-errors --out page.png`: the page in headless Chrome, as a static host serves it; fails on a panic, an exception or a console error. The other kept checks in `tools/checks/` drive the LAM ASM example's pages |
| `web-load.mjs` | `node ../rustryx/tools/web-load.mjs --serve target/web/<package> --network fast4g --cpu 4`: first paint, the app's first frame, bytes, the repeat visit; `--max-interactive` and the like make budgets |
| `wasm-guard.mjs` | `node ../rustryx/tools/wasm-guard.mjs --package <package>` (`--manifest-path` from elsewhere): `cargo tree` of the app's own workspace for wasm32; `--max-brotli <bytes> --module <file>` adds a size budget |
| `wasm-size.mjs` | `node ../rustryx/tools/wasm-size.mjs target/wasm32-unknown-unknown/wasm-release/<bin>.wasm --map target/wasm32-unknown-unknown/wasm-release/<bin>.map --compressed`: Rustryx's crates one by one, the app's as `other crates: <crate>` |
| `static-host.mjs` | A module, not a command: the static host the others serve a build with (brotli, ETags, a route is the page) |
| `push-test.mjs` | `node ../rustryx/tools/push-test.mjs keys`, then `send --sub <subscription>`: a VAPID key pair (`target/push-test/vapid.json`) and one push, encrypted and signed |
| `push-check.mjs` | `node ../rustryx/tools/push-check.mjs --dir target/web/<package> --path '/?vapid={vapid}#/settings'`: the Web Push test end to end, for an app with the LAM ASM example's push test (its button labels; `--path` opens the page that has it) |

## What Rustryx leaves to the app

- **Starting at sign-in.** On Windows, LAM ASM's installer adds a `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value (or a Startup shortcut). macOS uses a login item (`SMAppService`), and Linux uses `~/.config/autostart/<app>.desktop`. Start into the tray with no window through an argument of the app's own (LAM ASM's `--tray`).
- **No console window on Windows.** A console program opens a console window when started from Explorer, and starts about 20 ms later (Windows starts its console first). Build the release app as a desktop program, as the example does: `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]`. A headless run started from a console can attach to it (`AttachConsole(ATTACH_PARENT_PROCESS)`) to print there; a shell that captures the output (Git Bash, CI) needs nothing.
- **The alert policy.** The app decides which events alert and when. `alerts.go` waits for three failed checks, for 90 seconds of an account not reporting, and for 2 minutes offline. It says when things recover, and it keeps the Notifications setting.
- **The rest of the installer.** That covers shortcuts, the activator's registration and the uninstaller.

## Testing without showing anything

GPUI's test platform records instead of showing. Test tray and notification code only there: the real platform would put an icon or a toast on the screen. Never call `register_notification_activation` from a test, because it writes the registry.

- **One instance.** The lock needs no window: `cargo test -p rustryx-primitives single_instance` starts the test binary again as the second start, and `cargo test -p rustryx-lam-asm-example --test single_instance` holds the example's off-screen id and starts the example's binary, which hands over and ends before anything opens. `desktop::second_launch` is tested on the test platform (`tests/desktop.rs`).

- **The tray.** `cx.tray_icon()` is the icon shown, `tray_icon_history()` lists every change, and `simulate_tray_event(TrayEvent::MenuItem(id))` makes a choice. `set_tray_supported(false)` takes the tray away.
- **Notifications.** `shown_system_notifications()`, `delivered_system_notifications()` and `dismissed_system_notifications()` list them. `simulate_system_notification_response(..)` clicks one. `set_notification_permission(..)` sets the answer, and `notification_permission_requests()` counts the questions. Like Windows, the test platform records notifications only after `set_app_identity`.
- **The rest.** `quit_requests()`, `opened_url()` and `app_identity()`.

`cargo test -p rustryx-lam-asm-example --test desktop` runs the example's tests, `cargo test -p rustryx-primitives notify` the alert's, `cargo test -p rustryx-components-core alert_toast` its Toast's, and `cargo test -p rustryx-icons tray` the picture's pixel checks.

## LAM ASM, from Go to Rust

| `lamasm-desktop` (Go) | Rust (`examples/lam-asm/src/desktop.rs`) |
|---|---|
| `trayIcon(state)`: a 32-pixel ring, an L and a status dot, as an `.ico` | `TrayPicture::svg(LOGO_SVG).status_badge(..)` in the theme's success, warning or error colour |
| `setTray(state, tip)`, only when changed | `desktop::report(TrayState::..)`; `set_tray_icon` passes on only changes |
| `systray`'s Open LAM ASM, Open dashboard, Close the window | `TrayMenuItem`s: Open LAM ASM, Open dashboard, Notifications, Quit (plus the example's Simulate) |
| `SetOnClick`: show the window | `TrayEvent::Click`: `desktop::show_window` |
| the window closing to the tray | `QuitMode::Default` with a tray icon; the view is kept |
| `options.SingleInstanceLock` with `OnSecondInstanceLaunch: a.secondInstance` (show the window) | `single_instance::claim(&desktop::instance_id(..))` in `main`, then `listen` with `desktop::second_launch` |
| `toast.SetAppData` (AppID, GUID, activation exe, icon) | `register_notification_activation` and `set_app_identity` (`desktop::start`) |
| `toast.SetActivationCallback`: show the window | `notify`'s response callback (and `on_system_notification_response` after a restart) |
| `alerter.notify` with `AppSettings().Alerts` | `notify(Alert::new(..))`, gated by the Notifications check item |
