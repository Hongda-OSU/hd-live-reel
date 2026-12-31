// Lays out the opening title, the captions over single clips and the
// watermark on transparent output-sized canvases. FFmpeg overlays the PNGs, so what is
// drawn here is exactly what gets exported.
import type { Caption, Output, Title, TitlePosition, TitleWeight, Watermark } from "./api";
import { FRAME } from "./project";

/** Text never runs wider than this share of the frame. */
const MAX_TEXT_SHARE = 0.86;
const SUBTITLE_SCALE = 0.62;
/** Captions are one line, smaller than the title they take their look from. */
const CAPTION_SCALE = 0.75;

/** CSS font weights for [title, subtitle]; "regular" is the original look. */
const WEIGHTS: Record<TitleWeight, [number, number]> = {
  light: [300, 300],
  regular: [600, 500],
  bold: [800, 700],
};

// Fonts without Chinese glyphs fall back to PingFang for those characters.
const fontSpec = (weight: number, size: number, family: string) =>
  `${weight} ${size}px "${family}", "PingFang SC", -apple-system, sans-serif`;

function fitFont(
  ctx: CanvasRenderingContext2D,
  text: string,
  weight: number,
  size: number,
  family: string,
  maxWidth: number,
) {
  let fitted = size;
  do {
    ctx.font = fontSpec(weight, fitted, family);
    fitted -= 2;
  } while (layOut(ctx, text, fitted + 2).width > maxWidth && fitted > 12);
  return fitted + 2;
}

/** "Devil's" with a typewriter quote, or with the ‘ a Chinese input method
 * types for the first quote, becomes "Devil’s". Only quotes between Latin
 * letters change, so Chinese ‘…’ pairs are left alone. */
