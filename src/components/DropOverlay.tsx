import * as stylex from "@stylexjs/stylex";
import type { ClipsProgress } from "../api";
import { colors, layout, shadows } from "../tokens.stylex";
import { Button, ui, withStyle } from "../ui";

/** What the window shows while files are dragged in, or clips from the
 * phone or the Mac are prepared. */
export type Drop =
  /** `into`: the lost clip, e.g. "第 3 段", that a drop puts back. */
  | { step: "hover"; into: string | null }
  | { step: "adding"; progress: ClipsProgress | null }
  | { step: "message"; text: string };

// Slides a short piece along the bar while there is no share to show.
const sweep = stylex.keyframes({
  from: { transform: "translateX(-100%)" },
  to: { transform: "translateX(340%)" },
});

const styles = stylex.create({
  // Below the toolbar, like the picker, so the window keeps its title.
  scrim: {
    position: "absolute",
    top: layout.toolbarHeight,
    right: 0,
    bottom: 0,
    left: 0,
    zIndex: 30,
    display: "grid",
    placeItems: "center",
    backgroundColor: "rgba(0, 0, 0, 0.35)",
  },
  target: {
    position: "absolute",
    inset: 12,
    borderWidth: 2,
    borderStyle: "dashed",
    borderColor: colors.accent,
    borderRadius: 14,
    backgroundColor: colors.accentSoft,
    pointerEvents: "none",
  },
  card: {
    position: "relative",
    width: 340,
    padding: 20,
    borderRadius: 12,
    backgroundColor: colors.window,
    boxShadow: shadows.window,
    textAlign: "center",
  },
  heading: {
    margin: 0,
    fontSize: 15,
  },
  // Small: a title, one number and the bar.
  progress: {
    width: 300,
    paddingTop: 18,
    paddingRight: 20,
    paddingBottom: 20,
    paddingLeft: 20,
    textAlign: "left",
  },
  progressHead: {
    display: "flex",
    justifyContent: "space-between",
    alignItems: "baseline",
    marginBottom: 12,
  },
  progressTitle: {
    margin: 0,
    fontSize: 13,
    fontWeight: 600,
  },
  share: {
    color: colors.muted,
    fontSize: 12,
    fontVariantNumeric: "tabular-nums",
  },
  track: {
    height: 4,
    borderRadius: 2,
    backgroundColor: colors.surface2,
    overflow: "hidden",
  },
  fill: {
    display: "block",
    height: "100%",
    borderRadius: 2,
    backgroundColor: colors.accent,
    transition: "width 0.2s linear",
  },
  sweeping: {
    width: "30%",
    animationName: sweep,
    animationDuration: "1.2s",
    animationTimingFunction: "ease-in-out",
    animationIterationCount: "infinite",
  },
  actions: {
    display: "flex",
    justifyContent: "center",
    marginTop: 16,
  },
});

interface Props {
  drop: Drop | null;
  onDismiss: () => void;
}

export function DropOverlay({ drop, onDismiss }: Props) {
  if (!drop) return null;
  return (
    <div {...stylex.props(styles.scrim)}>
      {drop.step === "hover" && <div {...stylex.props(styles.target)} />}
      <div {...stylex.props(styles.card, drop.step === "adding" && styles.progress)}>
        {drop.step === "hover" &&
          (drop.into ? (
            <>
              <h2 {...stylex.props(styles.heading)}>松开以放回{drop.into}</h2>
              <p {...stylex.props(ui.note)}>剪辑、字幕和位置都会保留</p>
            </>
          ) : (
            <>
              <h2 {...stylex.props(styles.heading)}>松开以添加</h2>
              <p {...stylex.props(ui.note)}>视频、Live Photo（同名的照片和 MOV）或整个文件夹</p>
            </>
          ))}
        {drop.step === "adding" && <Adding progress={drop.progress} />}
        {drop.step === "message" && (
          <>
            <p>{drop.text}</p>
            <div {...stylex.props(styles.actions)}>
              <Button variant="primary" onClick={onDismiss}>
                好
              </Button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

/** "正在添加 3 段", the share of the whole batch done, and a bar. While
 * the phone copies or files are looked through there is no share yet, so
 * the bar sweeps instead. */
function Adding({ progress }: { progress: ClipsProgress | null }) {
  const share =
    progress?.stage === "normalizing" && progress.total ? (progress.done + progress.current) / progress.total : null;
  return (
    <>
      <div {...stylex.props(styles.progressHead)}>
        <h2 {...stylex.props(styles.progressTitle)}>{progress ? `正在添加 ${progress.total} 段` : "正在添加…"}</h2>
        {share !== null && <span {...stylex.props(styles.share)}>{Math.round(share * 100)}%</span>}
      </div>
      <div {...stylex.props(styles.track)}>
        {share === null ? (
          <span {...stylex.props(styles.fill, styles.sweeping)} />
        ) : (
          <span {...withStyle(stylex.props(styles.fill), { width: `${share * 100}%` })} />
        )}
      </div>
    </>
  );
}
