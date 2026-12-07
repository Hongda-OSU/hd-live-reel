import type { CSSProperties } from "react";
import * as stylex from "@stylexjs/stylex";
import { colors, shadows } from "../tokens.stylex";
import { withStyle } from "../ui";
import type { Output } from "../api";
import type { Playback } from "../hooks/usePlayback";
import { FRAME } from "../project";
import { WarningIcon } from "./WarningIcon";

const styles = stylex.create({
  area: {
    display: "grid",
    minHeight: 0,
    minWidth: 0,
    paddingTop: "18px",
    paddingRight: "18px",
    paddingBottom: "18px",
    paddingLeft: "18px",
    backgroundColor: colors.stage,
  },
  // A size container, so the frame can be sized from the space it has
  // rather than from its contents.
  wrap: {
    display: "grid",
    placeItems: "center",
    minHeight: 0,
    minWidth: 0,
    overflow: "hidden",
    containerType: "size",
  },
  frame: {
    position: "relative",
    borderRadius: 10,
    overflow: "hidden",
    backgroundColor: "#000",
    boxShadow: shadows.stage,
    cursor: "default",
  },
  // As large as fits: the full width, unless that would be too tall.
  // `--ratio` is the frame's width over its height.
  shaped: {
    width: "min(100cqw, 100cqh * var(--ratio))",
    aspectRatio: "var(--ratio)",
  },
  video: {
    display: "block",
    width: "100%",
    height: "100%",
  },
  pill: {
    position: "absolute",
    left: "50%",
    top: 14,
    transform: "translateX(-50%)",
    paddingBlock: "4px",
    paddingInline: "12px",
    borderRadius: 99,
    backgroundColor: "rgba(0, 0, 0, 0.6)",
    color: "#fff",
    fontSize: 11,
    whiteSpace: "nowrap",
    pointerEvents: "none",
  },
  notice: {
    display: "flex",
    alignItems: "center",
    gap: 6,
  },
  // Covers the picture while a lost clip is selected.
  missing: {
    position: "absolute",
    inset: 0,
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    justifyContent: "center",
    gap: 10,
    padding: 24,
    backgroundColor: colors.surface,
    textAlign: "center",
  },
  missingTitle: {
    margin: 0,
    fontSize: 15,
    fontWeight: 600,
  },
  missingText: {
    margin: 0,
    color: colors.muted,
    fontSize: 12,
    lineHeight: 1.5,
  },
  // Where a file from the Mac goes back: the frame itself, outlined.
  dropZone: {
    position: "absolute",
    inset: 16,
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    justifyContent: "center",
    gap: 10,
    padding: 20,
    borderWidth: "1.5px",
    borderStyle: "dashed",
    borderColor: colors.warning,
    borderRadius: 12,
  },
  fileIcon: {
    width: 40,
    height: 40,
    marginBottom: 4,
    fill: "none",
    strokeWidth: 1.6,
    strokeLinecap: "round",
    strokeLinejoin: "round",
  },
  fileSheet: {
    stroke: colors.muted,
  },
  fileArrow: {
    stroke: colors.warning,
  },
  fileName: {
    margin: 0,
    maxWidth: "100%",
    overflowWrap: "anywhere",
    fontFamily: "ui-monospace, Menlo, monospace",
    fontSize: 11,
  },
  missingNote: {
    marginTop: 8,
  },
  errorPill: {
    maxWidth: "90%",
    whiteSpace: "normal",
    borderRadius: 8,
    backgroundColor: "rgba(160, 20, 20, 0.85)",
  },
});

/** A lost clip. One from the Mac goes back by dropping its file on the
 * window; one from the iPhone by 替换… in the inspector, which also holds
 * removing it, so the stage only says what to do. */
export interface MissingView {
  /** "第 3 段". */
  label: string;
  /** The original's last path for a file from the Mac; null for a photo
   * from the iPhone. */
  path: string | null;
}

/** Where `path` was, as Finder names its usual folders. */
function folderLabel(path: string): string {
  const folder = path.slice(0, path.lastIndexOf("/"));
  const home = folder.match(/^\/Users\/[^/]+/)?.[0];
  if (!home) return folder;
  const rest = folder.slice(home.length);
  const named: Record<string, string> = {
    "": "个人文件夹",
    "/Desktop": "桌面",
    "/Downloads": "下载",
    "/Documents": "文稿",
    "/Movies": "影片",
    "/Pictures": "图片",
  };
  return named[rest] ?? `~${rest}`;
}

interface Props {
  /** Playable URL of the latest preview, or null before the first one. */
  src: string | null;
  aspect: Output["aspect"];
  /** Play state; the timeline holds the controls. */
  playback: Playback;
  /** A new preview is being made: the timeline bar says so, and notes
   * about the old one are held back meanwhile. */
  busy: boolean;
  error: string | null;
  /** Which clips the preview leaves out because their originals are
   * lost, e.g. "第 3 段"; null when none are. */
  skipped: string | null;
  /** Set while a lost clip is selected: why, and what to do about it. */
  missing: MissingView | null;
}

/** The preview, as large as fits; a click plays or pauses it. */
export function Stage(props: Props) {
  const { src, aspect, playback, busy, error, skipped, missing } = props;
  const { video, playing } = playback;
  const [frameWidth, frameHeight] = FRAME[aspect];

  return (
    <section {...stylex.props(styles.area)}>
      <div {...stylex.props(styles.wrap)}>
        <div
          onClick={() => src && playback.toggle()}
          {...withStyle(stylex.props(styles.frame, styles.shaped), {
            "--ratio": `${frameWidth} / ${frameHeight}`,
          } as CSSProperties)}
        >
          {src && (
            <video ref={video} key={src} src={src} playsInline {...playback.events} {...stylex.props(styles.video)} />
          )}
          {error && !busy && <div {...stylex.props(styles.pill, styles.errorPill)}>{error}</div>}
          {skipped && !missing && !error && !busy && !playing && (
            <div {...stylex.props(styles.pill, styles.notice)}>
              <WarningIcon size={12} />
              {skipped}原件丢失，预览里先跳过
            </div>
          )}
          {missing && (
            // Covers the preview, so a click on it must not play that.
            <div onClick={(e) => e.stopPropagation()} {...stylex.props(styles.missing)}>
              {missing.path ? (
                <div {...stylex.props(styles.dropZone)}>
                  <svg viewBox="0 0 40 40" aria-hidden {...stylex.props(styles.fileIcon)}>
                    <path d="M11 4h13l7 7v25H11z M24 4v7h7" {...stylex.props(styles.fileSheet)} />
                    <path d="M21 18v10M17 24l4 4 4-4" {...stylex.props(styles.fileArrow)} />
                  </svg>
                  <h3 {...stylex.props(styles.missingTitle)}>把{missing.label}的原件拖到这里</h3>
                  <p {...stylex.props(styles.fileName)}>{missing.path.slice(missing.path.lastIndexOf("/") + 1)}</p>
                  <p {...stylex.props(styles.missingText)}>上次在：{folderLabel(missing.path)}</p>
                  <p {...stylex.props(styles.missingText, styles.missingNote)}>剪辑、字幕和位置都会保留</p>
                </div>
              ) : (
                <>
                  <WarningIcon size={28} />
                  <h3 {...stylex.props(styles.missingTitle)}>{missing.label}的原件找不到了</h3>
                  <p {...stylex.props(styles.missingText)}>
                    缓存被系统清理过。插上 iPhone，用右边的「替换…」重新添加这一张，剪辑和字幕都会保留。
                  </p>
                </>
              )}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
