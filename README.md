<img src="src-tauri/icons/128x128@2x.png" width="128" height="128" alt="HD Live Reel app icon: a pixel-art floating island with an autumn mountain, a snowy blue mountain and a river falling off its edge">

# HD Live Reel

A Live Photo is a tiny video with real sound, but most people only ever see the still. HD Live Reel stitches a trip's worth of them into one short video, all on your Mac.

## Demo

A one-minute walkthrough: pick a day from the iPhone, let AI choose the shots, add a title and a filter, export.

https://github.com/user-attachments/assets/bc3bb1f5-7fea-405b-acb8-a603cebc2cc3

## Features

- Pick Live Photos and videos from a USB-connected iPhone or Finder, and let on-device AI narrow the ticked ones to a reel's worth, with a reason and a score for each shot
- Keep each clip's original sound, loudness-matched, at a level you set, mute any clip, and mix in an optional music track
- Trim, reorder and replace clips; add a styled opening title, captions, a signature watermark, colour filters and transitions
- Preview from the same FFmpeg pipeline as the export, with the clips on a timeline; export a 9:16 MP4 that WeChat plays directly
- One reel at a time, starting from your favourite look kept as the default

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
3. Arrange: the timeline under the preview shows each clip as wide as its length, and the grid on the left (⌃⌘S hides it) shows them as pictures. Drag a clip in either, or press ⌥← / ⌥→, to move it.
4. Edit: pick a clip to trim, caption, mute or replace it on the settings panel's Clip page. The Text page sets the opening title and the caption style; the other pages set the filter, transition, Live Photo speed, watermark and music.
5. Export from the settings panel's Export page (⌘E opens it), which also names the file and picks its folder. Reels are saved to `~/Movies/HD Live Reel/` by default.
6. Start the next trip with File › New Reel (⌘N), or delete the reel with the trash button above the clips (⇧⌘⌫); both clear it and return to the start page. Until the next reel gets its first clips, Restore on the start page brings the cleared one back. The original photos and exported videos stay.

In the iPhone's Photos settings, set Transfer to Mac or PC to Keep Originals, or photos arrive as JPG. Also choose Download and Keep Originals: with Optimize iPhone Storage on, photos whose originals are only in iCloud don't show up over the cable.

For development, run it from source instead:

```bash
pnpm tauri dev
```

The development and installed apps share their reel and cache, so quit one before opening the other.

## License

MIT