function fixApostrophes(text: string) {
  return text.replace(/(?<=[A-Za-z0-9])['‘](?=[A-Za-z])/g, "’");
}

/** Empty space kept right of an apostrophe, as a share of the font size;
 * about what Latin fonts leave. */
const APOSTROPHE_GAP = 0.04;

/** A run of a line and where it starts, from the line's left edge. */
interface Piece {
  text: string;
  x: number;
}

/** Empty space right of the ink of ’ by font, in pixels. */
const apostropheSpaces = new Map<string, number>();

/** Draws ’ in `font` and finds where its ink ends. measureText cannot
 * say: WebKit gives the advance as actualBoundingBoxRight. */
function apostropheSpace(font: string, size: number) {
  const known = apostropheSpaces.get(font);
  if (known !== undefined) return known;
  const canvas = document.createElement("canvas");
  canvas.width = Math.ceil(size);
  canvas.height = Math.ceil(size * 2);
  const ctx = canvas.getContext("2d")!;
  ctx.font = font;
  ctx.textBaseline = "middle";
  ctx.fillText("’", 0, canvas.height / 2);
  const { data, width } = ctx.getImageData(0, 0, canvas.width, canvas.height);
  let inkEnd = 0;
  for (let i = 3; i < data.length; i += 4) if (data[i] > 127) inkEnd = Math.max(inkEnd, ((i >> 2) % width) + 1);
  const space = ctx.measureText("’").width - inkEnd;
  apostropheSpaces.set(font, space);
  return space;
}

/** Cuts `text` after each apostrophe and pulls what follows up to it.
 * PingFang SC leaves 14% of the size empty right of its ’, so "HD’s" read
 * as "HD’ s". Uses the font set on `ctx`. */
function layOut(ctx: CanvasRenderingContext2D, text: string, size: number) {
  const [first, ...rest] = text.split(/(?<=[A-Za-z0-9]’)(?=[A-Za-z])/);
  const pieces: Piece[] = [{ text: first, x: 0 }];
  let width = ctx.measureText(first).width;
  if (rest.length > 0) {
    const tuck = Math.max(0, apostropheSpace(ctx.font, size) - size * APOSTROPHE_GAP);
    for (const piece of rest) {
      pieces.push({ text: piece, x: width - tuck });
      width += ctx.measureText(piece).width - tuck;
    }
  }
  return { pieces, width };
}

/** True for colours dark enough to need a light outline or shadow. */
function isDark(hex: string) {
  const n = parseInt(hex.replace("#", ""), 16);
  const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 110;
}

function drawLine(ctx: CanvasRenderingContext2D, pieces: Piece[], x: number, y: number, size: number, title: Title) {
  const halo = isDark(title.color) ? "255, 255, 255" : "0, 0, 0";
  const fill = () => pieces.forEach((piece) => ctx.fillText(piece.text, x + piece.x, y));
  ctx.fillStyle = title.color;
  if (title.textStyle === "outline") {
    // Half the stroke hides under the fill, so the visible outline is
    // about 5% of the font size.
    ctx.lineWidth = Math.max(4, size * 0.1);
    ctx.strokeStyle = `rgba(${halo}, 0.8)`;
    ctx.lineJoin = "round";
    pieces.forEach((piece) => ctx.strokeText(piece.text, x + piece.x, y));
  } else if (title.textStyle === "shadow") {
    ctx.shadowColor = `rgba(${halo}, 0.55)`;
    ctx.shadowBlur = size * 0.18;
    ctx.shadowOffsetY = size * 0.03;
    fill();
    ctx.shadowColor = "transparent";
    // A piece's shadow fell on the piece before it; the fills below cover
    // that. One piece needs no second coat.
    if (pieces.length === 1) return;
  }
  fill();
}

interface Line {
  text: string;
  weight: number;
  size: number;
}

export function renderTitlePng(title: Title, aspect: Output["aspect"]): Promise<Uint8Array> {
  const [titleWeight, subtitleWeight] = WEIGHTS[title.weight];
  const lines: Line[] = [];
  if (title.text.trim())
    lines.push({ text: fixApostrophes(title.text.trim()), weight: titleWeight, size: title.fontSize });
  if (title.subtitle.trim())
    lines.push({
      text: fixApostrophes(title.subtitle.trim()),
      weight: subtitleWeight,
      size: Math.round(title.fontSize * SUBTITLE_SCALE),
    });
  return renderLines(lines, title, title.position, aspect);
}

/** One line in the title's font, colour and outline, at `caption.position`. */
export function renderCaptionPng(caption: Caption, title: Title, aspect: Output["aspect"]): Promise<Uint8Array> {
  const line = {
    text: fixApostrophes(caption.text.trim()),
    weight: WEIGHTS[title.weight][0],
    size: Math.round(title.fontSize * CAPTION_SCALE),
  };
  return renderLines([line], title, caption.position, aspect);
}

/** Gap between the watermark and the frame's edges, as a share of the
 * short side. */
const WATERMARK_MARGIN = 0.04;

/** The watermark: 鴻鵠誌達 in 刻石录钢笔鹤体, from the portfolio, one
 * character under another against the corner. The font file holds only
 * these four characters (global.css). */
const MARK_TEXT = "鴻鵠誌達";
const MARK_FONT = "Keshilu Pen Crane";
/** Against the chosen size: the pen's strokes are thin, so a size up. */
const MARK_SCALE = 1.3;
/** Each character's advance, as a share of the size. */
const MARK_STEP = 1.08;

/** The text the watermark switch turns on; matches the Rust default. On
 * or off is all it says now: the mark always reads MARK_TEXT. */
export const MARK_NAME = "hd-live-reel";

/** White with a soft shadow, so it reads on bright and dark frames alike;
 * the opacity is applied when the video is composed. */
export async function renderWatermarkPng(watermark: Watermark, aspect: Output["aspect"]): Promise<Uint8Array> {
  const [width, height] = FRAME[aspect];
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d")!;
  const size = watermark.size * MARK_SCALE;
  ctx.font = `400 ${size}px "${MARK_FONT}", "PingFang SC", serif`;
  // A web font draws as the fallback until loaded.
  await document.fonts.load(ctx.font, MARK_TEXT);
  const chars = [...MARK_TEXT];
  const margin = Math.min(width, height) * WATERMARK_MARGIN;
  const left = watermark.position.endsWith("Left");
  const top = watermark.position.startsWith("top");
  const x = left ? margin + size / 2 : width - margin - size / 2;
  const y = top ? margin : height - margin - size * MARK_STEP * chars.length;
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  ctx.shadowColor = "rgba(0, 0, 0, 0.5)";
  ctx.shadowBlur = size * 0.25;
  ctx.shadowOffsetY = size * 0.06;
  ctx.fillStyle = "#ffffff";
  chars.forEach((char, i) => ctx.fillText(char, x, y + i * size * MARK_STEP));
  return encode(canvas);
}

/** Draws `lines` centred around `position` and encodes them as a PNG. */
async function renderLines(
  lines: Line[],
  style: Title,
  position: TitlePosition,
  aspect: Output["aspect"],
): Promise<Uint8Array> {
  const [width, height] = FRAME[aspect];
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d")!;
  // Centred by hand: WebKit's textAlign "center" misplaces lines with an
  // emoji variation selector ("🏀 ☁️" landed 89 px right), though
  // measureText gets their width right.
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";

  for (const line of lines)
    line.size = fitFont(ctx, line.text, line.weight, line.size, style.font, width * MAX_TEXT_SHARE);
  const gap = style.lineGap;
  const blockHeight = lines.reduce((sum, line) => sum + line.size, 0) + gap * (lines.length - 1);
  const centre = position === "top" ? height * 0.2 : position === "bottom" ? height * 0.8 : height / 2;

  let y = centre - blockHeight / 2;
  for (const line of lines) {
    ctx.font = fontSpec(line.weight, line.size, style.font);
    const { pieces, width: lineWidth } = layOut(ctx, line.text, line.size);
    drawLine(ctx, pieces, (width - lineWidth) / 2, y + line.size / 2, line.size, style);
    y += line.size + gap;
  }
  return encode(canvas);
}

async function encode(canvas: HTMLCanvasElement): Promise<Uint8Array> {
  const blob = await new Promise<Blob>((resolve, reject) =>
    canvas.toBlob((b) => (b ? resolve(b) : reject(new Error("could not encode text"))), "image/png"),
  );
  return new Uint8Array(await blob.arrayBuffer());
}
