//! Joins normalized clips into the final video, with an optional opening
//! title, captions over single clips and a corner watermark. Each clip is fitted to the output
//! frame here (crop, black bars or a blurred backdrop), so the
//! intermediates keep their own shape. Preview and export share this graph;
//! the preview just works at half size, from small copies of the clips.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::normalize::{EDGE_FADE, FPS};
use super::{Error, Grade, Tool};

/// Ceiling for the final limiter (about -1 dBFS).
const LIMIT: f64 = 0.89;
/// Music fades in briefly and out over the last seconds of the video.
const MUSIC_FADE_IN: f64 = 0.3;
const MUSIC_FADE_OUT: f64 = 2.0;

/// A transparent PNG, sized like the output, laid over the first frames.
#[derive(Debug, Clone, PartialEq)]
pub struct Title {
    pub image: PathBuf,
    /// Seconds the title stays on screen, starting at the first frame.
    pub show_for: f64,
    /// Seconds of fade at the end of `show_for`; 0 cuts it off.
    pub fade_out: f64,
}

/// A transparent PNG, sized like the output, laid over one clip.
#[derive(Debug, Clone, PartialEq)]
pub struct Caption {
    pub image: PathBuf,
    /// Index of the clip it belongs to.
    pub clip: usize,
    /// Seconds on screen once the clip is fully in, running on into the
    /// clips after it until the next caption; `None` keeps it until the
    /// clip starts to leave.
    pub show_for: Option<f64>,
}

/// A transparent PNG, sized like the output, laid over the whole video.
#[derive(Debug, Clone, PartialEq)]
pub struct Watermark {
    pub image: PathBuf,
    /// 0 is invisible, 1 keeps the PNG as drawn.
    pub opacity: f64,
}

/// A normalized music track laid under, or instead of, the clips' sound.
/// It loops if it is shorter than the video.
#[derive(Debug, Clone, PartialEq)]
pub struct Music {
    pub path: PathBuf,
    /// Linear gain; 1 keeps the normalized level.
    pub volume: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Half resolution, fastest encode: for checking edits in the app.
    Preview,
    /// Full 1080p H.264 + AAC, ready to send over WeChat.
    Export,
}

/// Shape of the finished video. The short side is always 1080, so text
/// sized for it looks the same in every shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// 9:16, 1080×1920.
    Portrait,
    /// 3:4, 1080×1440.
    Photo,
    /// 1:1, 1080×1080.
    Square,
    /// 16:9, 1920×1080.
    Landscape,
}

impl Shape {
    /// Frame size in pixels; the preview renders at half of it.
    pub fn size(self, quality: Quality) -> (u32, u32) {
        let (width, height) = match self {
            Shape::Portrait => (1080, 1920),
            Shape::Photo => (1080, 1440),
            Shape::Square => (1080, 1080),
            Shape::Landscape => (1920, 1080),
        };
        match quality {
            Quality::Preview => (width / 2, height / 2),
            Quality::Export => (width, height),
        }
    }
}

/// How a clip whose shape differs from the frame fills it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// Scale up to cover the frame and cut the overflow.
    Crop,
    /// Fit the whole picture and pad with black.
    Black,
    /// Fit the whole picture over a blurred, enlarged copy of itself.
    Blur,
}

/// The blurred backdrop is built at 1/6 size: blurring that is cheap, and
/// scaling it back up smooths it further. 6 keeps every size even.
const BLUR_SHRINK: u32 = 6;

/// One normalized clip and how much of it to use.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub path: PathBuf,
    /// Untrimmed length of the normalized clip, in seconds.
    pub duration: f64,
    /// Start and end, in seconds into the clip; `None` keeps all of it.
    pub trim: Option<(f64, f64)>,
    pub muted: bool,
    /// 0..1 along the axis that overflows when cropping; 0.5 is centred.
    pub crop_offset: f64,
    /// Playback speed; 1 plays as shot, 0.9 stretches it to 1/0.9 as long.
    pub speed: f64,
}

impl Segment {
    /// All of a clip, with its own sound.
    pub fn whole(path: PathBuf, duration: f64) -> Self {
        Self {
            path,
            duration,
            trim: None,
            muted: false,
            crop_offset: 0.5,
            speed: 1.0,
        }
    }

    /// Seconds this segment plays for, after snapping trims to frames. A
    /// slowed one is snapped again, so its picture and sound can both be
    /// cut to the same whole number of frames.
    pub fn length(&self) -> f64 {
        let shot = match self.trim {
            Some((start, end)) => snap(end) - snap(start),
            None => self.duration,
        };
        if self.slowed() {
            snap(shot / self.speed)
        } else {
            shot
        }
    }

    fn slowed(&self) -> bool {
        (self.speed - 1.0).abs() > 1e-9
    }
}

/// Least time a clip shows whole, between the joins either side of it.
pub const CLEAR: f64 = 0.8;
/// Joins that would be shorter than this are cuts; a flicker of a fade
/// only looks like a glitch.
pub const SHORTEST_JOIN: f64 = 0.1;

/// How neighbouring clips join: one of FFmpeg's xfade transitions over
/// `seconds`, the sound cross-fading alongside; 0 seconds is a hard cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Join {
    pub style: &'static str,
    pub seconds: f64,
}

impl Join {
    pub const CUT: Join = Join {
        style: "fade",
        seconds: 0.0,
    };
}

#[derive(Debug, Clone, PartialEq)]
pub struct Composition {
    /// Normalized clips in playback order.
    pub clips: Vec<Segment>,
    pub shape: Shape,
    pub fill: Fill,
    pub transition: Join,
    pub grade: Grade,
    pub title: Option<Title>,
    /// Text over single clips, in any order.
    pub captions: Vec<Caption>,
    pub watermark: Option<Watermark>,
    /// Linear gain on the clips' own sound, with or without music; 1
    /// keeps the normalized level, 0 silences it.
    pub original: f64,
    pub music: Option<Music>,
}

impl Composition {
    /// Seconds each join overlaps its two clips, in whole frames: the
    /// chosen length, cut down so each clip still shows whole for `CLEAR`
    /// between its joins. Judged per join, so one short clip doesn't
    /// shorten every other; under `SHORTEST_JOIN` it is a cut.
    pub fn joins(&self) -> Vec<f64> {
        if self.transition.seconds <= 0.0 {
            return vec![0.0; self.clips.len().saturating_sub(1)];
        }
        let room = |clip: &Segment| ((clip.length() - CLEAR) / 2.0).max(0.0);
        self.clips
            .windows(2)
            .map(|pair| {
                let join = snap_down(
                    self.transition
                        .seconds
                        .min(room(&pair[0]))
                        .min(room(&pair[1])),
                );
                if join < SHORTEST_JOIN {
                    0.0
                } else {
                    join
                }
            })
            .collect()
    }

    /// Length of the result; each join overlaps two segments.
    pub fn length(&self) -> f64 {
        let sum: f64 = self.clips.iter().map(Segment::length).sum();
        sum - self.joins().iter().sum::<f64>()
    }

