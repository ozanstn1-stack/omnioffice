import { Suspense, lazy, memo, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Spinner } from "../../components/ui";
import { pagePreview, type TextRunInfo } from "../../lib/api";
import { previewPixelRatio, previewRasterWidth } from "../../lib/format";
import { useT } from "../../lib/i18n";
import type { ReaderRotation } from "../../lib/reader-search";
import { sharedPreviewQueue } from "../../lib/thumb-cache";
import { tileGrid, type TileRequest, type TileRequestQueue } from "../../lib/tiles";
import type { PageGeometry, Thumbnail } from "../../lib/types";
import { ReaderTiles, rememberPreview, type CachedPreview } from "./ReaderTiles";

const ReaderTextLayer = lazy(() => import("./ReaderTextLayer").then((module) => ({ default: module.ReaderTextLayer })));

export const ReaderPage = memo(function ReaderPage({
  docId,
  path,
  page,
  geometry,
  width,
  password,
  cache,
  tileCache,
  tileQueue,
  register,
  highlight,
  runs,
  showTextLayer,
  themeFilter,
  rotation,
  searchQuery,
  matchCase,
  activeMatchOnPage,
  formOverlay,
}: {
  docId: string;
  path: string;
  page: number;
  geometry: PageGeometry;
  /** CSS width the page is laid out at; the raster is requested in physical px. */
  width: number;
  password?: string;
  cache: Map<number, CachedPreview>;
  tileCache: Map<string, string>;
  tileQueue: TileRequestQueue<Thumbnail>;
  register: (page: number, element: HTMLDivElement | null) => void;
  highlight?: string;
  /** PDF text runs for this page, for the selectable overlay. */
  runs?: readonly TextRunInfo[];
  showTextLayer?: boolean;
  themeFilter?: string;
  rotation?: ReaderRotation;
  searchQuery?: string;
  matchCase?: boolean;
  activeMatchOnPage?: number | null;
  formOverlay?: ReactNode;
}) {
  const t = useT();
  const rot = rotation ?? 0;
  const sideways = rot === 90 || rot === 270;
  const ratio = geometry.display_height_pt / Math.max(1, geometry.display_width_pt);
  const stageWidth = sideways ? Math.min(width, Math.round(width / Math.max(0.25, ratio))) : width;
  const stageHeight = Math.round(stageWidth * ratio);
  const frameHeight = sideways ? stageWidth : stageHeight;
  const requestedWidth = previewRasterWidth(stageWidth);
  const pixelRatio = previewPixelRatio();
  const grid = useMemo(
    () => tileGrid(geometry.display_width_pt, geometry.display_height_pt, stageWidth, pixelRatio),
    [geometry.display_height_pt, geometry.display_width_pt, pixelRatio, stageWidth],
  );
  const [fetched, setFetched] = useState<CachedPreview | null>(null);
  const [failed, setFailed] = useState(false);
  const elementRef = useRef<HTMLDivElement | null>(null);
  const requested = useRef(false);

  const cached = cache.get(page) ?? null;
  const shown: CachedPreview | null = fetched && (!cached || fetched.width >= cached.width) ? fetched : cached;
  const covered = (shown?.width ?? 0) >= requestedWidth;

  useEffect(() => {
    if (covered) return;
    const element = elementRef.current;
    if (!element) return;
    requested.current = false;
    let cancelled = false;
    let activeRequest: TileRequest<Thumbnail> | null = null;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((entry) => entry.isIntersecting) || requested.current) return;
        requested.current = true;
        activeRequest = sharedPreviewQueue.request(`${docId}|p:${page}:${requestedWidth}`, () =>
          pagePreview(path, page, requestedWidth, password, "jpeg", 95),
        );
        void activeRequest.promise.then(
          (preview) => {
            if (cancelled) return;
            rememberPreview(cache, page, { width: requestedWidth, src: preview.dataUrl });
            setFetched({ width: requestedWidth, src: preview.dataUrl });
            setFailed(false);
          },
          () => {
            if (!cancelled) setFailed(true);
          },
        );
      },
      { rootMargin: requestedWidth > 1600 ? "200px 0px" : "900px 0px" },
    );
    observer.observe(element);
    return () => {
      cancelled = true;
      activeRequest?.cancel();
      observer.disconnect();
      requested.current = false;
    };
  }, [cache, covered, docId, page, password, path, requestedWidth]);

  const src = shown?.src ?? null;
  const sidewaysMargin = sideways ? Math.round((frameHeight - stageHeight) / 2) : undefined;

  return (
    <div
      ref={(node) => {
        elementRef.current = node;
        register(page, node);
      }}
      data-page={page}
      data-rotation={rot}
      data-reader-stage="true"
      className="card overflow-hidden shrink-0"
      style={{
        width: stageWidth,
        minHeight: stageHeight,
        background: "white",
        position: "relative",
        filter: themeFilter,
        transform: rot ? `rotate(${rot}deg)` : undefined,
        transformOrigin: "center center",
        marginTop: sidewaysMargin,
        marginBottom: sidewaysMargin,
      }}
    >
      {src ? (
        <img
          src={src}
          alt={t("common.pageAlt", { page })}
          width={stageWidth}
          style={{ display: "block", width: "100%", height: "auto", userSelect: "none", WebkitUserSelect: "none" }}
          draggable={false}
        />
      ) : failed ? (
        <div className="flex items-center justify-center text-sm muted" style={{ height: stageHeight }}>
          —
        </div>
      ) : (
        <div className="flex items-center justify-center" style={{ height: stageHeight }}>
          <Spinner size={22} />
        </div>
      )}
      {grid ? (
        <ReaderTiles
          docId={docId}
          path={path}
          page={page}
          password={password}
          grid={grid}
          cssWidth={stageWidth}
          cache={tileCache}
          queue={tileQueue}
        />
      ) : null}
      {showTextLayer && runs && runs.length > 0 ? (
        <Suspense fallback={null}>
          <ReaderTextLayer
            runs={runs}
            geometry={geometry}
            width={stageWidth}
            searchQuery={searchQuery}
            matchCase={matchCase}
            activeMatchOnPage={activeMatchOnPage}
          />
        </Suspense>
      ) : null}
      {formOverlay ?? null}
      {highlight ? (
        <div
          className="px-3 py-1.5 text-[12px] muted border-t"
          style={{ borderColor: "var(--border)", background: "var(--surface)" }}
        >
          {highlight}
        </div>
      ) : null}
    </div>
  );
});
