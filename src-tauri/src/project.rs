//! The editable state of one video: clips, title, filter, sound, output.
//! Saved as `project.json`-style files; the frontend owns the live copy and
//! hands it back here to persist.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Bump when the format changes, and migrate older files in `load`.
pub const VERSION: u32 = 1;

/// Slowest Live Photo speed; slower stretches their 15 fps tails into
/// visible stutter.
pub const LIVE_SPEED_MIN: f64 = 0.5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Project {
    pub version: u32,
    /// Shown in the toolbar; empty until the user names it.
    pub name: String,
    /// In playback order.
    pub clips: Vec<Clip>,
    pub title: Title,
    pub filter: Filter,
    pub audio: Audio,
    pub transition: Transition,
    /// How fast Live Photos play: 1 is as shot, 0.9 holds each a little
    /// longer. Videos always play as shot.
    pub live_speed: f64,
    pub selection: Selection,
    pub output: Output,
    pub watermark: Watermark,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: VERSION,
            name: String::new(),
            clips: Vec::new(),
            title: Title::default(),
            filter: Filter::default(),
            audio: Audio::default(),
            transition: Transition::default(),
            live_speed: 1.0,
            selection: Selection::default(),
            output: Output::default(),
            watermark: Watermark::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Library,
    Iphone,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClipKind {
    LivePhoto,
    Video,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub source: Source,
    pub kind: ClipKind,
    /// Where to fetch the original again: the Photos asset id, or the
    /// iPhone's "<folder>/<name>".
    #[serde(default)]
    pub asset_id: Option<String>,
    #[serde(default)]
    pub still_path: Option<PathBuf>,
    pub video_path: PathBuf,
    #[serde(default)]
    pub normalized_path: Option<PathBuf>,
    /// ISO 8601 capture time; the default sort order.
    #[serde(default)]
    pub taken_at: Option<String>,
    /// Untrimmed length of the normalized clip, in seconds.
    pub duration: f64,
    pub trim_start: f64,
    pub trim_end: f64,
    #[serde(default)]
    pub muted: bool,
    /// 0..1 along the axis that overflows the frame; 0.5 is centred.
    #[serde(default = "centre")]
    pub crop_offset: f64,
    #[serde(default)]
    pub ai_score: Option<f64>,
    #[serde(default)]
    pub ai_reason: Option<String>,
    /// Text shown over this clip, if any.
    #[serde(default)]
    pub caption: Option<Caption>,
}

fn centre() -> f64 {
    0.5
}

/// A line of text over one clip. Font, weight, colour and outline follow
/// the title, so captions match it without settings of their own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Caption {
    pub text: String,
    pub position: Position,
    /// Seconds on screen once the clip is fully in, running on into the
    /// clips after it until the next caption; `None` keeps it for the
    /// whole clip.
    pub show_for: Option<f64>,
    /// The laid-out text as a transparent PNG, rendered by the frontend.
    pub image: Option<PathBuf>,
}