    /// When each clip is fully on screen, in seconds of the result: after
    /// the join into it and before the one out of it.
    pub fn clip_windows(&self) -> Vec<(f64, f64)> {
        let joins = self.joins();
        let mut start = 0.0;
        self.clips
            .iter()
            .enumerate()
            .map(|(i, clip)| {
                let fade_in = if i > 0 { joins[i - 1] } else { 0.0 };
                let fade_out = joins.get(i).copied().unwrap_or(0.0);
                let window = (start + fade_in, start + clip.length() - fade_out);
                start += clip.length() - fade_out;
                window
            })
            .collect()
    }

    /// The captions that get any screen time, with when they show: from
    /// when their clip is fully in and the title is gone, for `show_for`
    /// (which may run on past the clip, up to the next caption and the
    /// end of the video) or until the clip starts to leave.
    fn shown_captions(&self) -> Vec<(&Caption, (f64, f64))> {
        let windows = self.clip_windows();
        let title_end = self.title.as_ref().map_or(0.0, |title| title.show_for);
        let length = self.length();
        let start_of = |caption: &Caption| windows.get(caption.clip).map(|w| w.0.max(title_end));
        self.captions
            .iter()
            .filter_map(|caption| {
                let start = start_of(caption)?;
                let end = match caption.show_for {
                    None => windows[caption.clip].1,
                    Some(seconds) => self
                        .captions
                        .iter()
                        .filter(|next| next.clip > caption.clip)
                        .filter_map(start_of)
                        .fold((start + seconds).min(length), f64::min),
                };
                (end > start).then_some((caption, (start, end)))
            })
            .collect()
    }
}

pub fn compose(composition: &Composition, quality: Quality, out: &Path) -> Result<(), Error> {
    if composition.clips.is_empty() {
        return Err(Error::Parse("nothing to compose".into()));
    }
    Tool::Ffmpeg.run(args(composition, quality, out))?;
    Ok(())
}

/// Like `compose`, reporting the share done (0 to 1) as it goes and
/// stopping with `Error::Cancelled` once `cancel` is set.
pub fn compose_with_progress(
    composition: &Composition,
    quality: Quality,
    out: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(f64),
) -> Result<(), Error> {
    if composition.clips.is_empty() {
        return Err(Error::Parse("nothing to compose".into()));
    }
    let length = composition.length();
    Tool::Ffmpeg.run_with_progress(args(composition, quality, out), cancel, |seconds| {
        on_progress((seconds / length).clamp(0.0, 1.0))
    })
}

fn args(composition: &Composition, quality: Quality, out: &Path) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into(), "-v".into(), "error".into()];
    for clip in &composition.clips {
        args.extend(["-i".into(), clip.path.to_string_lossy().into_owned()]);
    }
    // The PNGs are read once; `hold` repeats them in the graph.
    let stills = composition
        .title
        .iter()
        .map(|title| &title.image)
        .chain(
            composition
                .shown_captions()
                .into_iter()
                .map(|(caption, _)| &caption.image),
        )
        .chain(composition.watermark.iter().map(|mark| &mark.image));
    for image in stills {
        args.extend(["-i".into(), image.to_string_lossy().into_owned()]);
    }
    if let Some(music) = &composition.music {
        args.extend([
            "-stream_loop".into(),
            "-1".into(),
            "-i".into(),
            music.path.to_string_lossy().into_owned(),
        ]);
    }
    args.extend(["-filter_complex".into(), filter_graph(composition, quality)]);
    args.extend(["-map", "[v]", "-map", "[a]"].map(String::from));
    args.extend(encoder_args(quality));
    args.push(out.to_string_lossy().into_owned());
    args
}

fn filter_graph(composition: &Composition, quality: Quality) -> String {
    let n = composition.clips.len();
    let (width, height) = composition.shape.size(quality);
    let mut graph = String::new();
    let labels: Vec<(String, String)> = composition
        .clips
        .iter()
        .enumerate()
        .map(|(i, segment)| {
            segment_filters(i, segment, (width, height), composition.fill, &mut graph)
        })
        .collect();
    let joins = composition.joins();
    if joins.iter().any(|&join| join > 0.0) {
        let style = composition.transition.style;
        join_pairwise(&composition.clips, &labels, style, &joins, &mut graph);
    } else {
        let inputs: String = labels.iter().map(|(v, a)| format!("[{v}][{a}]")).collect();
        graph.push_str(&format!("{inputs}concat=n={n}:v=1:a=1[joined][a0];"));
    }

    let mut video = "joined".to_string();
    // The title PNG is laid out at full size; the preview needs it halved.
    let shrink = match quality {
        Quality::Preview => format!(",scale={width}:{height}"),
        Quality::Export => String::new(),
    };
    // Graded before any text goes on, so the text keeps its colour.
    if let Some(grade) = composition.grade.filter() {
        graph.push_str(&format!("[{video}]{grade}[graded];"));
        video = "graded".into();
    }
    // Captions come after the title among the inputs. Each shows on the
    // frames whose times fall in its window; half a frame either side keeps
    // rounding from adding or dropping one.
    let captions = composition.shown_captions();
    let first_caption = n + usize::from(composition.title.is_some());
    let half_frame = 0.5 / FPS as f64;
    for (k, (_, (start, end))) in captions.iter().enumerate() {
        graph.push_str(&format!(
            "[{}:v]format=rgba{shrink},{}[c{k}];\
             [{video}][c{k}]overlay=0:0:enable='gte(t,{:.4})*lt(t,{:.4})'[cv{k}];",
            first_caption + k,
            hold(*end),
            start - half_frame,
            end - half_frame,
        ));
        video = format!("cv{k}");
    }
    if let Some(title) = &composition.title {
        let fade = if title.fade_out > 0.0 {
            format!(
                ",fade=t=out:st={}:d={}:alpha=1",
                title.show_for - title.fade_out,
                title.fade_out
            )
        } else {
            String::new()
        };
        graph.push_str(&format!(
            "[{n}:v]format=rgba{shrink},{}{fade}[title];\
             [{video}][title]overlay=0:0:eof_action=pass[titled];",
            hold(title.show_for)
        ));
        video = "titled".into();
    }
    // Last among the PNG inputs, and on top of everything so text never
    // hides it.
    let watermark = first_caption + captions.len();
    if let Some(mark) = &composition.watermark {
        graph.push_str(&format!(
            "[{watermark}:v]format=rgba{shrink},colorchannelmixer=aa={:.3},{}[mark];\
             [{video}][mark]overlay=0:0[marked];",
            mark.opacity,
            hold(composition.length())
        ));
        video = "marked".into();
    }

    graph.push_str(&format!("[{video}]null[v];"));

    let mut audio = "a0";
    // Silenced rather than dropped: the clips' track still sets the
    // length, since looped music never ends. Left alone at 1, so the
    // graph matches the baseline.
    if composition.original != 1.0 {
        graph.push_str(&format!("[a0]volume={:.3}[orig];", composition.original));
        audio = "orig";
    }
    if let Some(music) = &composition.music {
        let input = watermark + usize::from(composition.watermark.is_some());
        let length = composition.length();
        let fade = MUSIC_FADE_OUT.min(length / 2.0);
        graph.push_str(&format!(
            "[{input}:a]volume={:.3},afade=t=in:d={MUSIC_FADE_IN},\
             afade=t=out:st={:.3}:d={fade:.3}[music];\
             [{audio}][music]amix=inputs=2:duration=first:normalize=0[mixed];",
            music.volume,
            length - fade,
        ));
        audio = "mixed";
    }
    graph.push_str(&format!("[{audio}]alimiter=limit={LIMIT}[a]"));
    graph
}

