# hd-live-reel

Personal macOS desktop app that stitches iPhone Live Photos into one MP4 with original sound, a title, captions and filters.

## Stack

- Tauri 2; frontend React + TypeScript (Vite) with StyleX (`src/`)
- Core: Rust (`src-tauri/`) — project JSON, FFmpeg command building, AI selection
- Photos: Swift CLI (`photos-helper/`): ImageCaptureCore over USB, Vision scores, JSON out
- Video: FFmpeg + ffprobe with libzimg as Tauri sidecars (`binaries/`)
- Package manager: **pnpm**
- macOS 15+ only, all processing local; no cloud, login or database

## Commands

- Install JS deps: `pnpm install`
- Fetch FFmpeg sidecar: `./scripts/fetch-ffmpeg.sh`
- Run the app: `pnpm tauri dev`
- Build the `.app`: `pnpm tauri build`
- All checks (types, ESLint, Prettier, rustfmt, clippy, swift-format): `pnpm check`
- Format everything: `pnpm format`
- Rust tests: `cargo test --manifest-path src-tauri/Cargo.toml`
- Personal-media tests (`baseline`, `ai_select`; env vars in each file): `cargo test --manifest-path src-tauri/Cargo.toml --test <name> -- --ignored`
- Swift helper: `pnpm helper` (`tauri dev`/`build` run it), then `./binaries/photos-helper-aarch64-apple-darwin list`

## Rules

- Preview and export use the same FFmpeg filter graph built from `project.json`; only resolution (the preview reads 720p copies of the intermediates) and encoder speed differ. Never emulate filters in CSS/WebGL.
- Originals are read-only. Intermediates go in `~/Library/Caches/<App>/` (macOS may clear it; opening a project rebuilds them); our only copies (iPhone downloads, music) in `~/Library/Application Support/<App>/`, deleted only once no project file uses them.
- Normalize every clip on import to 30 fps, BT.709 SDR, stereo 48 kHz, keeping its shape; compose fits it to the output frame.
- Lay out title, caption and watermark text in a frontend Canvas and overlay it as a transparent PNG. Do not use FFmpeg `drawtext`.
- Rust owns timing and frame sizes (`Composition::length`, `Segment::length`, `joins`, `clip_windows`, `SCENE_GAP`, `Shape::size`); `playedLength`, `clipSpans`, `joins`, `FRAME` and `FPS` in `src/project.ts` and `src/scenes.ts` mirror it.
- Style components with StyleX; colours and sizes come from `src/tokens.stylex.ts`. Only document-level resets go in `src/global.css`.
- `src/ui/` holds generic controls that know nothing about Live Photos or projects; app-specific components go in `src/components/`, hooks in `src/hooks/`.
- Never commit photos or videos (they carry GPS data); test media stays outside the repo.
- Ask before adding a dependency or changing the `project.json` schema. If a change touches more than three files, propose the approach first.
- Run `pnpm check` before every commit; never commit if it fails.
- After code changes, run the affected tests before saying it's done.
- Commits: Conventional Commits, atomic, subject and body lines ≤ 72 chars, body explains only why.
- When commands or config change, update `README.md` (English only) in the same commit.

## Gotchas

- `photos-helper` `list`, `download`, `thumbnails` and `durations` need a USB-connected, unlocked iPhone.
- Homebrew's default `ffmpeg` has no `zscale`; P3 → BT.709 and HDR → SDR need it.
- Live Photo MOVs are 0.7–2.9 s, 1920×1440, VFR, mono and very quiet (−40 to −59 LUFS).
- Live Photos are SDR (P3, 8-bit). Only regular iPhone videos are HDR (HLG) and need tone mapping.
- iPhone imports arriving as JPG or thumbnails: see README Usage.
- WebKit can stall seeks on a long-paused `<video>`; `usePlayback` reloads it when no frame draws within 0.7 s; keep it.
- "Invalid hook call" after adding a JS dependency: stale Vite cache; delete `node_modules/.vite`, restart `pnpm tauri dev`.
- Dev and installed apps share projects and cache; never run both.
- Watermark font `src/assets/fonts/keshilu-pen-crane.woff` holds only 鴻鵠誌達; new `MARK_TEXT` needs a new subset.

## Read these only when relevant (Notion MCP)

- Product spec (features, data model, risks): https://app.notion.com/p/3f060d3cf9f3812482e2d629faa4b62e
- Implementation plan and progress: https://app.notion.com/p/3f260d3cf9f381d6a391d52452e1b402
