import { useEffect, useRef, useState } from "react";
import { pageTile } from "../../lib/api";
import { clamp } from "../../lib/format";
import {
  TILE_VIEW_MARGIN,
  TileRequestQueue,
  rememberTile,
  sameTiles,
  tileKey,
  tilesInView,
  visibleLayerRect,
  type TileGrid,
  type TileSpec,
} from "../../lib/tiles";
import type { Thumbnail } from "../../lib/types";

/** Clamps a reader zoom factor to the range the buttons and pinch produce. */
export function clampReaderZoom(value: number): number {
  if (!Number.isFinite(value)) return 1;
  return clamp(Number(value.toFixed(2)), 0.25, 4);
}

/** The zoom a two-finger pinch asks for: the distance ratio applied to the zoom the gesture started with. */
export function pinchZoomValue(startZoom: number, startDistance: number, distance: number): number {
  if (!Number.isFinite(distance) || !Number.isFinite(startDistance) || startDistance <= 0) return startZoom;
  return clampReaderZoom(startZoom * (distance / startDistance));
}

/** Double-tap toggles between fit width and 200 %, like mobile PDF readers. */
export function doubleTapZoom(current: number | "fit"): number | "fit" {
  return current === 2 ? "fit" : 2;
}

export interface CachedPreview {
  /** Raster width the bitmap was rendered at (physical pixels). */
  width: number;
  src: string;
}

/** Preview cache cap per document; one entry per page, LRU-evicted. */
export const MAX_PREVIEW_CACHE_ENTRIES = 24;

/** Stores a preview and evicts the least recently used pages beyond the cap. */
export function rememberPreview(
  cache: Map<number, CachedPreview>,
  page: number,
  entry: CachedPreview,
  limit: number = MAX_PREVIEW_CACHE_ENTRIES,
): void {
  cache.delete(page);
  cache.set(page, entry);
  while (cache.size > limit) {
    const oldest = cache.keys().next().value;
    if (oldest === undefined) break;
    cache.delete(oldest);
  }
}

/** The cached preview for a page when it is at least as sharp as `width`. */
export function reusablePreview(cache: Map<number, CachedPreview>, page: number, width: number): CachedPreview | null {
  const entry = cache.get(page);
  return entry && entry.width >= width ? entry : null;
}

/**
 * Sharp tiles over a page whose display needs more pixels than a full-page
 * preview may have. Only the tiles inside the viewport are requested.
 */
export function ReaderTiles({
  docId,
  path,
  page,
  password,
  grid,
  cssWidth,
  cache,
  queue,
}: {
  docId: string;
  path: string;
  page: number;
  password?: string;
  grid: TileGrid;
  cssWidth: number;
  cache: Map<string, string>;
  queue: TileRequestQueue<Thumbnail>;
}) {
  const layerRef = useRef<HTMLDivElement | null>(null);
  const nearRef = useRef(false);
  const [needed, setNeeded] = useState<{ grid: TileGrid; tiles: TileSpec[] }>({ grid, tiles: [] });
  const [, setLoaded] = useState(0);
  const failedRef = useRef(new Set<string>());

  useEffect(() => {
    const layer = layerRef.current;
    if (!layer) return;
    const scroller = layer.closest<HTMLElement>(".reader-scroll");
    let frame = 0;
    let near = false;
    const measure = () => {
      frame = 0;
      const viewport = scroller?.getBoundingClientRect() ?? {
        left: 0,
        top: 0,
        right: window.innerWidth,
        bottom: window.innerHeight,
      };
      const layoutWidth = layer.offsetWidth || cssWidth;
      const view = near ? visibleLayerRect(layer.getBoundingClientRect(), viewport, layoutWidth) : null;
      const tiles = view ? tilesInView(grid, view, layoutWidth) : [];
      setNeeded((current) => (current.grid === grid && sameTiles(current.tiles, tiles) ? current : { grid, tiles }));
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(measure);
    };
    const follow = (on: boolean) => {
      if (on === near) return;
      near = on;
      nearRef.current = on;
      if (on) {
        scroller?.addEventListener("scroll", schedule, { passive: true });
        window.addEventListener("resize", schedule);
      } else {
        scroller?.removeEventListener("scroll", schedule);
        window.removeEventListener("resize", schedule);
      }
      schedule();
    };
    const observer = new IntersectionObserver(
      (entries) => follow(entries[entries.length - 1]?.isIntersecting ?? false),
      { root: scroller, rootMargin: `${TILE_VIEW_MARGIN}px` },
    );
    observer.observe(layer);
    if (nearRef.current) follow(true);
    else schedule();
    return () => {
      observer.disconnect();
      scroller?.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
      if (frame) cancelAnimationFrame(frame);
    };
  }, [cssWidth, grid]);

  const { grid: neededGrid, tiles } = needed;
  useEffect(() => {
    let cancelled = false;
    const requests = tiles.flatMap((tile) => {
      const key = tileKey(docId, page, neededGrid, tile);
      const cached = cache.get(key);
      if (cached !== undefined) {
        rememberTile(cache, key, cached);
        return [];
      }
      if (failedRef.current.has(key)) return [];
      const request = queue.request(key, () => pageTile(path, page, neededGrid.scale, tile, password));
      void request.promise.then(
        (tileImage) => {
          if (cancelled) return;
          rememberTile(cache, key, tileImage.dataUrl);
          setLoaded((count) => count + 1);
        },
        () => {
          if (!cancelled) failedRef.current.add(key);
        },
      );
      return [request];
    });
    return () => {
      cancelled = true;
      for (const request of requests) request.cancel();
    };
  }, [cache, docId, neededGrid, page, password, path, queue, tiles]);

  return (
    <div
      ref={layerRef}
      className="reader-tiles"
      aria-hidden="true"
      style={{
        position: "absolute",
        left: 0,
        top: 0,
        width: "100%",
        aspectRatio: `${grid.width} / ${grid.height}`,
        pointerEvents: "none",
      }}
    >
      {tiles.map((tile) => {
        const key = tileKey(docId, page, neededGrid, tile);
        const src = cache.get(key);
        return src ? (
          <img
            key={key}
            src={src}
            alt=""
            draggable={false}
            style={{
              position: "absolute",
              display: "block",
              left: `${(tile.x / neededGrid.width) * 100}%`,
              top: `${(tile.y / neededGrid.height) * 100}%`,
              width: `${(tile.width / neededGrid.width) * 100}%`,
              height: `${(tile.height / neededGrid.height) * 100}%`,
            }}
          />
        ) : null;
      })}
    </div>
  );
}
