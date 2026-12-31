// What is on the connected iPhone, plus thumbnails as they arrive. Kept
// above the picker so reopening it is instant.
import { useCallback, useRef, useState } from "react";
import { cachedThumbnails, fileUrl, listIphoneMedia, thumbnails, type MediaItem, type Thumbnail } from "../api";

export type Library =
  | { state: "idle" | "loading" }
  | { state: "error"; message: string }
  /** `readAt`: when the phone was last read. `rereading`: a reread is
   * under way while these items stay up. */
  | { state: "ready"; items: MediaItem[]; readAt: Date; rereading: boolean };

/** Thumbnails asked of the phone per helper call. It answers ~40 ms each,
 * and what the picker shows can only jump the queue between two calls. */
const BATCH = 50;

export function useLibrary() {
  const [library, setLibrary] = useState<Library>({ state: "idle" });
  /** Asset id → URL of its thumbnail. */
  const [thumbs, setThumbs] = useState<Record<string, string>>({});
  /** Ids asked for, so none is fetched twice. */
  const requested = useRef(new Set<string>());
  /** Ids still to be fetched from the phone, in the order asked. */
  const queue = useRef<string[]>([]);
  /** Ids fetched before the rest of the queue: what the picker shows. */
  const wanted = useRef(new Set<string>());
  const fetching = useRef(false);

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

  const show = useCallback((found: Thumbnail[]) => {
    setThumbs((current) => {
      const next = { ...current };
      for (const t of found) if (t.path) next[t.id] = fileUrl(t.path);
      return next;
    });
  }, []);

  /** Empties the queue through the phone, a batch at a time. */
  const fetchQueued = useCallback(async () => {
    if (fetching.current) return;
    fetching.current = true;
    while (queue.current.length > 0) {
      const first = queue.current.filter((id) => wanted.current.has(id));
      const batch = (first.length > 0 ? first : queue.current).slice(0, BATCH);
      const taken = new Set(batch);
      queue.current = queue.current.filter((id) => !taken.has(id));
      try {
        const results = await thumbnails(batch);
        // Ones the phone did not deliver are asked for again next time.
        for (const t of results) if (!t.path) requested.current.delete(t.id);
        show(results);
      } catch {
        // Phone gone or locked: allow a later retry, of what is still
        // queued too, or those photos would stay blank until a restart.
        [...batch, ...queue.current].forEach((id) => requested.current.delete(id));
        queue.current = [];
      }
    }
    fetching.current = false;
  }, [show]);

  /** Shows the thumbnails of `ids`: those already on the Mac at once, so
   * they never wait behind a new photo's trip to the phone, and the rest
   * from the phone in the order asked. With `first`, these ids go to the
   * phone before anything else queued, until the next call with `first`. */
  const loadThumbs = useCallback(
    async (ids: string[], first = false) => {
      if (first) wanted.current = new Set(ids);
      const todo = ids.filter((id) => !requested.current.has(id));
      if (todo.length === 0) return;
      todo.forEach((id) => requested.current.add(id));
      // If this fails, the phone pass covers them all.
      const cached = await cachedThumbnails(todo).catch((): Thumbnail[] => []);
      show(cached);
      const seen = new Set(cached.map((t) => t.id));
      queue.current.push(...todo.filter((id) => !seen.has(id)));
      void fetchQueued();
    },
    [show, fetchQueued],
  );

  return { library, thumbs, refresh, loadThumbs };
}
