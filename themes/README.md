# Spicetify "Text" Classic Theme for Rustify

A port for **Rustify 0.1.8** of the [Spicetify Text theme](https://github.com/spicetify/spicetify-themes/tree/master/text) (classic **Spotify** scheme with visible cover art).

## What This Fork Adds

- **CSS layout mode switch (`--rustify-layout: text`)**: hot-reload between the original Liquid Glass layout (`default`, omitted, or unknown value) and the flat monospaced Text layout (`text`) directly from `custom.css`.
- **Consistent monospaced typography**: prioritizes `JetBrains Mono` with system monospace fallback (`Cascadia Mono`, `Consolas`, etc.) shared across text measurement and rendering, with `14px` sizing, `1.22` line height, optical weight calibration on dark backgrounds, and vector icons preserved.
- **Titled 1 px frames**: independent `Pages`, `Library`, `Main`, and `Playing` panes (localized in Rustify's active UI language) with titles interrupting the top border and `#1ed760` active hover/focus borders.
- **Home with ASCII banner and square covers**: green `Rustify` ASCII banner, rectangular filter chips, and square `0px`-radius cover shelves with title and artist underneath.
- **Opaque framed playback bar**: `36x36` square cover art, centered transport controls, dashed green volume bar, and a full-width green progress bar with dual-contrast `elapsed / -remaining` timestamps.
- **Full navigation and overlays**: compact tracklists prioritizing title, artist, and duration; flat styling across Search, Browse, Library, Album, Artist, Playlist, Queue, Lyrics, Credits, context menus, and Settings.
- **Isolated testing profile**: supports `RUSTIFY_DATA_DIR` (isolates data and the Windows single-instance mutex) and `RUSTIFY_WINDOW_SIZE` (`WxH`).

## Activation and Rollback

1. Enable **Custom CSS (hot-reload)** in **Settings → Appearance**.
2. Copy [`themes/text-classic.css`](text-classic.css) to `%LOCALAPPDATA%\rustify\custom.css`.
3. Optional: install **JetBrains Mono** on Windows and restart Rustify for the exact reference typeface.
4. To switch back to the default Rustify layout live, change `--rustify-layout: text;` to `--rustify-layout: default;` (or remove the property).

## Supported CSS Variables in Text Mode

| Variable | Default | Purpose |
|---|---|---|
| `--rustify-layout` | `default` | `text` enables the Text layout; `default` or any other value uses the original layout. |
| `--bg-color` | `#121212` | Uniform window and pane background. |
| `--text-color` | `#ffffff` | Primary text color. |
| `--muted-color` | `#b3b3b3` | Secondary text and inactive icons. |
| `--accent` | `#1db954` | Primary accent and volume bar fill. |
| `--accent-active` | `#1ed760` | Active states, playing track, and progress bar fill. |
| `--banner` | `#1ed760` | ASCII banner and main page header titles. |
| `--border-inactive` | `#535353` | Resting 1 px frame borders. |
| `--border-active` | `#1ed760` | Hovered/focused frame borders and overlays. |
| `--header-color` | `#535353` | Frame titles along the top border. |
| `--highlight` | `#1a1a1a` | Hovered and selected row background. |

## Verification Screenshots

![Side-by-side comparison between Spicetify Text and this Rustify fork](../docs/screenshots/text-theme/comparison-sheet.png)

- Home before (`default`): [`home-before-default.png`](../docs/screenshots/text-theme/home-before-default.png)
- Home after (`text`): [`home-after-text.png`](../docs/screenshots/text-theme/home-after-text.png)
- Narrow window (`840x620`): [`narrow-window-text.png`](../docs/screenshots/text-theme/narrow-window-text.png)
- Playlist with active track: [`playlist-active-text.png`](../docs/screenshots/text-theme/playlist-active-text.png)
- Search, queue, and settings: [`search-text.png`](../docs/screenshots/text-theme/search-text.png) · [`queue-drawer-text.png`](../docs/screenshots/text-theme/queue-drawer-text.png) · [`settings-text.png`](../docs/screenshots/text-theme/settings-text.png)