/// Chains the segments pairwise: each passes into the next over its
/// join's seconds, picture with xfade's `style` and sound with
/// acrossfade, or is simply followed where the join is a cut. Leaves
/// `[joined]` and `[a0]` like concat does.
fn join_pairwise(
    segments: &[Segment],
    labels: &[(String, String)],
    style: &str,
    joins: &[f64],
    graph: &mut String,
) {
    let last = labels.len() - 1;
    let (mut video, mut audio) = labels[0].clone();
    let mut length = segments[0].length();
    // xfade needs both pictures on one time base, and a clip comes on its
    // file's, or on 1/30 when slowed. concat puts its output on FFmpeg's
    // own, so whatever a fade takes is put there too.
    let mut rebased = false;
    for (i, (next_video, next_audio)) in labels.iter().enumerate().skip(1) {
        let (out_video, out_audio) = if i == last {
            ("joined".to_string(), "a0".to_string())
        } else {
            (format!("x{i}v"), format!("x{i}a"))
        };
        let join = joins[i - 1];
        if join > 0.0 {
            if !rebased {
                graph.push_str(&format!("[{video}]settb=AVTB[t0v];"));
                video = "t0v".into();
                rebased = true;
            }
            // The offset is where the join starts on the joined timeline.
            // To the microsecond: a frame at a third of a second, written
            // shorter, falls before its offset and the fade starts late.
            graph.push_str(&format!(
                "[{next_video}]settb=AVTB[t{i}v];\
                 [{video}][t{i}v]xfade=transition={style}:duration={join:.6}:offset={:.6}[{out_video}];\
                 [{audio}][{next_audio}]acrossfade=d={join:.6}[{out_audio}];",
                length - join,
            ));
        } else {
            graph.push_str(&format!(
                "[{video}][{next_video}]concat=n=2:v=1:a=0[{out_video}];\
                 [{audio}][{next_audio}]concat=n=2:v=0:a=1[{out_audio}];",
            ));
            rebased = true;
        }
        length += segments[i].length() - join;
        (video, audio) = (out_video, out_audio);
    }
}

/// Adds the chains for input `i` to `graph` and returns the labels to
/// join: the picture is trimmed and fitted to `width`×`height`; the sound
/// is trimmed and muted, or used as it is when neither applies.
fn segment_filters(
    i: usize,
    segment: &Segment,
    (width, height): (u32, u32),
    fill: Fill,
    graph: &mut String,
) -> (String, String) {
    // Snap to whole frames so audio and video cut at the same instant.
    let trim = segment.trim.map(|(start, end)| (snap(start), snap(end)));
    let mut cut = trim.map_or(String::new(), |(start, end)| {
        format!("trim=start={start}:end={end},setpts=PTS-STARTPTS,")
    });
    let length = segment.length();
    if segment.slowed() {
        // Stretched frames resample to the 30 fps every join expects; the
        // cloned last frame and the cut make it exactly `length` long.
        let speed = segment.speed;
        let frames = (length * FPS as f64).round();
        cut.push_str(&format!(
            "setpts=PTS/{speed},fps={FPS},tpad=stop_mode=clone:stop=1,trim=end_frame={frames},"
        ));
    }
    let cover =
        format!("scale={width}:{height}:force_original_aspect_ratio=increase:flags=lanczos");
    let contain = format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos"
    );
    match fill {
        Fill::Crop => graph.push_str(&format!(
            "[{i}:v]{cut}{cover},{},setsar=1[s{i}v];",
            crop_filter(width, height, segment.crop_offset)
        )),
        Fill::Black => graph.push_str(&format!(
            "[{i}:v]{cut}{contain},pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1[s{i}v];"
        )),
        Fill::Blur => {
            let (small_w, small_h) = (width / BLUR_SHRINK, height / BLUR_SHRINK);
            let radius = small_w.min(small_h) / 10;
            graph.push_str(&format!(
                "[{i}:v]{cut}split[s{i}f][s{i}b];\
                 [s{i}b]scale={small_w}:{small_h}:force_original_aspect_ratio=increase,\
                 crop={small_w}:{small_h},boxblur=luma_radius={radius}:luma_power=2,\
                 scale={width}:{height},setsar=1[s{i}g];\
                 [s{i}f]{contain},setsar=1[s{i}c];\
                 [s{i}g][s{i}c]overlay=(W-w)/2:(H-h)/2[s{i}v];"
            ))
        }
    }
    let video = format!("s{i}v");

    if trim.is_none() && !segment.muted && !segment.slowed() {
        return (video, format!("{i}:a"));
    }
    let mut audio_chain = Vec::new();
    if let Some((start, end)) = trim {
        audio_chain.push(format!(
            "atrim=start={start}:end={end},asetpts=PTS-STARTPTS"
        ));
    }
    if segment.slowed() {
        // atempo keeps the pitch; pad and cut so the sound ends with the
        // picture.
        audio_chain.push(format!(
            "atempo={},apad=whole_dur={length},atrim=end={length}",
            segment.speed
        ));
    }
    if trim.is_some() {
        // Trimming cuts off the click-guard fades normalize added; redo them.
        audio_chain.push(format!(
            "afade=t=in:d={EDGE_FADE},afade=t=out:st={:.4}:d={EDGE_FADE}",
            length - EDGE_FADE
        ));
    }
    if segment.muted {
        audio_chain.push("volume=0".into());
    }
    graph.push_str(&format!("[{i}:a]{}[s{i}a];", audio_chain.join(",")));
    (video, format!("s{i}a"))
}

/// After the cover scale only one axis overflows, so one offset serves
/// both: 0 keeps the left / top, 1 the right / bottom.
fn crop_filter(width: u32, height: u32, offset: f64) -> String {
    let offset = offset.clamp(0.0, 1.0);
    if offset == 0.5 {
        // FFmpeg's default is centred; keep the plain form.
        format!("crop={width}:{height}")
    } else {
        format!("crop={width}:{height}:x=(in_w-out_w)*{offset}:y=(in_h-out_h)*{offset}")
    }
}

/// Repeats a still for `seconds` at the video's frame rate. Looping the
/// PNG input instead (`-loop 1 -t`) decodes the file again for every
/// frame, which took a third of a preview.
fn hold(seconds: f64) -> String {
    let frames = (seconds * FPS as f64 - 1e-6).ceil().max(1.0) as u64;
    format!(
        "loop=loop={}:size=1:start=0,settb=1/{FPS},setpts=N",
        frames - 1
    )
}

fn snap(seconds: f64) -> f64 {
    (seconds * FPS as f64).round() / FPS as f64
}

fn snap_down(seconds: f64) -> f64 {
    (seconds * FPS as f64 + 1e-6).floor() / FPS as f64
}