impl Default for Caption {
    fn default() -> Self {
        Self {
            text: String::new(),
            position: Position::Bottom,
            show_for: None,
            image: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Position {
    Top,
    Center,
    Bottom,
}

/// Stroke weight of the title lines; the frontend maps it to font weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Weight {
    Light,
    Regular,
    Bold,
}

/// What keeps the title readable on bright or busy footage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextStyle {
    Outline,
    Shadow,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Title {
    pub text: String,
    pub subtitle: String,
    pub font: String,
    pub font_size: u32,
    pub color: String,
    pub position: Position,
    /// Space between title and subtitle, in pixels at 1080 wide.
    pub line_gap: f64,
    pub weight: Weight,
    pub text_style: TextStyle,
    /// Seconds on screen from the first frame.
    pub show_for: f64,
    /// Seconds of fade at the end of `show_for`; 0 cuts it off.
    pub fade_out: f64,
    /// The laid-out text as a transparent PNG, rendered by the frontend.
    pub text_image: Option<PathBuf>,
}

impl Default for Title {
    fn default() -> Self {
        Self {
            text: String::new(),
            subtitle: String::new(),
            font: "PingFang SC".into(),
            font_size: 72,
            color: "#ffffff".into(),
            position: Position::Center,
            line_gap: 18.0,
            weight: Weight::Regular,
            text_style: TextStyle::Outline,
            show_for: 1.0,
            fade_out: 0.0,
            text_image: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Preset {
    None,
    Forest,
    River,
    Golden,
    Sky,
    Court,
    City,
    Vapor,
    Mono,
    Autumn,
    Film,
    Airy,
    Vivid,
}

/// Values follow FFmpeg's `eq` filter: brightness is an offset around 0,
/// contrast and saturation are factors around 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Filter {
    pub preset: Preset,
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            preset: Preset::None,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AudioMode {
    Original,
    Music,
    Mix,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Audio {
    pub mode: AudioMode,
    pub music_path: Option<PathBuf>,
    pub music_volume: f64,
    pub original_volume: f64,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            mode: AudioMode::Original,
            music_path: None,
            music_volume: 1.0,
            original_volume: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransitionKind {
    None,
    /// A cross-dissolve; named before the other looks existed.
    Fade,
    Black,
    Gray,
    Push,
    PushUp,
    Zoom,
    Blur,
    Circle,
    Wipe,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Transition {
    #[serde(rename = "type")]
    pub kind: TransitionKind,
    pub duration: f64,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            kind: TransitionKind::None,
            duration: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SelectionMode {
    Manual,
    Ai,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Selection {
    pub mode: SelectionMode,
    pub target_seconds: f64,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            mode: SelectionMode::Manual,
            target_seconds: 40.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aspect {
    #[serde(rename = "9:16")]
    Portrait,
    /// The shape of an iPhone photo.
    #[serde(rename = "3:4")]
    Photo,
    #[serde(rename = "1:1")]
    Square,
    #[serde(rename = "16:9")]
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fill {
    Crop,
    Black,
    Blur,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Output {
    pub aspect: Aspect,
    pub fill: Fill,
    pub height: u32,
    /// Folder exports are saved in; `None` is the default under Movies.
    pub folder: Option<PathBuf>,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            aspect: Aspect::Portrait,
            // Full screen, like the reels this app is for: iPhone portraits
            // fill 9:16 as they are and landscape Live Photos crop well.
            // Blur suits 16:9, where a cropped portrait keeps a third of its
            // height; switching to it is a deliberate choice.
            fill: Fill::Crop,
            height: 1080,
            folder: None,
        }
    }
}

/// A line of text in one corner for the whole video; empty text means none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Watermark {
    pub text: String,
    pub position: Corner,
    /// Font size in pixels on the frame's 1080 short side.
    pub size: u32,
    /// 0 is invisible, 1 fully opaque.
    pub opacity: f64,
    /// How the frontend writes it; Rust only keeps it. Only `Pen` is drawn
    /// now; the rest stay so older files still load.
    pub style: MarkStyle,
    /// The laid-out text as a transparent PNG, rendered by the frontend.
    pub image: Option<PathBuf>,
}

impl Default for Watermark {
    fn default() -> Self {
        Self {
            text: "hd-live-reel".into(),
            position: Corner::BottomRight,
            size: 36,
            opacity: 0.7,
            style: MarkStyle::Pen,
            image: None,
        }
    }
}

/// The watermark's lettering; each names a font and how the text is set.
/// The app draws only `Pen`; the others are from when there was a choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MarkStyle {
    /// 刻石录钢笔鹤体, the name in Chinese (鴻鵠誌達) set top to bottom,
    /// as on the portfolio's front page.
    Pen,
    /// PingFang, as the app's name is spelled; the look before styles.
    Plain,
    /// Snell Roundhand, like a signature.
    Script,
    /// Didot italic.
    Italic,
    /// Avenir Next capitals, widely spaced.
    Spaced,
    /// Didot capitals, widely spaced, like end credits.
    Credits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Project {
    /// Rejects states the processing chain cannot render.
    pub fn validate(&self) -> Result<(), String> {
        for clip in &self.clips {
            let id = &clip.id;
            if !(0.0 <= clip.trim_start && clip.trim_start < clip.trim_end) {
                return Err(format!("{id}: trim start must be before trim end"));
            }
            if clip.trim_end > clip.duration + 1e-6 {
                return Err(format!("{id}: trim end is past the end of the clip"));
            }
            if !(0.0..=1.0).contains(&clip.crop_offset) {
                return Err(format!("{id}: crop offset must be between 0 and 1"));
            }
            if let Some(Caption {
                show_for: Some(seconds),
                ..
            }) = &clip.caption
            {
                if *seconds <= 0.0 {
                    return Err(format!("{id}: caption must show for a positive time"));
                }
            }
        }
        if self.title.show_for <= 0.0 || self.title.fade_out < 0.0 {
            return Err("title must show for a positive time".into());
        }
        if self.title.fade_out > self.title.show_for {
            return Err("title fade is longer than the time it is shown".into());
        }
        if self.transition.duration < 0.0 {
            return Err("transition cannot be negative".into());
        }
        if !(LIVE_SPEED_MIN..=1.0).contains(&self.live_speed) {
            return Err(format!(
                "Live Photo speed must be between {LIVE_SPEED_MIN} and 1"
            ));
        }
        if self.title.line_gap < 0.0 {
            return Err("title line gap cannot be negative".into());
        }
        if self.audio.music_volume < 0.0 || self.audio.original_volume < 0.0 {
            return Err("volumes cannot be negative".into());
        }
        if !(0.0..=1.0).contains(&self.watermark.opacity) || self.watermark.size == 0 {
            return Err("watermark needs a size and an opacity between 0 and 1".into());
        }
        Ok(())
    }
}

impl Project {
    /// Clears the paths of title, caption and watermark images whose files
    /// are gone (they live in the cache, which macOS may clear); the
    /// frontend draws a missing one again. Returns whether any changed.
    pub fn forget_missing_images(&mut self) -> bool {
        let images = [&mut self.title.text_image, &mut self.watermark.image]
            .into_iter()
            .chain(
                self.clips
                    .iter_mut()
                    .filter_map(|clip| clip.caption.as_mut().map(|caption| &mut caption.image)),
            );
        let mut changed = false;
        for image in images {
            if image.as_deref().is_some_and(|path| !path.is_file()) {
                *image = None;
                changed = true;
            }
        }
        changed
    }

    /// What a new project starts from when this one's settings are kept
    /// as the user's own: its looks, without its clips, words, music
    /// track, name or export folder.
    pub fn as_defaults(&self) -> Project {
        Project {
            title: Title {
                text: String::new(),
                subtitle: String::new(),
                text_image: None,
                ..self.title.clone()
            },
            filter: self.filter.clone(),
            audio: Audio {
                original_volume: self.audio.original_volume,
                music_volume: self.audio.music_volume,
                ..Audio::default()
            },
            transition: self.transition.clone(),
            live_speed: self.live_speed,
            output: Output {
                folder: None,
                ..self.output.clone()
            },
            watermark: Watermark {
                image: None,
                ..self.watermark.clone()
            },
            ..Project::default()
        }
    }

    /// Moves a watermark lettered in an older style to `Pen`, dropping its
    /// image so the frontend draws it again. Returns whether it changed.
    pub fn retire_old_mark(&mut self) -> bool {
        if self.watermark.style == MarkStyle::Pen {
            return false;
        }
        self.watermark.style = MarkStyle::Pen;
        self.watermark.image = None;
        true
    }
}

pub fn load(path: &Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let project: Project =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if project.version > VERSION {
        return Err(format!(
            "{} was saved by a newer version of the app",
            path.display()
        ));
    }
    Ok(Project {
        version: VERSION,
        ..project
    })
}

/// Writes via a temporary file and rename, so a crash mid-write never
/// leaves a half-written project behind.
pub fn save(path: &Path, project: &Project) -> Result<(), String> {
    project.validate()?;
    let json = serde_json::to_string_pretty(project).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Project files under the app's data directory, plus a pointer to the one
/// that was open last.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { dir: data_dir }
    }

    fn defaults_path(&self) -> PathBuf {
        self.dir.join("defaults.json")
    }

    /// The user's own starting settings, or the built-in ones if none
    /// were kept or the file can no longer be read.
    pub fn defaults(&self) -> Project {
        load(&self.defaults_path())
            .map(|kept| kept.as_defaults())
            .unwrap_or_default()
    }

    /// Keeps `project`'s settings as where new projects start.
    pub fn save_defaults(&self, project: &Project) -> Result<(), String> {
        save(&self.defaults_path(), &project.as_defaults())
    }

    /// Reopens the last project, or starts a fresh one if there is none
    /// or its file is gone. One that is there but can't be read (damaged,
    /// or saved by a newer version of the app) is an error and is left as
    /// it is: opening an empty project in its place made the reel look
    /// lost, and the next new reel deleted the file.
    pub fn open_last(&self) -> Result<(PathBuf, Project), String> {
        match self.last_path() {
            Some(path) if path.is_file() => load(&path).map(|project| (path, project)),
            _ => self.create(),
        }
    }

    pub fn create(&self) -> Result<(PathBuf, Project), String> {
        let mut millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_millis();
        let mut path = self.dir.join("projects").join(format!("{millis}.json"));
        while path.exists() {
            millis += 1;
            path = self.dir.join("projects").join(format!("{millis}.json"));
        }
        let project = self.defaults();
        save(&path, &project)?;
        self.remember(&path)?;
        Ok((path, project))
    }

    pub fn remember(&self, path: &Path) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(
            self.dir.join("last-project"),
            path.to_string_lossy().as_bytes(),
        )
        .map_err(|e| e.to_string())
    }

    /// Whether a project file other than `current` can't be opened
    /// (damaged, or saved by a newer version of the app). The file
    /// still needs its media, so nothing may be cleaned up while it is
    /// there.
    pub fn has_unreadable_other(&self, current: &Path) -> bool {
        let Ok(entries) = std::fs::read_dir(self.dir.join("projects")) else {
            return false;
        };
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json") && path != current)
            .any(|path| load(&path).is_err())
    }

    fn last_path(&self) -> Option<PathBuf> {
        std::fs::read_to_string(self.dir.join("last-project"))
            .ok()
            .map(|text| PathBuf::from(text.trim()))
    }

    /// Every project file that opens. There is one, the open project,
    /// except where an earlier version kept several.
    pub fn projects(&self) -> Vec<(PathBuf, Project)> {
        self.files()
            .into_iter()
            .filter_map(|path| load(&path).ok().map(|project| (path, project)))
            .collect()
    }

    fn files(&self) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(self.dir.join("projects")) else {
            return Vec::new();
        };
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect()
    }

    /// Where the last deleted project waits to be brought back.
    fn deleted_dir(&self) -> PathBuf {
        self.dir.join("deleted")
    }

    /// Puts the project at `open` aside if it has clips, in place of any
    /// put aside before, throws away the rest (an earlier version kept
    /// several) and starts an empty one from the user's kept settings.
    /// The project put aside can be brought back until the next one gets
    /// clips (see `forget_deleted`); its media stays until then.
    pub fn start_over(&self, open: Option<&Path>) -> Result<(PathBuf, Project), String> {
        let keep = open.filter(|path| load(path).is_ok_and(|p| !p.clips.is_empty()));
        if let Some(path) = keep {
            let aside = self.deleted_dir();
            if aside.exists() {
                std::fs::remove_dir_all(&aside).map_err(|e| e.to_string())?;
            }
            std::fs::create_dir_all(&aside).map_err(|e| e.to_string())?;
            let name = path.file_name().ok_or("project has no file name")?;
            std::fs::rename(path, aside.join(name)).map_err(|e| e.to_string())?;
        }
        for path in self.files() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        self.create()
    }

    /// The project put aside by `start_over`, if there is one that opens.
    pub fn deleted(&self) -> Option<(PathBuf, Project)> {
        std::fs::read_dir(self.deleted_dir())
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .find_map(|path| load(&path).ok().map(|project| (path, project)))
    }

    /// Brings the project put aside back in place of the open, empty one
    /// and remembers it as the one to reopen.
    pub fn restore(&self) -> Result<(PathBuf, Project), String> {
        let (from, project) = self.deleted().ok_or("no deleted reel to bring back")?;
        for path in self.files() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        let to = self
            .dir
            .join("projects")
            .join(from.file_name().ok_or("project has no file name")?);
        std::fs::create_dir_all(self.dir.join("projects")).map_err(|e| e.to_string())?;
        std::fs::rename(&from, &to).map_err(|e| e.to_string())?;
        self.forget_deleted();
        self.remember(&to)?;
        Ok((to, project))
    }

    /// Drops the project put aside, once the next one has clips; its media
    /// goes at the next open.
    pub fn forget_deleted(&self) {
        let _ = std::fs::remove_dir_all(self.deleted_dir());
    }
}

impl Project {
    /// Media files of ours the project uses: originals and music.
    pub fn media(&self) -> impl Iterator<Item = &Path> {
        self.clips
            .iter()
            .flat_map(|clip| [Some(clip.video_path.as_path()), clip.still_path.as_deref()])
            .chain([self.audio.music_path.as_deref()])
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from the product doc, section 7.
    const DOC_EXAMPLE: &str = r##"{
      "clips": [
        {
          "id": "c1",
          "source": "iphone",
          "kind": "livePhoto",
          "assetId": null,
          "stillPath": "~/Library/Caches/LivePhotoVideo/c1.heic",
          "videoPath": "~/Library/Caches/LivePhotoVideo/c1.mov",
          "normalizedPath": "~/Library/Caches/LivePhotoVideo/c1.norm.mp4",
          "takenAt": "2026-09-28T10:12:03-05:00",
          "duration": 1.97,
          "trimStart": 0,
          "trimEnd": 1.97,
          "muted": false,
          "cropOffset": 0.5
        }
      ],
      "title": {
        "text": "Indiana",
        "subtitle": "Turkey Run State Park, IN",
        "font": "PingFang SC",
        "fontSize": 72,
        "color": "#ffffff",
        "position": "center",
        "showFor": 1,
        "fadeOut": 0,
        "textImage": "~/Library/Caches/LivePhotoVideo/title-text.png"
      },
      "filter": { "preset": "forest", "brightness": 0, "contrast": 1, "saturation": 1 },
      "audio": { "mode": "original", "musicPath": null, "musicVolume": 1, "originalVolume": 1 },
      "transition": { "type": "none", "duration": 0 },
      "output": { "aspect": "9:16", "fill": "crop", "height": 1080 }
    }"##;

    fn clip(trim_start: f64, trim_end: f64, crop_offset: f64) -> Clip {
        Clip {
            id: "c1".into(),
            source: Source::Iphone,
            kind: ClipKind::LivePhoto,
            asset_id: Some("202609_a/IMG_0001.HEIC".into()),
            still_path: None,
            video_path: "/c/IMG_0001.MOV".into(),
            normalized_path: None,
            taken_at: None,
            duration: 2.0,
            trim_start,
            trim_end,
            muted: false,
            crop_offset,
            ai_score: None,
            ai_reason: None,
            caption: None,
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hd-live-reel-project-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn reads_the_doc_example() {
        let project: Project = serde_json::from_str(DOC_EXAMPLE).unwrap();
        assert_eq!(project.version, VERSION, "missing fields take defaults");
        assert_eq!(project.selection, Selection::default());
        assert_eq!(project.filter.preset, Preset::Forest);
        assert_eq!(project.output.aspect, Aspect::Portrait);
        assert_eq!(project.transition.kind, TransitionKind::None);
        assert_eq!(project.clips[0].kind, ClipKind::LivePhoto);
        assert_eq!(project.title.line_gap, 18.0, "older titles keep their look");
        assert_eq!(project.title.weight, Weight::Regular);
        assert_eq!(project.title.text_style, TextStyle::Outline);
        assert_eq!(project.output.folder, None, "default export folder");
        assert_eq!(
            Project::default().output.fill,
            Fill::Crop,
            "new projects fill the frame"
        );
        let blurred: Output = serde_json::from_str(r#"{"fill": "blur"}"#).unwrap();
        assert_eq!(blurred.fill, Fill::Blur, "a saved fill is kept");
        project.validate().unwrap();
    }

    #[test]
    fn writes_the_doc_field_names() {
        let mut project = Project::default();
        project.clips.push(clip(0.0, 2.0, 0.5));
        let json = serde_json::to_value(&project).unwrap();
        assert_eq!(json["output"]["aspect"], "9:16");
        for (aspect, ratio) in [(Aspect::Photo, "3:4"), (Aspect::Square, "1:1")] {
            assert_eq!(serde_json::to_value(aspect).unwrap(), ratio);
        }
        assert_eq!(json["transition"]["type"], "none");
        for (kind, name) in [
            (TransitionKind::Fade, "fade"),
            (TransitionKind::PushUp, "pushUp"),
        ] {
            assert_eq!(serde_json::to_value(kind).unwrap(), name);
        }
        assert_eq!(json["title"]["showFor"], 1.0);
        assert_eq!(json["title"]["lineGap"], 18.0);
        assert_eq!(json["title"]["textStyle"], "outline");
        assert_eq!(json["clips"][0]["cropOffset"], 0.5);
        assert_eq!(json["clips"][0]["source"], "iphone");
        assert_eq!(json["selection"]["targetSeconds"], 40.0);
    }

    #[test]
    fn captions_default_to_none_and_keep_their_fields() {
        let mut project: Project = serde_json::from_str(DOC_EXAMPLE).unwrap();
        assert_eq!(project.clips[0].caption, None, "older clips have none");

        project.clips[0].caption = Some(Caption {
            text: "Day 2".into(),
            show_for: Some(1.5),
            ..Default::default()
        });
        let json = serde_json::to_value(&project).unwrap();
        assert_eq!(json["clips"][0]["caption"]["text"], "Day 2");
        assert_eq!(json["clips"][0]["caption"]["position"], "bottom");
        assert_eq!(json["clips"][0]["caption"]["showFor"], 1.5);
        let again: Project = serde_json::from_value(json).unwrap();
        assert_eq!(again, project);

        // A whole-clip caption has no time limit to check.
        project.clips[0].caption.as_mut().unwrap().show_for = None;
        project.validate().unwrap();
    }

    #[test]
    fn live_speed_defaults_to_as_shot_and_is_kept() {
        let mut project: Project = serde_json::from_str(DOC_EXAMPLE).unwrap();
        assert_eq!(project.live_speed, 1.0, "older projects play as shot");

        project.live_speed = 0.9;
        let json = serde_json::to_value(&project).unwrap();
        assert_eq!(json["liveSpeed"], 0.9);
        assert_eq!(project.as_defaults().live_speed, 0.9);
        project.validate().unwrap();

        for speed in [0.3, 1.2] {
            project.live_speed = speed;
            assert!(project.validate().is_err(), "{speed}");
        }
    }

    #[test]
    fn watermark_defaults_to_the_app_name_and_keeps_its_fields() {
        let mut project: Project = serde_json::from_str(DOC_EXAMPLE).unwrap();
        assert_eq!(project.watermark, Watermark::default());
        assert_eq!(project.watermark.text, "hd-live-reel");
        assert_eq!(project.watermark.position, Corner::BottomRight);

        project.watermark.text = "@hd".into();
        project.watermark.position = Corner::TopLeft;
        let json = serde_json::to_value(&project).unwrap();
        assert_eq!(json["watermark"]["text"], "@hd");
        assert_eq!(json["watermark"]["position"], "topLeft");
        assert_eq!(json["watermark"]["opacity"], 0.7);
        assert_eq!(json["watermark"]["style"], "pen", "new marks are in pen");
        let older: Watermark = serde_json::from_str(r#"{"text": "hd-live-reel"}"#).unwrap();
        assert_eq!(
            older.style,
            MarkStyle::Pen,
            "a saved mark without a style takes the default"
        );
        let again: Project = serde_json::from_value(json).unwrap();
        assert_eq!(again, project);

        project.watermark.opacity = 1.5;
        assert!(project.validate().is_err());
    }

    #[test]
    fn clip_defaults_fill_missing_optional_fields() {
        let json = r#"{"id": "c1", "source": "file", "kind": "video", "videoPath": "/v.mov",
                       "duration": 3, "trimStart": 0, "trimEnd": 3}"#;
        let clip: Clip = serde_json::from_str(json).unwrap();
        assert_eq!(clip.crop_offset, 0.5);
        assert!(!clip.muted);
    }

    #[test]
    fn validation_catches_bad_edits() {
        let mut project = Project::default();
        project.clips.push(clip(1.0, 0.5, 0.5));
        assert!(project.validate().unwrap_err().contains("trim start"));
        project.clips[0] = clip(0.0, 2.5, 0.5);
        assert!(project.validate().unwrap_err().contains("past the end"));
        project.clips[0] = clip(0.0, 2.0, 1.5);
        assert!(project.validate().unwrap_err().contains("crop offset"));
        project.clips[0] = clip(0.0, 2.0, 0.5);
        project.title.fade_out = 2.0;
        assert!(project.validate().unwrap_err().contains("fade"));
        project.title.fade_out = 0.0;
        project.title.line_gap = -1.0;
        assert!(project.validate().unwrap_err().contains("line gap"));
        project.title.line_gap = 0.0;
        project.transition.duration = -0.1;
        assert!(project.validate().unwrap_err().contains("transition"));
        project.transition.duration = 0.0;
        project.clips[0].caption = Some(Caption {
            show_for: Some(0.0),
            ..Default::default()
        });
        assert!(project.validate().unwrap_err().contains("caption"));
    }

    #[test]
    fn saves_and_loads_round_trip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("p.json");
        let project = Project {
            name: "Turkey Run".into(),
            clips: vec![clip(0.2, 1.8, 0.3)],
            ..Default::default()
        };

        save(&path, &project).unwrap();
        let loaded = load(&path).unwrap();
        let leftovers = std::fs::read_dir(&dir).unwrap().count();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(loaded, project);
        assert_eq!(leftovers, 1, "no temp file left behind");
    }

    #[test]
    fn refuses_invalid_and_newer_files() {
        let dir = temp_dir("refuse");
        let path = dir.join("p.json");
        let mut bad = Project::default();
        bad.clips.push(clip(1.0, 0.5, 0.5));
        assert!(save(&path, &bad).is_err());
        assert!(!path.exists());

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"version": 99}"#).unwrap();
        let err = load(&path).unwrap_err();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(err.contains("newer version"), "{err}");
    }

    #[test]
    fn store_reopens_the_last_project() {
        let dir = temp_dir("store");
        let store = Store::new(dir.clone());

        let (path, mut project) = store.open_last().unwrap();
        project.name = "Devil's Lake".into();
        save(&path, &project).unwrap();
        let (again_path, again) = store.open_last().unwrap();

        // A missing last project falls back to a new one.
        std::fs::remove_file(&path).unwrap();
        let (fresh_path, fresh) = store.open_last().unwrap();
        let fresh_saved = fresh_path.is_file();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(again_path, path);
        assert_eq!(again.name, "Devil's Lake");
        // The fresh file may reuse the deleted name if created in the same ms.
        assert!(fresh_saved);
        assert_eq!(fresh, Project::default());
    }

    #[test]
    fn kept_settings_start_new_projects_without_the_old_ones_words() {
        let dir = temp_dir("defaults");
        let store = Store::new(dir.clone());
        let built_in = store.defaults();

        let mut project = Project {
            name: "Devil's Lake".into(),
            clips: vec![Clip {
                caption: Some(Caption::default()),
                ..clip_for_images()
            }],
            ..Project::default()
        };
        project.title.text = "Turkey Run".into();
        project.title.font = "Songti SC".into();
        project.title.font_size = 56;
        project.title.text_image = Some("/c/titles/t.png".into());
        project.filter.preset = Preset::Forest;
        project.audio.mode = AudioMode::Mix;
        project.audio.music_path = Some("/c/music/song.flac".into());
        project.audio.original_volume = 0.4;
        project.transition.duration = 0.5;
        project.output.folder = Some("/Users/me/Movies".into());
        project.watermark.size = 48;
        project.watermark.image = Some("/c/titles/m.png".into());
        store.save_defaults(&project).unwrap();
        let kept = store.defaults();
        let (_, fresh) = store.create().unwrap();

        std::fs::write(dir.join("defaults.json"), b"{ not json").unwrap();
        let damaged = store.defaults();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(built_in, Project::default(), "none kept yet");
        assert_eq!(kept.title.font, "Songti SC");
        assert_eq!(kept.title.font_size, 56);
        assert_eq!(kept.filter.preset, Preset::Forest);
        assert_eq!(kept.audio.original_volume, 0.4);
        assert_eq!(kept.transition.duration, 0.5);
        assert_eq!(kept.watermark.size, 48);
        assert!(kept.clips.is_empty() && kept.name.is_empty());
        assert_eq!(kept.title.text, "", "words stay with their project");
        assert_eq!(kept.title.text_image, None);
        assert_eq!(kept.audio.mode, AudioMode::Original, "music is per video");
        assert_eq!(kept.audio.music_path, None);
        assert_eq!(kept.output.folder, None);
        assert_eq!(kept.watermark.image, None);
        assert_eq!(fresh, kept, "new projects start from them");
        assert_eq!(damaged, Project::default());
    }

    #[test]
    fn an_unopenable_project_is_noticed_until_it_is_gone() {
        let dir = temp_dir("unreadable");
        let store = Store::new(dir.clone());
        let (old, mut project) = store.open_last().unwrap();
        project.name = "Old".into();
        save(&old, &project).unwrap();
        let readable_only = store.has_unreadable_other(&old);

        // Damaged: the next launch says so and leaves the file alone.
        std::fs::write(&old, b"{ not json").unwrap();
        let refused = store.open_last();
        let untouched = std::fs::read(&old).unwrap();
        let (fresh, _) = store.create().unwrap();
        let damaged = store.has_unreadable_other(&fresh);
        std::fs::remove_file(&old).unwrap();
        let cleared = store.has_unreadable_other(&fresh);
        std::fs::remove_dir_all(&dir).unwrap();

        assert!(!readable_only);
        assert!(refused.is_err(), "no empty project in its place");
        assert_eq!(untouched, b"{ not json");
        assert_ne!(fresh, old);
        assert!(damaged, "the old file still holds media");
        assert!(!cleared);
    }

    #[test]
    fn forgets_text_images_whose_files_are_gone() {
        let dir = std::env::temp_dir().join(format!("hd-live-reel-images-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let kept = dir.join("title.png");
        std::fs::write(&kept, b"png").unwrap();
        let mut project = Project::default();
        project.title.text_image = Some(kept.clone());
        project.watermark.image = Some(dir.join("gone.png"));
        project.clips.push(Clip {
            caption: Some(Caption {
                image: Some(dir.join("gone-too.png")),
                ..Caption::default()
            }),
            ..clip_for_images()
        });

        let changed = project.forget_missing_images();
        let again = project.forget_missing_images();
        std::fs::remove_dir_all(&dir).unwrap();

        assert!(changed && !again);
        assert_eq!(project.title.text_image, Some(kept));
        assert_eq!(project.watermark.image, None);
        assert_eq!(project.clips[0].caption.as_ref().unwrap().image, None);
    }

    #[test]
    fn marks_in_older_styles_are_redrawn_in_pen() {
        let mut project = Project::default();
        project.watermark.style = MarkStyle::Script;
        project.watermark.image = Some("/c/titles/old.png".into());

        assert!(project.retire_old_mark());
        assert_eq!(project.watermark.style, MarkStyle::Pen);
        assert_eq!(project.watermark.image, None, "drawn again");

        project.watermark.image = Some("/c/titles/new.png".into());
        assert!(!project.retire_old_mark(), "a pen mark stays");
        assert!(project.watermark.image.is_some());
    }

    #[test]
    fn starting_over_puts_the_last_reel_aside_until_the_next_has_clips() {
        let dir = temp_dir("reels");
        let store = Store::new(dir.clone());
        let clip = Clip {
            video_path: PathBuf::from("/m/originals/a.mov"),
            still_path: Some(PathBuf::from("/m/originals/a.heic")),
            ..clip_for_images()
        };
        let reel = |name: &str| {
            let (path, mut project) = store.create().unwrap();
            project.name = name.into();
            project.clips = vec![clip.clone()];
            save(&path, &project).unwrap();
            path
        };
        let iowa = reel("Iowa");
        let older = reel("Brown County");
        std::fs::write(dir.join("projects/1.json"), b"{ not json").unwrap();

        // Iowa is set aside; the other files, readable or not, go.
        let (first, _) = store.start_over(Some(&iowa)).unwrap();
        let after_first = (store.files(), store.deleted().map(|(_, p)| p.name));
        // Starting over from the empty one keeps Iowa aside.
        store.start_over(Some(&first)).unwrap();
        let still = store.deleted().map(|(_, p)| p.name);
        // Bringing it back replaces the empty one.
        let (back, restored) = store.restore().unwrap();
        let after_restore = (
            store.files(),
            store.deleted().is_none(),
            store.open_last().unwrap().0,
        );
        // A second reel set aside replaces the first; clips in the next forget it.
        store.start_over(Some(&back)).unwrap();
        let replaced = store
            .start_over(Some(&reel("Dunes")))
            .map(|_| store.deleted().map(|(_, p)| p.name));
        store.forget_deleted();
        let forgotten = store.deleted().is_none();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            after_first,
            (vec![first], Some("Iowa".to_string())),
            "{older:?}"
        );
        assert_eq!(still.as_deref(), Some("Iowa"));
        assert_eq!(restored.name, "Iowa");
        assert_eq!(after_restore, (vec![back.clone()], true, back));
        assert_eq!(replaced.unwrap().as_deref(), Some("Dunes"));
        assert!(forgotten);
    }

    fn clip_for_images() -> Clip {
        Clip {
            id: "c".into(),
            source: Source::Iphone,
            kind: ClipKind::LivePhoto,
            asset_id: None,
            still_path: None,
            video_path: PathBuf::from("/c/a.mov"),
            normalized_path: None,
            taken_at: None,
            duration: 2.0,
            trim_start: 0.0,
            trim_end: 2.0,
            muted: false,
            crop_offset: 0.5,
            ai_score: None,
            ai_reason: None,
            caption: None,
        }
    }
}
