<img src="src-tauri/icons/128x128@2x.png" width="128" height="128" alt="HD Live Reel app icon: a pixel-art floating island with an autumn mountain, a snowy blue mountain and a river falling off its edge">

# HD Live Reel

A macOS app that stitches iPhone Live Photos into one video.

## Demo

A one-minute walkthrough: pick a day from the iPhone, let AI choose the shots, add a title and a filter, export.

https://github.com/user-attachments/assets/bc3bb1f5-7fea-405b-acb8-a603cebc2cc3

## Features

- Pick Live Photos and videos from a USB-connected iPhone, or drag them in from Finder
- Tick photos, a whole day or scene at a time, and let on-device AI narrow them to a reel's worth, skipping Live Photos too short to show, with a reason and a score for each shot
- Keep each clip's original sound, loudness-matched, at a level you set, with an optional music track mixed in
- Trim, reorder and replace clips; add a styled opening title, captions on single clips, a signature watermark, colour filters and transitions (dissolve, dip to black, push, zoom and more)
- Keep every trip as its own project and reopen an earlier one from the File menu to change and export it again
- Keep the look you like (title style, filter, transition, watermark, volumes) as your own default, so new projects start from it
- Preview from the same FFmpeg pipeline as the export, with the clips on a timeline; export a 9:16 MP4 that WeChat plays directly

## Tech Stack

- App shell: Tauri 2
- Frontend: React, TypeScript, StyleX
- Core: Rust (project files, FFmpeg command building, AI selection)
- Photo access: Swift command-line helper (ImageCaptureCore, Vision)
- Video: FFmpeg with libzimg, bundled as a sidecar

## Getting Started

### Prerequisites

- macOS 15 or later on Apple silicon
- Xcode (for the Swift helper)
- Node.js 22+ with pnpm (`corepack enable pnpm`)
- Rust (stable, via [rustup](https://rustup.rs))

### Installation

```bash
git clone https://github.com/Hongda-OSU/hd-live-reel.git
cd hd-live-reel
pnpm install
./scripts/fetch-ffmpeg.sh
```

## Usage

Build the app and copy it to Applications:

```bash
pnpm tauri build
ditto "src-tauri/target/release/bundle/macos/HD Live Reel.app" "/Applications/HD Live Reel.app"
```

The bundle is ad-hoc signed, so it opens on the Mac that built it. To make a reel:

1. Connect the iPhone with a cable and unlock it, or skip this and drag videos and Live Photos in from Finder.
2. Add photos: tick a day or scene, optionally let AI pick from the ticked ones, then add them after the selected clip or at the end.
3. The timeline under the preview holds the clips in order, each as wide as its length; the grid on the left (⌃⌘S hides it) shows them as pictures for finding one. Drag a clip in either (or press ⌥← / ⌥→) to move it; pick one to trim, caption or replace it on the settings panel's Clip page. The Text page sets the opening title and the look it shares with every caption; the others set the filter, transition, watermark and music.
4. Export from the settings panel's Export page (⌘E opens it), which also names the file and picks its folder. Reels are saved to `~/Movies/HD Live Reel/` by default.
5. Start the next trip with File › New Reel (⌘N); earlier ones stay under File › Open Recent Reel, newest trip first. The trash button above the clips (⇧⌘⌫) deletes the open project; the original photos and exported videos stay.

In the iPhone's Photos settings, set Transfer to Mac or PC to Keep Originals, or photos arrive as JPG. Also choose Download and Keep Originals: with Optimize iPhone Storage on, photos whose originals are only in iCloud don't show up over the cable.

For development, run it from source instead:

```bash
pnpm tauri dev
```

The development and installed apps share their projects and cache, so quit one before opening the other.

## License

MIT