fn encoder_args(quality: Quality) -> Vec<String> {
    let video: &[&str] = match quality {
        Quality::Preview => &["-c:v", "libx264", "-preset", "ultrafast", "-crf", "28"],
        Quality::Export => &[
            "-c:v",
            "libx264",
            "-preset",
            "slow",
            "-crf",
            "18",
            "-profile:v",
            "high",
        ],
    };
    let common: &[&str] = &[
        "-pix_fmt",
        "yuv420p",
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
        "-colorspace",
        "bt709",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
    ];
    video.iter().chain(common).map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::normalize;

    fn composition(title: Option<Title>) -> Composition {
        Composition {
            watermark: None,
            captions: Vec::new(),
            grade: Grade::default(),
            shape: Shape::Portrait,
            fill: Fill::Crop,
            transition: Join::CUT,
            original: 1.0,
            music: None,
            clips: vec![
                Segment::whole("a.mov".into(), 2.0),
                Segment::whole("b.mov".into(), 2.0),
            ],
            title,
        }
    }

    /// The crop-fill chain for input `i` at `width`×`height`, centred.
    fn fit(i: usize, width: u32, height: u32) -> String {
        format!(
            "[{i}:v]scale={width}:{height}:force_original_aspect_ratio=increase:flags=lanczos,\
             crop={width}:{height},setsar=1[s{i}v];"
        )
    }

    fn title(fade_out: f64) -> Title {
        Title {
            image: "title.png".into(),
            show_for: 1.0,
            fade_out,
        }
    }

    #[test]
    fn joins_clips_without_title() {
        assert_eq!(
            filter_graph(&composition(None), Quality::Export),
            fit(0, 1080, 1920)
                + &fit(1, 1080, 1920)
                + "[s0v][0:a][s1v][1:a]concat=n=2:v=1:a=1[joined][a0];\
                   [joined]null[v];[a0]alimiter=limit=0.89[a]"
        );
    }

    #[test]
    fn overlays_title_after_the_clips() {
        assert!(
            filter_graph(&composition(Some(title(0.0))), Quality::Export).ends_with(
                "concat=n=2:v=1:a=1[joined][a0];\
             [2:v]format=rgba,loop=loop=29:size=1:start=0,settb=1/30,setpts=N[title];[joined][title]overlay=0:0:eof_action=pass[titled];\
             [titled]null[v];[a0]alimiter=limit=0.89[a]"
            )
        );
        let args = args(
            &composition(Some(title(0.0))),
            Quality::Export,
            "out.mp4".as_ref(),
        );
        // Read once; the graph repeats it.
        let title_input = args.iter().position(|a| a == "title.png").unwrap();
        assert_eq!(args[title_input - 2..title_input], ["b.mov", "-i"]);
    }

    #[test]
    fn fades_title_alpha_when_asked() {
        let graph = filter_graph(&composition(Some(title(0.3))), Quality::Export);
        assert!(graph.contains("[2:v]format=rgba,loop=loop=29:size=1:start=0,settb=1/30,setpts=N,fade=t=out:st=0.7:d=0.3:alpha=1[title]"));
    }

    fn caption(clip: usize, show_for: Option<f64>) -> Caption {
        Caption {
            image: "caption.png".into(),
            clip,
            show_for,
        }
    }

    #[test]
    fn overlays_a_caption_on_its_clip_only() {
        let mut with = composition(None);
        with.captions = vec![caption(1, None)];
        let graph = filter_graph(&with, Quality::Export);
        // Clip 1 runs from 2 s to 4 s; half a frame early on both ends.
        assert!(
            graph.contains(
                "[2:v]format=rgba,loop=loop=119:size=1:start=0,settb=1/30,setpts=N[c0];\
                 [joined][c0]overlay=0:0:enable='gte(t,1.9833)*lt(t,3.9833)'[cv0];\
                 [cv0]null[v];"
            ),
            "{graph}"
        );
        let args = args(&with, Quality::Export, Path::new("out.mp4"));
        let input = args.iter().position(|a| a == "caption.png").unwrap();
        assert_eq!(args[input - 1], "-i");
        assert!(!args.contains(&"-loop".to_string()));
    }

    #[test]
    fn clip_windows_skip_the_dissolves() {
        let mut faded = composition(None);
        faded.clips.push(Segment::whole("c.mov".into(), 2.0));
        faded.transition.seconds = 0.5;
        assert_eq!(faded.clip_windows(), [(0.0, 1.5), (2.0, 3.0), (3.5, 5.0)]);
    }

    #[test]
    fn captions_wait_for_the_title_and_stop_after_show_for() {
        let mut with = composition(Some(title(0.0)));
        with.captions = vec![caption(0, Some(0.5)), caption(1, Some(0.5))];
        let shown: Vec<_> = with.shown_captions().into_iter().map(|(_, w)| w).collect();
        assert_eq!(shown, [(1.0, 1.5), (2.0, 2.5)]);

        // A caption the title covers entirely gets no input at all.
        with.title.as_mut().unwrap().show_for = 2.0;
        with.captions = vec![caption(0, None)];
        assert!(with.shown_captions().is_empty());
        assert!(!filter_graph(&with, Quality::Export).contains("[c0]"));
        assert!(!args(&with, Quality::Export, Path::new("out.mp4")).contains(&"caption.png".into()));
    }

    #[test]
    fn a_long_caption_runs_on_until_the_next_caption_or_the_end() {
        // Two 2 s clips, no title: clip 1 runs from 2 s to 4 s.
        let mut with = composition(None);
        let windows = |with: &Composition| -> Vec<(f64, f64)> {
            with.shown_captions().into_iter().map(|(_, w)| w).collect()
        };
        with.captions = vec![caption(0, Some(3.0))];
        assert_eq!(windows(&with), [(0.0, 3.0)]);

        // It gives way to the next caption rather than sharing the screen.
        with.captions = vec![caption(0, Some(3.0)), caption(1, None)];
        assert_eq!(windows(&with), [(0.0, 2.0), (2.0, 4.0)]);

        // And stops with the video.
        with.captions = vec![caption(1, Some(3.0))];
        assert_eq!(windows(&with), [(2.0, 4.0)]);
    }

    #[test]
    fn captions_go_on_before_the_title_and_shift_the_music_input() {
        let mut with = composition(Some(title(0.0)));
        with.captions = vec![caption(1, None)];
        with.music = Some(music());
        let graph = filter_graph(&with, Quality::Preview);
        // Inputs: two clips, the title (2), the caption (3), the music (4).
        assert!(
            graph.contains("[3:v]format=rgba,scale=540:960,loop=loop=119:size=1:start=0,settb=1/30,setpts=N[c0];[joined][c0]overlay"),
            "{graph}"
        );
        assert!(
            graph.contains("[2:v]format=rgba,scale=540:960,loop=loop=29:size=1:start=0,settb=1/30,setpts=N[title];[cv0][title]overlay"),
            "{graph}"
        );
        assert!(graph.contains("[4:a]volume"), "{graph}");
    }

    #[test]
    fn watermark_goes_on_top_for_the_whole_video_and_shifts_the_music_input() {
        let mut with = composition(Some(title(0.0)));
        with.captions = vec![caption(1, None)];
        with.music = Some(music());
        with.watermark = Some(Watermark {
            image: "mark.png".into(),
            opacity: 0.7,
        });
        let graph = filter_graph(&with, Quality::Preview);
        // Inputs: two clips, the title (2), the caption (3), the
        // watermark (4), the music (5).
        assert!(
            graph.contains(
                "[4:v]format=rgba,scale=540:960,colorchannelmixer=aa=0.700,loop=loop=119:size=1:start=0,settb=1/30,setpts=N[mark];\
                 [titled][mark]overlay=0:0[marked];[marked]null[v];"
            ),
            "{graph}"
        );
        assert!(graph.contains("[5:a]volume"), "{graph}");
        let args = args(&with, Quality::Export, Path::new("out.mp4"));
        let input = args.iter().position(|a| a == "mark.png").unwrap();
        assert_eq!(args[input - 1], "-i");
        assert!(!args.contains(&"-loop".to_string()));
    }

    #[test]
    fn slowed_segments_last_longer_in_whole_frames() {
        let mut composition = composition(None);
        composition.clips[0] = Segment {
            trim: Some((0.4, 1.6)),
            speed: 0.9,
            ..Segment::whole("a.mov".into(), 2.0)
        };
        composition.clips[1].speed = 0.9;
        // 1.2 s → 40 frames; the untrimmed 2 s → 66.7, so 67 frames.
        assert_eq!(composition.clips[0].length(), 40.0 / 30.0);
        assert_eq!(composition.clips[1].length(), 67.0 / 30.0);
        assert!((composition.length() - 107.0 / 30.0).abs() < 1e-9);

        let graph = filter_graph(&composition, Quality::Export);
        assert!(
            graph.starts_with(
                "[0:v]trim=start=0.4:end=1.6,setpts=PTS-STARTPTS,\
                 setpts=PTS/0.9,fps=30,tpad=stop_mode=clone:stop=1,trim=end_frame=40,"
            ),
            "{graph}"
        );
        assert!(
            graph.contains(&format!(
                "[0:a]atrim=start=0.4:end=1.6,asetpts=PTS-STARTPTS,\
                 atempo=0.9,apad=whole_dur={len},atrim=end={len},\
                 afade=t=in:d=0.03,afade=t=out:st=1.3033:d=0.03[s0a];",
                len = 40.0 / 30.0
            )),
            "{graph}"
        );
        assert!(
            graph.contains("[1:a]atempo=0.9,apad=whole_dur="),
            "an untrimmed slowed clip still slows its sound: {graph}"
        );
    }

    #[test]
    fn trims_and_mutes_only_the_segments_that_ask() {
        let composition = Composition {
            watermark: None,
            captions: Vec::new(),
            grade: Grade::default(),
            shape: Shape::Portrait,
            fill: Fill::Crop,
            transition: Join::CUT,
            original: 1.0,
            music: None,
            clips: vec![
                Segment {
                    path: "a.mov".into(),
                    duration: 2.0,
                    trim: Some((0.51, 1.5)),
                    muted: false,
                    crop_offset: 0.5,
                    speed: 1.0,
                },
                Segment::whole("b.mov".into(), 2.0),
                Segment {
                    path: "c.mov".into(),
                    duration: 2.0,
                    trim: None,
                    muted: true,
                    crop_offset: 0.5,
                    speed: 1.0,
                },
            ],
            title: None,
        };
        assert_eq!(
            filter_graph(&composition, Quality::Export),
            "[0:v]trim=start=0.5:end=1.5,setpts=PTS-STARTPTS,\
             scale=1080:1920:force_original_aspect_ratio=increase:flags=lanczos,\
             crop=1080:1920,setsar=1[s0v];\
             [0:a]atrim=start=0.5:end=1.5,asetpts=PTS-STARTPTS,\
             afade=t=in:d=0.03,afade=t=out:st=0.9700:d=0.03[s0a];"
                .to_string()
                + &fit(1, 1080, 1920)
                + &fit(2, 1080, 1920)
                + "[2:a]volume=0[s2a];\
                   [s0v][s0a][s1v][1:a][s2v][s2a]concat=n=3:v=1:a=1[joined][a0];\
                   [joined]null[v];[a0]alimiter=limit=0.89[a]"
        );
    }

    #[test]
    fn preview_fits_clips_and_title_at_half_size() {
        let graph = filter_graph(&composition(Some(title(0.0))), Quality::Preview);
        assert_eq!(
            graph,
            fit(0, 540, 960)
                + &fit(1, 540, 960)
                + "[s0v][0:a][s1v][1:a]concat=n=2:v=1:a=1[joined][a0];\
                   [2:v]format=rgba,scale=540:960,loop=loop=29:size=1:start=0,settb=1/30,setpts=N[title];\
                   [joined][title]overlay=0:0:eof_action=pass[titled];\
                   [titled]null[v];[a0]alimiter=limit=0.89[a]"
        );
        assert!(encoder_args(Quality::Preview).contains(&"ultrafast".to_string()));
    }

    #[test]
    fn grades_before_the_title() {
        let mut graded = composition(Some(title(0.0)));
        graded.grade.saturation = 0.5;
        let eq = "eq=brightness=0.000:contrast=1.000:saturation=0.500";
        assert!(filter_graph(&graded, Quality::Export).contains(&format!(
            "[joined]{eq}[graded];[2:v]format=rgba,loop=loop=29:size=1:start=0,settb=1/30,setpts=N[title];[graded][title]overlay"
        )));
        assert!(filter_graph(&graded, Quality::Preview).contains(&format!("[joined]{eq}[graded];")));
    }

    #[test]
    fn crossfades_chain_each_join() {
        let mut three = composition(None);
        three.clips.push(Segment::whole("c.mov".into(), 2.0));
        three.transition.seconds = 0.3;
        assert!(filter_graph(&three, Quality::Export).ends_with(
            "[s0v]settb=AVTB[t0v];[s1v]settb=AVTB[t1v];\
             [t0v][t1v]xfade=transition=fade:duration=0.300000:offset=1.700000[x1v];\
             [0:a][1:a]acrossfade=d=0.300000[x1a];\
             [s2v]settb=AVTB[t2v];\
             [x1v][t2v]xfade=transition=fade:duration=0.300000:offset=3.400000[joined];\
             [x1a][2:a]acrossfade=d=0.300000[a0];\
             [joined]null[v];[a0]alimiter=limit=0.89[a]"
        ));
        assert!((three.length() - 5.4).abs() < 1e-9);

        three.transition.style = "fadeblack";
        let graph = filter_graph(&three, Quality::Export);
        assert_eq!(
            graph.matches("xfade=transition=fadeblack:").count(),
            2,
            "every join"
        );
        assert_eq!(
            graph.matches("acrossfade=d=0.3000").count(),
            2,
            "sound still cross-fades"
        );
    }

    #[test]
    fn crop_offset_moves_the_window() {
        assert_eq!(crop_filter(1080, 1920, 0.5), "crop=1080:1920");
        assert_eq!(
            crop_filter(1920, 1080, 0.0),
            "crop=1920:1080:x=(in_w-out_w)*0:y=(in_h-out_h)*0"
        );
        assert!(crop_filter(1080, 1920, 7.0).contains("*1:"), "clamped");
    }

    #[test]
    fn every_shape_has_a_1080_short_side_and_even_preview() {
        for shape in [
            Shape::Portrait,
            Shape::Photo,
            Shape::Square,
            Shape::Landscape,
        ] {
            let (width, height) = shape.size(Quality::Export);
            assert_eq!(width.min(height), 1080, "{shape:?}");
            let (width, height) = shape.size(Quality::Preview);
            // H.264 with 4:2:0 chroma needs even sides.
            assert!(width % 2 == 0 && height % 2 == 0, "{shape:?}");
        }
        let mut photo = composition(None);
        photo.shape = Shape::Photo;
        assert!(filter_graph(&photo, Quality::Export).starts_with(&fit(0, 1080, 1440)));
    }

    #[test]
    fn landscape_frames_are_wide() {
        let mut wide = composition(None);
        wide.shape = Shape::Landscape;
        assert!(filter_graph(&wide, Quality::Export).starts_with(&fit(0, 1920, 1080)));
        assert!(filter_graph(&wide, Quality::Preview).starts_with(&fit(0, 960, 540)));
    }

    #[test]
    fn black_and_blur_fills_keep_the_whole_picture() {
        let mut black = composition(None);
        black.fill = Fill::Black;
        assert!(filter_graph(&black, Quality::Export).starts_with(
            "[0:v]scale=1080:1920:force_original_aspect_ratio=decrease:force_divisible_by=2\
             :flags=lanczos,pad=1080:1920:(ow-iw)/2:(oh-ih)/2,setsar=1[s0v];"
        ));

        let mut blur = composition(None);
        blur.fill = Fill::Blur;
        let graph = filter_graph(&blur, Quality::Export);
        // The backdrop is blurred at 1/6 size (180×320) and scaled back up.
        assert!(
            graph.starts_with("[0:v]split[s0f][s0b];[s0b]scale=180:320"),
            "{graph}"
        );
        assert!(graph.contains("boxblur=luma_radius=18"), "{graph}");
        assert!(
            graph.contains("[s0g][s0c]overlay=(W-w)/2:(H-h)/2[s0v];"),
            "{graph}"
        );
        let preview = filter_graph(&blur, Quality::Preview);
        assert!(
            preview.contains("boxblur=luma_radius=9"),
            "same look at half size"
        );
    }

    #[test]
    fn joins_are_judged_per_pair_and_leave_each_clip_clear() {
        let mut four = composition(None);
        four.clips = ["a.mov", "b.mov", "c.mov", "d.mov"]
            .map(|p| Segment::whole(p.into(), 2.0))
            .into();
        four.transition.seconds = 0.5;
        assert_eq!(four.joins(), vec![0.5, 0.5, 0.5]);

        // A 1.2 s clip can give up 0.2 s each side and still show 0.8 s
        // whole; its neighbours' joins shrink, the last one doesn't.
        four.clips[1].trim = Some((0.0, 1.2));
        let joins = four.joins();
        assert!((joins[0] - 0.2).abs() < 1e-9 && (joins[1] - 0.2).abs() < 1e-9);
        assert_eq!(joins[2], 0.5, "untouched by the short clip");
        assert!((four.length() - (7.2 - 0.9)).abs() < 1e-9);

        // Under 0.1 s a join is a cut.
        four.clips[1].trim = Some((0.0, 0.9));
        assert_eq!(&four.joins()[..2], &[0.0, 0.0]);
        four.transition.seconds = 0.11;
        assert!(
            (four.joins()[2] - 0.1).abs() < 1e-9,
            "3 frames, rounded down"
        );
        four.clips.truncate(1);
        assert!(four.joins().is_empty(), "nothing to join");
    }

    fn music() -> Music {
        Music {
            path: "song.flac".into(),
            volume: 0.8,
        }
    }

    #[test]
    fn music_loops_after_the_title_input_and_fades_out() {
        let mut with_music = composition(Some(title(0.0)));
        with_music.original = 0.0;
        with_music.music = Some(music());
        let graph = filter_graph(&with_music, Quality::Export);
        assert!(graph.ends_with(
            "[a0]volume=0.000[orig];\
             [3:a]volume=0.800,afade=t=in:d=0.3,afade=t=out:st=2.000:d=2.000[music];\
             [orig][music]amix=inputs=2:duration=first:normalize=0[mixed];\
             [mixed]alimiter=limit=0.89[a]"
        ));
        let args = args(&with_music, Quality::Export, "out.mp4".as_ref());
        let input = args.iter().position(|a| a == "song.flac").unwrap();
        assert_eq!(args[input - 3..input], ["-stream_loop", "-1", "-i"]);

        // Without a title the music is the input right after the clips.
        let mut mixed = composition(None);
        mixed.original = 1.5;
        mixed.music = Some(music());
        let graph = filter_graph(&mixed, Quality::Export);
        assert!(graph.contains("[2:a]volume=0.800"));
        assert!(graph.contains("[a0]volume=1.500[orig]"));

        // At its own level the clips' sound goes into the mix untouched.
        mixed.original = 1.0;
        let graph = filter_graph(&mixed, Quality::Export);
        assert!(!graph.contains("[orig]"), "{graph}");
        assert!(graph.contains("[a0][music]amix"), "{graph}");
    }

    #[test]
    fn short_music_fades_over_half_the_video() {
        let mut short = composition(None);
        for clip in &mut short.clips {
            clip.trim = Some((0.0, 0.5));
        }
        short.music = Some(music());
        assert!(filter_graph(&short, Quality::Export).contains("afade=t=out:st=0.500:d=0.500"));
    }

    /// Per-frame PSNR of `a` against `b`; identical frames give infinity.
    fn frame_psnr(a: &Path, b: &Path) -> Vec<f64> {
        let output = Tool::Ffmpeg
            .run([
                "-v".as_ref(),
                "error".as_ref(),
                "-i".as_ref(),
                a.as_os_str(),
                "-i".as_ref(),
                b.as_os_str(),
                "-lavfi".as_ref(),
                "psnr=stats_file=-".as_ref(),
                "-f".as_ref(),
                "null".as_ref(),
                "-".as_ref(),
            ] as [&std::ffi::OsStr; 11])
            .unwrap();
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                line.split_whitespace()
                    .find_map(|f| f.strip_prefix("psnr_avg:"))
            })
            .map(|value| value.parse().unwrap_or(f64::INFINITY))
            .collect()
    }

    /// Integrated loudness of `path` between `from` and `to` seconds.
    fn loudness_between(path: &Path, from: f64, to: f64) -> Option<f64> {
        let output = Tool::Ffmpeg
            .run([
                "-hide_banner".to_string(),
                "-i".into(),
                path.to_string_lossy().into_owned(),
                "-af".into(),
                format!("atrim={from}:{to},ebur128=framelog=quiet"),
                "-f".into(),
                "null".into(),
                "-".into(),
            ])
            .unwrap();
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("I:"))
            .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
            .filter(|lufs: &f64| lufs.is_finite())
    }

    #[test]
    fn trims_and_mutes_generated_clips() {
        let dir = std::env::temp_dir().join(format!("hd-live-reel-trim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut clips = Vec::new();
        for i in 0..2 {
            let src = dir.join(format!("src{i}.mov"));
            Tool::Ffmpeg
                .run([
                    "-y",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=640x480:rate=30:duration=2",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=2",
                    "-c:v",
                    "libx264",
                    "-c:a",
                    "pcm_s16le",
                    src.to_str().unwrap(),
                ])
                .unwrap();
            let norm = dir.join(format!("norm{i}.mov"));
            normalize(&src, &norm).unwrap();
            clips.push(norm);
        }
        let out = dir.join("out.mp4");
        let composition = Composition {
            watermark: None,
            captions: Vec::new(),
            grade: Grade::default(),
            shape: Shape::Portrait,
            fill: Fill::Crop,
            transition: Join::CUT,
            original: 1.0,
            music: None,
            clips: vec![
                Segment {
                    path: clips[0].clone(),
                    duration: 2.0,
                    trim: Some((0.5, 1.5)),
                    muted: false,
                    crop_offset: 0.5,
                    speed: 1.0,
                },
                Segment {
                    path: clips[1].clone(),
                    duration: 2.0,
                    trim: None,
                    muted: true,
                    crop_offset: 0.5,
                    speed: 1.0,
                },
            ],
            title: None,
        };
        compose(&composition, Quality::Preview, &out).unwrap();
        let info = crate::ffmpeg::probe(&out).unwrap();
        let first = loudness_between(&out, 0.1, 0.9);
        let second = loudness_between(&out, 1.2, 2.8);
        std::fs::remove_dir_all(&dir).unwrap();

        assert!((info.duration - 3.0).abs() < 0.05, "{}", info.duration);
        assert!(first.is_some_and(|lufs| lufs > -40.0), "{first:?}");
        // ebur128 reports silence as its gating floor, -70 LUFS.
        assert!(second.is_none_or(|lufs| lufs <= -70.0), "muted: {second:?}");
    }

    #[test]
    fn composes_generated_clips() {
        let dir = std::env::temp_dir().join(format!("hd-live-reel-compose-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut clips = Vec::new();
        for (i, size) in ["640x480", "480x640"].iter().enumerate() {
            let src = dir.join(format!("src{i}.mov"));
            Tool::Ffmpeg
                .run([
                    "-y",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("testsrc2=size={size}:rate=30:duration=2"),
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=2",
                    "-c:v",
                    "libx264",
                    "-c:a",
                    "pcm_s16le",
                    src.to_str().unwrap(),
                ])
                .unwrap();
            let norm = dir.join(format!("norm{i}.mov"));
            normalize(&src, &norm).unwrap();
            clips.push(norm);
        }
        let png = dir.join("title.png");
        Tool::Ffmpeg
            .run([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=white@0.5:s=1080x1920,format=rgba",
                "-frames:v",
                "1",
                png.to_str().unwrap(),
            ])
            .unwrap();

        let plain = dir.join("plain.mp4");
        let titled = dir.join("titled.mp4");
        let preview = dir.join("preview.mp4");
        let clips: Vec<Segment> = clips
            .into_iter()
            .map(|clip| Segment::whole(clip, 2.0))
            .collect();
        let without = Composition {
            watermark: None,
            captions: Vec::new(),
            grade: Grade::default(),
            shape: Shape::Portrait,
            fill: Fill::Crop,
            transition: Join::CUT,
            original: 1.0,
            music: None,
            clips: clips.clone(),
            title: None,
        };
        let with = Composition {
            watermark: None,
            captions: vec![Caption {
                image: png.clone(),
                clip: 1,
                show_for: None,
            }],
            grade: Grade::default(),
            shape: Shape::Portrait,
            fill: Fill::Crop,
            transition: Join::CUT,
            original: 1.0,
            music: None,
            clips,
            title: Some(Title {
                image: png.clone(),
                show_for: 1.0,
                fade_out: 0.0,
            }),
        };
        let marked = Composition {
            watermark: Some(Watermark {
                image: png.clone(),
                opacity: 0.6,
            }),
            ..without.clone()
        };
        let watermarked = dir.join("watermarked.mp4");
        compose(&without, Quality::Export, &plain).unwrap();
        compose(&with, Quality::Export, &titled).unwrap();
        compose(&with, Quality::Preview, &preview).unwrap();
        compose(&marked, Quality::Export, &watermarked).unwrap();

        let info = crate::ffmpeg::probe(&titled).unwrap();
        let preview_info = crate::ffmpeg::probe(&preview).unwrap();
        let psnr = frame_psnr(&titled, &plain);
        let marked_info = crate::ffmpeg::probe(&watermarked).unwrap();
        let marked_psnr = frame_psnr(&watermarked, &plain);
        std::fs::remove_dir_all(&dir).unwrap();

        // The watermark covers every frame and does not lengthen the video.
        assert!(
            (marked_info.duration - 4.0).abs() < 0.05,
            "{}",
            marked_info.duration
        );
        assert_eq!(marked_psnr.len(), 120);
        assert!(marked_psnr.iter().all(|&p| p < 25.0), "{marked_psnr:?}");

        assert!((info.duration - 4.0).abs() < 0.05, "{}", info.duration);
        assert!(info.has_audio);
        let video = info.video.unwrap();
        assert_eq!((video.width, video.height), (1080, 1920));
        let preview_video = preview_info.video.unwrap();
        assert_eq!((preview_video.width, preview_video.height), (540, 960));

        // Title on exactly the first second (30 frames), the caption on
        // exactly the second clip (frames 60 on). Both files are lossy
        // encodes, so untouched frames match closely rather than bit for bit.
        assert_eq!(psnr.len(), 120);
        assert!(psnr[..30].iter().all(|&p| p < 20.0), "{:?}", &psnr[..30]);
        assert!(
            psnr[30..60].iter().all(|&p| p > 35.0),
            "{:?}",
            &psnr[30..60]
        );
        assert!(psnr[60..].iter().all(|&p| p < 20.0), "{:?}", &psnr[60..]);
    }

    #[test]
    fn mixes_looped_music_under_generated_clips() {
        let dir =
            std::env::temp_dir().join(format!("hd-live-reel-music-mix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut clips = Vec::new();
        for i in 0..2 {
            let src = dir.join(format!("src{i}.mov"));
            Tool::Ffmpeg
                .run([
                    "-y",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=640x480:rate=30:duration=2",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=2,volume=-20dB",
                    "-c:v",
                    "libx264",
                    "-c:a",
                    "pcm_s16le",
                    src.to_str().unwrap(),
                ])
                .unwrap();
            let norm = dir.join(format!("norm{i}.mov"));
            normalize(&src, &norm).unwrap();
            clips.push(Segment::whole(norm, 2.0));
        }
        // 1.5 s of music under 4 s of video: it has to loop.
        let song = dir.join("song.wav");
        Tool::Ffmpeg
            .run([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=660:duration=1.5,volume=-6dB",
                song.to_str().unwrap(),
            ])
            .unwrap();
        let track = dir.join("song.flac");
        crate::ffmpeg::normalize_music(&song, &track).unwrap();

        let render = |original: f64, music: Option<f64>, name: &str| {
            let out = dir.join(name);
            let composition = Composition {
                watermark: None,
                captions: Vec::new(),
                clips: clips.clone(),
                grade: Grade::default(),
                shape: Shape::Portrait,
                fill: Fill::Crop,
                transition: Join::CUT,
                title: None,
                original,
                music: music.map(|volume| Music {
                    path: track.clone(),
                    volume,
                }),
            };
            compose(&composition, Quality::Preview, &out).unwrap();
            out
        };
        let only_music = render(0.0, Some(1.0), "music.mp4");
        let only_clips = render(1.0, Some(0.0), "clips.mp4");
        let full = render(1.0, None, "full.mp4");
        let half = render(0.5, None, "half.mp4");
        let muted = render(0.0, None, "muted.mp4");
        let duration = crate::ffmpeg::probe(&only_music).unwrap().duration;
        let middle = loudness_between(&only_music, 0.5, 1.5).unwrap();
        let looped = loudness_between(&only_music, 2.0, 2.4).unwrap();
        let tail = loudness_between(&only_music, 3.8, 4.0);
        let clips_lufs = loudness_between(&only_clips, 0.5, 1.5).unwrap();
        let full_lufs = loudness_between(&full, 0.5, 1.5).unwrap();
        let half_lufs = loudness_between(&half, 0.5, 1.5).unwrap();
        let muted_lufs = loudness_between(&muted, 0.5, 1.5);
        let muted_length = crate::ffmpeg::probe(&muted).unwrap().duration;
        std::fs::remove_dir_all(&dir).unwrap();

        // Without music the clips' volume still counts; 0 is silence
        // that keeps the video's length.
        assert!(
            (full_lufs - half_lufs - 6.0).abs() < 1.0,
            "half gain is 6 dB down: {full_lufs} vs {half_lufs}"
        );
        assert!(
            muted_lufs.is_none_or(|l| l < -60.0),
            "silent: {muted_lufs:?}"
        );
        assert!((muted_length - 4.0).abs() < 0.1, "{muted_length}");

        assert!((duration - 4.0).abs() < 0.1, "{duration}");
        assert!((middle - crate::ffmpeg::MUSIC_LUFS).abs() < 2.0, "{middle}");
        assert!(
            looped > middle - 6.0,
            "music keeps playing after 1.5 s: {looped}"
        );
        assert!(
            tail.is_none_or(|t| t < middle - 10.0),
            "fades out: {tail:?}"
        );
        assert!(
            clips_lufs < middle - 8.0,
            "clips' own sound sits lower: {clips_lufs}"
        );
    }

    /// `count` normalized two-second clips with sound, in a new `dir`.
    fn test_clips(dir: &Path, count: usize) -> Vec<Segment> {
        std::fs::create_dir_all(dir).unwrap();
        let mut clips = Vec::new();
        for i in 0..count {
            let src = dir.join(format!("src{i}.mov"));
            Tool::Ffmpeg
                .run([
                    "-y",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=640x480:rate=30:duration=2",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=2",
                    "-c:v",
                    "libx264",
                    "-c:a",
                    "pcm_s16le",
                    src.to_str().unwrap(),
                ])
                .unwrap();
            let norm = dir.join(format!("norm{i}.mov"));
            normalize(&src, &norm).unwrap();
            clips.push(Segment::whole(norm, 2.0));
        }
        clips
    }

    /// `clips` joined by 0.3 s fades where there is room.
    fn faded(clips: Vec<Segment>) -> Composition {
        Composition {
            watermark: None,
            captions: Vec::new(),
            clips,
            shape: Shape::Portrait,
            fill: Fill::Crop,
            transition: Join {
                style: "fade",
                seconds: 0.3,
            },
            grade: Grade::default(),
            title: None,
            original: 1.0,
            music: None,
        }
    }

    #[test]
    fn a_fade_takes_a_slowed_clip_and_starts_on_its_frame() {
        let dir =
            std::env::temp_dir().join(format!("hd-live-reel-slowfade-{}", std::process::id()));
        let mut clips = test_clips(&dir, 2);
        // 31 frames at half speed are 62, on the 1/30 time base slowing
        // leaves, against the next clip's own; the fade starts 53 frames
        // in, a third of a second that few decimals cut short.
        clips[0].trim = Some((0.0, 31.0 / 30.0));
        clips[0].speed = 0.5;
        let composition = faded(clips);
        let out = dir.join("out.mp4");
        compose(&composition, Quality::Preview, &out).unwrap();
        let frames = Tool::Ffprobe
            .run([
                "-v".as_ref(),
                "error".as_ref(),
                "-count_packets".as_ref(),
                "-select_streams".as_ref(),
                "v:0".as_ref(),
                "-show_entries".as_ref(),
                "stream=nb_read_packets".as_ref(),
                "-of".as_ref(),
                "csv=p=0".as_ref(),
                out.as_os_str(),
            ] as [&std::ffi::OsStr; 10])
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(composition.joins(), vec![0.3]);
        // 62 and 60 frames sharing 9.
        assert_eq!(String::from_utf8_lossy(&frames.stdout).trim(), "113");
    }

    #[test]
    fn cut_and_faded_joins_keep_sound_with_picture() {
        let dir = std::env::temp_dir().join(format!("hd-live-reel-xfade-{}", std::process::id()));
        let mut clips = test_clips(&dir, 4);
        // Too short to give up time to a join: cuts either side of it, then
        // a fade, which has to meet the cuts' time base.
        clips[1].trim = Some((0.5, 1.4));
        let composition = faded(clips);
        let out = dir.join("out.mp4");
        compose(&composition, Quality::Preview, &out).unwrap();
        let streams = Tool::Ffprobe
            .run([
                "-v".as_ref(),
                "error".as_ref(),
                "-show_entries".as_ref(),
                "stream=codec_type,duration".as_ref(),
                "-of".as_ref(),
                "csv=p=0".as_ref(),
                out.as_os_str(),
            ] as [&std::ffi::OsStr; 7])
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();

        // 2 + 0.9 + 2 + 2 seconds with one 0.3 s overlap.
        assert_eq!(composition.joins(), vec![0.0, 0.0, 0.3]);
        let expected = composition.length();
        assert!((expected - 6.6).abs() < 1e-9);
        let durations: Vec<f64> = String::from_utf8_lossy(&streams.stdout)
            .lines()
            .filter_map(|line| line.split(',').nth(1)?.parse().ok())
            .collect();
        assert_eq!(durations.len(), 2, "video and audio");
        for d in durations {
            assert!((d - expected).abs() < 0.05, "{d} vs {expected}");
        }
    }

    #[test]
    fn renders_every_fill_in_both_shapes() {
        let dir = std::env::temp_dir().join(format!("hd-live-reel-fills-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.mov");
        Tool::Ffmpeg
            .run([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x480:rate=30:duration=1",
                "-c:v",
                "libx264",
                src.to_str().unwrap(),
            ])
            .unwrap();
        let norm = dir.join("norm.mov");
        let duration = normalize(&src, &norm).unwrap().duration;

        let mut sizes = Vec::new();
        for shape in [
            Shape::Portrait,
            Shape::Photo,
            Shape::Square,
            Shape::Landscape,
        ] {
            for fill in [Fill::Crop, Fill::Black, Fill::Blur] {
                let out = dir.join(format!("{shape:?}-{fill:?}.mp4"));
                let composition = Composition {
                    watermark: None,
                    captions: Vec::new(),
                    clips: vec![Segment::whole(norm.clone(), duration)],
                    shape,
                    fill,
                    transition: Join::CUT,
                    grade: Grade::default(),
                    title: None,
                    original: 1.0,
                    music: None,
                };
                compose(&composition, Quality::Preview, &out).unwrap();
                let video = crate::ffmpeg::probe(&out).unwrap().video.unwrap();
                sizes.push((shape, fill, video.width, video.height));
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();

        for (shape, fill, width, height) in sizes {
            assert_eq!(
                (width, height),
                shape.size(Quality::Preview),
                "{shape:?} {fill:?}"
            );
        }
    }
}
