// What is on the connected iPhone, plus thumbnails as they arrive. Kept
// above the picker so reopening it is instant.
import { useCallback, useRef, useState } from "react";
import { fileUrl, listIphoneMedia, thumbnails, type MediaItem } from "../api";

export type Library =
  | { state: "idle" | "loading" }
  | { state: "error"; message: string }
  /** `readAt`: when the phone was last read. `rereading`: a reread is
   * under way while these items stay up. */
  | { state: "ready"; items: MediaItem[]; readAt: Date; rereading: boolean };

/** Thumbnails requested per helper call; the phone answers ~40 ms each. */
const BATCH = 100;

export function useLibrary() {
  const [library, setLibrary] = useState<Library>({ state: "idle" });
  /** Asset id → URL of its thumbnail. */
  const [thumbs, setThumbs] = useState<Record<string, string>>({});
  const requested = useRef(new Set<string>());

  /** Rereads the phone. Photos already listed stay up until the answer
   * arrives, so the picker doesn't blank out; a `quiet` reread, such as an
   * automatic retry, also leaves an error or the first read's spinner up. */
  const refresh = useCallback(async (quiet = false) => {
    setLibrary((current) =>
      current.state === "ready" ? { ...current, rereading: true } : quiet ? current : { state: "loading" },
    );
    try {
      setLibrary({ state: "ready", items: await listIphoneMedia(), readAt: new Date(), rereading: false });
    } catch (e) {
      setLibrary({ state: "error", message: String(e) });
    }
  }, []);

  /** Fetches thumbnails for `ids` in order, a batch at a time. */
  const loadThumbs = useCallback(async (ids: string[]) => {
    const todo = ids.filter((id) => !requested.current.has(id));
    todo.forEach((id) => requested.current.add(id));
    for (let i = 0; i < todo.length; i += BATCH) {
      const batch = todo.slice(i, i + BATCH);
      try {
        const results = await thumbnails(batch);
        // Ones the phone did not deliver are asked for again next time.
        for (const t of results) if (!t.path) requested.current.delete(t.id);
        setThumbs((current) => {
          const next = { ...current };
          for (const t of results) if (t.path) next[t.id] = fileUrl(t.path);
          return next;
        });
      } catch {
        // Phone gone or locked: allow a later retry, of the batches not
        // reached too, or their photos would stay blank until a restart.
        todo.slice(i).forEach((id) => requested.current.delete(id));
        return;
      }
    }
  }, []);

  return { library, thumbs, refresh, loadThumbs };
}
