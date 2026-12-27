import { Suspense, lazy, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  BookOpen,
  ChevronLeft,
  ChevronRight,
  Eye,
  EyeOff,
  Maximize2,
  Minimize2,
  Search,
  ShieldCheck,
  Sparkles,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { isAndroid } from "../lib/mobile";
import { type EdevletVerification } from "../lib/edevlet";
import { openExternalLink } from "../office/calc/open-link";
import { Badge, Button, IconButton, Spinner, useDebounced } from "../components/ui";
import { DropZone } from "../components/files";
import { LoadError } from "../components/load-error";
import { Screen } from "../components/layout";
import { useT } from "../lib/i18n";
import { useTool } from "../lib/useTool";
import { pageText, pdfReaderTextRuns, searchDocument, toAppError, type TextRunInfo } from "../lib/api";
import { readReaderPrefs, writeReaderPrefs } from "../lib/reader-prefs";
import {
  nextReaderTheme,
  readerPageFilter,
  rotateReaderView,
  stepMatchIndex,
  type ReaderLayoutMode,
  type ReaderRotation,
  type ReaderScrollMode,
  type ReaderTheme,
} from "../lib/reader-search";
import type { FieldIssue_Serialize, PdfFormFieldInfo_Serialize } from "../lib/generated/specta";
import { computeReaderLayoutRows, useReaderPageMemory } from "./reader/reader-pro-helpers";
import type { CapturedHighlightSelection } from "./reader/reader-highlight-save";
import { clamp, uid } from "../lib/format";
import { computeVirtualPageRange, pageOffsetTop } from "../lib/virtual-pages";
import { reportError, useJobProgress, useToasts } from "../lib/store";
import { TileRequestQueue, forgetOtherDocuments, tileDocId } from "../lib/tiles";
import type { SearchResponse, TextMatch, Thumbnail } from "../lib/types";
import { setWindowFullscreen, showShortcutHint, useImmersiveReader, useReaderImmersive } from "./reader/immersive";
import type { ReaderSideTab } from "./reader/ReaderSidePanel";
const ReaderPage = lazy(() => import("./reader/ReaderPage").then((module) => ({ default: module.ReaderPage })));

const ReaderSidePanel = lazy(() =>
  import("./reader/ReaderSidePanel").then((module) => ({ default: module.ReaderSidePanel })),
);
const ReaderSignatureBanner = lazy(() =>
  import("./reader/ReaderSignatureBanner").then((module) => ({ default: module.ReaderSignatureBanner })),
);
const ReaderSearchNav = lazy(() =>
  import("./reader/ReaderViewControls").then((module) => ({ default: module.ReaderSearchControls })),
);
const ReaderViewToolbar = lazy(() =>
  import("./reader/ReaderViewControls").then((module) => ({ default: module.ReaderViewControls })),
);
const ReaderCertButton = lazy(() =>
  import("./reader/ReaderViewControls").then((module) => ({ default: module.ReaderCertButton })),
);
const ReaderToolbarExtras = lazy(() =>
  import("./reader/ReaderViewControls").then((module) => ({ default: module.ReaderToolbarExtras })),
);
const ReaderFormBar = lazy(() =>
  import("./reader/ReaderFormBar").then((module) => ({ default: module.ReaderFormBar })),
);
const ReaderFormOverlay = lazy(() =>
  import("./reader/ReaderFormOverlay").then((module) => ({ default: module.ReaderFormOverlay })),
);
const LazyReaderSelectionBar = lazy(() => import("./reader/ReaderSelectionBar"));
const LazyReaderQuickActions = lazy(() => import("./reader/ReaderQuickActions"));
const LazyReaderMeasureOverlay = lazy(() => import("./reader/ReaderMeasureOverlay"));
import {
  MAX_PREVIEW_CACHE_ENTRIES,
  clampReaderZoom,
  doubleTapZoom,
  pinchZoomValue,
  rememberPreview,
  reusablePreview,
  type CachedPreview,
} from "./reader/ReaderTiles";
import { useRememberReaderDocument } from "./reader/remember-recent";
import type { Navigate } from "../lib/nav";

export {
  MAX_PREVIEW_CACHE_ENTRIES,
  clampReaderZoom,
  doubleTapZoom,
  pinchZoomValue,
  rememberPreview,
  reusablePreview,
  type CachedPreview,
};

const PT_TO_CSS = 96 / 72;

/**
 * A live pinch gesture. The layout is not re-rendered while the fingers move:
 * a CSS transform mirrors the gesture 1:1 and the final zoom is committed on
 * release, when the debounced page width catches up.
 */
interface ReaderPinchPreview {
  startZoom: number;
  startDistance: number;
  startMidX: number;
  startMidY: number;
  /** Pinch midpoint in content coordinates; the transform origin. */
  originX: number;
  originY: number;
  /** Layout width the origin was measured against. */
  width: number;
  midX: number;
  midY: number;
  finalZoom: number;
}

/** Where a pinch midpoint sat in content coordinates, kept so the layout
 * effect can put the same content point back under the finger after the
 * debounced page width changes. */
interface ReaderFocal {
  contentX: number;
  contentY: number;
  screenX: number;
  screenY: number;
  width: number;
}

/** Reading area narrower than this (a phone) uses slim margins. */
const COMPACT_READER_PX = 640;

export function Reader({
  initialFiles,
  dragging,
  initialPage,
  initialSearch,
  onNavigate,
}: {
  initialFiles?: string[];
  dragging: boolean;
  initialPage?: number;
  initialSearch?: string;
  onNavigate?: Navigate;
}) {
  const t = useT();
  const session = useTool({ suffix: "_reader", accept: "pdf", loadInfo: true, initialPaths: initialFiles });
  useRememberReaderDocument(session.primary?.path, session.primary?.name, Boolean(session.info));
  const pushToast = useToasts((s) => s.push);
  const scrollRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const pageRefs = useRef<Map<number, HTMLDivElement>>(new Map());
  // A plain memo value (not a ref) so rendering and effects share the persistent
  // cache map without reading a ref during render.
  const [imageCacheMap] = useState(() => new Map<number, CachedPreview>());
  // High-zoom tiles (data URLs by tile key) and the queue that bounds their
  // renders, shared by every page.
  const [tileCacheMap] = useState(() => new Map<string, string>());
  const [tileQueue] = useState(() => new TileRequestQueue<Thumbnail>());
  // PDF text runs per page, for the selectable overlay. Best-effort: a scanned
  // PDF has none, and that is not an error.
  const [runsByPage, setRunsByPage] = useState<Map<number, TextRunInfo[]>>(() => new Map());
  const [showTextLayer, setShowTextLayer] = useState(true);
  const currentPageRef = useRef(1);
  const framePending = useRef(false);
  const pointersRef = useRef(new Map<number, { x: number; y: number }>());
  const panRef = useRef<{ pointerId: number; startX: number; startY: number; scrollLeft: number } | null>(null);
  const pinchPreviewRef = useRef<ReaderPinchPreview | null>(null);
  const pinchFocalRef = useRef<ReaderFocal | null>(null);
  const lastTapRef = useRef<{ x: number; y: number; time: number } | null>(null);
  const immersive = useReaderImmersive((state) => state.immersive);
  const { onSingleTap, onDoubleTap, onScroll: onImmersiveScroll } = useImmersiveReader();
  const setImmersive = useReaderImmersive((state) => state.set);
  // Desktop focus mode (full screen without the sidebar and side panel).
  const focus = useReaderImmersive((state) => state.focus);
  const setFocus = useReaderImmersive((state) => state.setFocus);
  // Side panel: document info or the "ask this document" AI chat. On narrow
  // windows, in focus mode and on phones it opens as an overlay on demand.
  const [sideTab, setSideTab] = useState<ReaderSideTab>("info");
  const [sideOpen, setSideOpen] = useState(false);
  const [measureOpen, setMeasureOpen] = useState(false);
  const [draftAiPrompt, setDraftAiPrompt] = useState<{ id: number; text: string } | null>(null);
  const [containerWidth, setContainerWidth] = useState(900);
  const [zoom, setZoom] = useState<number | "fit">("fit");
  const [currentPage, setCurrentPage] = useState(1);
  const [query, setQuery] = useState("");
  const [appliedQuery, setAppliedQuery] = useState("");
  const [matchCase, setMatchCase] = useState(false);
  const [searchResult, setSearchResult] = useState<SearchResponse | null>(null);
  const [activeMatchIndex, setActiveMatchIndex] = useState(0);
  const [searchJobId, setSearchJobId] = useState<string | null>(null);
  const [copiedPage, setCopiedPage] = useState<number | null>(null);
  const [initialPrefs] = useState(() => readReaderPrefs());
  const [readerTheme, setReaderTheme] = useState<ReaderTheme>(initialPrefs.theme ?? "paper");
  const [layoutMode, setLayoutMode] = useState<ReaderLayoutMode>(initialPrefs.layoutMode ?? "single");
  const [scrollMode, setScrollMode] = useState<ReaderScrollMode>(initialPrefs.scrollMode ?? "continuous");
  const [coverAlone, setCoverAlone] = useState<boolean>(initialPrefs.coverAlone ?? true);
  const [viewRotation, setViewRotation] = useState<ReaderRotation>(0);
  const [formFields, setFormFields] = useState<PdfFormFieldInfo_Serialize[]>([]);
  const [formActive, setFormActive] = useState(false);
  const [formValues, setFormValues] = useState<Record<string, string>>({});
  const [formIssues, setFormIssues] = useState<FieldIssue_Serialize[]>([]);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const searchProgress = useJobProgress(searchJobId ?? "");

  const debouncedZoom = useDebounced(zoom, 180);
  const geometries = useMemo(() => session.info?.pageGeometries ?? [], [session.info?.pageGeometries]);
  const pageCount = geometries.length || session.info?.pageCount || 0;
  const [verification, setVerification] = useState<EdevletVerification | null>(null);

  // e-Devlet "barkodlu belge" detection: scan the last page (where the block
  // usually is) and the first page. State is only set after the awaits, so this
  // never cascades a render synchronously.
  useEffect(() => {
    const path = session.primary?.path;
    if (!path || pageCount === 0) return;
    let cancelled = false;
    const candidates = [...new Set([pageCount, 1, Math.min(2, pageCount)])].filter((page) => page >= 1);
    void (async () => {
      for (const page of candidates) {
        try {
          const text = await pageText(path, page, session.password || undefined);
          const { detectEdevletVerification } = await import("../lib/edevlet");
          const found = detectEdevletVerification(text);
          if (found) {
            if (!cancelled) setVerification(found);
            return;
          }
        } catch {
          // A page without a text layer is fine; try the next candidate.
        }
      }
      if (!cancelled) setVerification(null);
    })();
    return () => {
      cancelled = true;
    };
  }, [session.primary?.path, session.password, pageCount]);

  // Phones: the page gets almost the whole width (8 px each side) instead of
  // giving up 72 px of a 400 px screen to margins.
  const compact = containerWidth < COMPACT_READER_PX;
  const renderWidth = useMemo(() => {
    const available = compact ? Math.max(200, containerWidth - 16) : Math.max(320, containerWidth - 72);
    if (debouncedZoom === "fit") return Math.round(available);
    const base = (geometries[0]?.display_width_pt ?? 595) * PT_TO_CSS;
    return Math.round(clamp(base * debouncedZoom, 200, 3200));
    // `geometries` is recreated each render from session.info; keying on the
    // first page width is what actually affects the fit-width math.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [compact, containerWidth, debouncedZoom, geometries[0]?.display_width_pt]);

  // Track the reading area width for "fit width" and current page on scroll.
  useEffect(() => {
    const element = scrollRef.current;
    if (!element) return;
    const observer = new ResizeObserver((entries) => {
      setContainerWidth(entries[0]?.contentRect.width ?? 900);
    });
    observer.observe(element);
    // The initial measurement is a read of layout, not a state cascade.
    setContainerWidth(element.clientWidth || 900);
    return () => observer.disconnect();
  }, [session.primary]);

  const [scrollMetrics, setScrollMetrics] = useState({ top: 0, height: 900 });
  const handleScroll = useCallback(() => {
    if (framePending.current) return;
    framePending.current = true;
    requestAnimationFrame(() => {
      framePending.current = false;
      const container = scrollRef.current;
      if (!container) return;
      onImmersiveScroll(container.scrollTop);
      const vh = container.clientHeight || 900;
      setScrollMetrics((p) =>
        Math.abs(p.top - container.scrollTop) > 40 || p.height !== vh ? { top: container.scrollTop, height: vh } : p,
      );
      const top = container.getBoundingClientRect().top + 12;
      let best = currentPageRef.current;
      let bestDistance = Number.POSITIVE_INFINITY;
      pageRefs.current.forEach((element, page) => {
        const distance = Math.abs(element.getBoundingClientRect().top - top);
        if (distance < bestDistance) {
          bestDistance = distance;
          best = page;
        }
      });
      if (best !== currentPageRef.current) {
        currentPageRef.current = best;
        setCurrentPage(best);
      }
    });
  }, [onImmersiveScroll]);

  // New document: reset the view state and caches. The reset is derived from
  // the document identity so no stale search/query paints for the new file.
  const docKey = session.primary?.path ?? "";
  const [lastDocKey, setLastDocKey] = useState(docKey);
  if (lastDocKey !== docKey) {
    setLastDocKey(docKey);
    setSearchResult(null);
    setQuery("");
    setAppliedQuery("");
    setActiveMatchIndex(0);
    setViewRotation(0);
    setCurrentPage(1);
    setZoom("fit");
  }

  // Which open of which file the cached bitmaps belong to. The path alone is
  // not an identity: picking the same path again (a file replaced on disk) or
  // entering another password gives new pixels, and a tile still rendering for
  // the old open must never be shown on the new one. `session.primary` is a
  // new object for every open and the password is part of the identity, so
  // either change starts a new generation that the page keys, the tile cache
  // keys and the render queue keys all carry.
  const openPrimary = session.primary;
  const openPassword = session.password;
  const [openState, setOpenState] = useState({ primary: openPrimary, password: openPassword, generation: 0 });
  if (openState.primary !== openPrimary || openState.password !== openPassword) {
    const generation = openState.generation + 1;
    setOpenState({ primary: openPrimary, password: openPassword, generation });
    // Drop the previous open's bitmaps before the new pages render, so a page
    // number cannot be served a stale image from another file.
    imageCacheMap.clear();
    forgetOtherDocuments(tileCacheMap, tileDocId(openPrimary?.path ?? "", generation));
  }
  const docId = tileDocId(docKey, openState.generation);

  // Scroll the reading area back to the top once per document (effects may
  // touch refs; render may not).
  useEffect(() => {
    const container = scrollRef.current;
    if (container) container.scrollTop = 0;
    currentPageRef.current = 1;
  }, [docKey]);

  const register = useCallback((page: number, element: HTMLDivElement | null) => {
    if (element) pageRefs.current.set(page, element);
    else pageRefs.current.delete(page);
  }, []);

  const allowSpread = containerWidth >= 900 && !compact;
  const effectiveLayoutMode: ReaderLayoutMode = allowSpread ? layoutMode : "single";
  const scrollToPage = useCallback(
    (page: number) => {
      if (scrollMode === "paged") {
        scrollRef.current?.scrollTo({ top: 0, behavior: "auto" });
        currentPageRef.current = page;
        setCurrentPage(page);
        return;
      }
      const element = pageRefs.current.get(page);
      if (element) {
        element.scrollIntoView({ behavior: "smooth", block: "start" });
        currentPageRef.current = page;
        setCurrentPage(page);
        return;
      }
      const container = scrollRef.current;
      const sideways = viewRotation === 90 || viewRotation === 270;
      const { rows, rowHeights } = computeReaderLayoutRows(
        geometries,
        renderWidth,
        sideways,
        effectiveLayoutMode,
        coverAlone,
      );
      const rowIdx = rows.findIndex((row) => row.includes(page));
      if (container && rowIdx >= 0) {
        const targetTop = pageOffsetTop(rowHeights, 20, rowIdx) + 20;
        container.scrollTo({ top: targetTop, behavior: "smooth" });
        setScrollMetrics({ top: targetTop, height: container.clientHeight || 900 });
        currentPageRef.current = page;
        setCurrentPage(page);
      }
    },
    [coverAlone, effectiveLayoutMode, geometries, renderWidth, scrollMode, viewRotation],
  );

  const notifyResumed = useCallback(
    (page: number) => {
      pushToast({ kind: "info", title: t("reader.resumedPage", { page }) });
    },
    [pushToast, t],
  );
  useReaderPageMemory({
    docId,
    path: session.primary?.path,
    pageCount,
    currentPage,
    initialPage,
    scrollToPage,
    onResumed: notifyResumed,
  });

  useEffect(() => {
    if (initialPage && initialPage >= 1 && geometries.length > 0) {
      const timer = setTimeout(() => scrollToPage(initialPage), 100);
      return () => clearTimeout(timer);
    }
    return undefined;
  }, [initialPage, scrollToPage, geometries.length]);

  useEffect(() => {
    if (initialSearch && initialSearch.trim() && docKey) {
      const timer = setTimeout(() => setQuery(initialSearch.trim()), 0);
      return () => clearTimeout(timer);
    }
    return undefined;
  }, [docKey, initialSearch]);

  const applyZoom = (next: number | "fit") => setZoom(next);
  const zoomBy = (factor: number) => {
    const current = typeof zoom === "number" ? zoom : 1;
    applyZoom(clampReaderZoom(current * factor));
  };

  // -------------------------------------------------------------------------
  // Touch pan / pinch / double-tap (the mouse keeps the stock experience)
  //
  // While two fingers are down the pages scale through a CSS transform, so the
  // zoom follows the fingers exactly; the React layout (and the debounced page
  // width) only changes once the gesture is committed on release.
  // -------------------------------------------------------------------------

  const hasActiveTextSelection = () =>
    typeof window !== "undefined" && Boolean(window.getSelection && !window.getSelection()?.isCollapsed);

  const handleReaderPointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.pointerType === "mouse") return;
    const container = scrollRef.current;
    if (!container) return;
    pointersRef.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    if (pointersRef.current.size >= 2) {
      for (const id of pointersRef.current.keys()) {
        try {
          event.currentTarget.setPointerCapture?.(id);
        } catch {
          // Pointer capture is unavailable (older webviews, jsdom).
        }
      }
      panRef.current = null;
      const [a, b] = [...pointersRef.current.values()];
      const midX = (a.x + b.x) / 2;
      const midY = (a.y + b.y) / 2;
      const content = contentRef.current;
      // Measure the origin on the un-transformed layout (a previous gesture
      // may still be waiting for its debounced commit).
      if (content?.style.transform) {
        content.style.transform = "";
        content.style.transformOrigin = "";
        content.style.willChange = "";
      }
      const bounds = content?.getBoundingClientRect();
      const startZoom = typeof zoom === "number" ? zoom : 1;
      pinchPreviewRef.current = {
        startZoom,
        startDistance: Math.max(1, Math.hypot(a.x - b.x, a.y - b.y)),
        startMidX: midX,
        startMidY: midY,
        originX: bounds ? midX - bounds.left : 0,
        originY: bounds ? midY - bounds.top : 0,
        width: renderWidth,
        midX,
        midY,
        finalZoom: startZoom,
      };
      return;
    }
    if (hasActiveTextSelection()) {
      panRef.current = null;
      return;
    }
    panRef.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      scrollLeft: container.scrollLeft,
    };
  };

  const handleReaderPointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    const points = pointersRef.current;
    if (!points.has(event.pointerId)) return;
    points.set(event.pointerId, { x: event.clientX, y: event.clientY });
    const preview = pinchPreviewRef.current;
    if (preview && points.size >= 2) {
      const [a, b] = [...points.values()];
      const midX = (a.x + b.x) / 2;
      const midY = (a.y + b.y) / 2;
      preview.midX = midX;
      preview.midY = midY;
      preview.finalZoom = pinchZoomValue(preview.startZoom, preview.startDistance, Math.hypot(a.x - b.x, a.y - b.y));
      const content = contentRef.current;
      if (content) {
        // Scale about the pinch midpoint and mirror any two-finger pan.
        content.style.willChange = "transform";
        content.style.transformOrigin = `${preview.originX}px ${preview.originY}px`;
        content.style.transform = `translate(${midX - preview.startMidX}px, ${midY - preview.startMidY}px) scale(${preview.finalZoom / preview.startZoom})`;
      }
      return;
    }
    if (points.size < 2 && hasActiveTextSelection()) {
      panRef.current = null;
      return;
    }
    const pan = panRef.current;
    const container = scrollRef.current;
    if (!pan || !container || pan.pointerId !== event.pointerId) return;
    // Horizontal drag pans; vertical stays with the browser's native scroll.
    container.scrollLeft = Math.max(0, pan.scrollLeft - (event.clientX - pan.startX));
  };

  const handleReaderPointerUp = (event: React.PointerEvent<HTMLDivElement>) => {
    const points = pointersRef.current;
    if (!points.has(event.pointerId)) return;
    points.delete(event.pointerId);
    try {
      event.currentTarget.releasePointerCapture?.(event.pointerId);
    } catch {
      // Not captured.
    }
    const preview = pinchPreviewRef.current;
    if (preview) {
      // Keep pinch active while two fingers are still down.
      if (points.size >= 2) return;
      pinchPreviewRef.current = null;
      const container = scrollRef.current;
      const content = contentRef.current;
      const scaleChanged = Math.abs(preview.finalZoom - preview.startZoom) > 0.001;
      if (scaleChanged) {
        // The transform stays until the debounced layout catches up; the
        // layout effect clears it and re-anchors the pinch midpoint.
        pinchFocalRef.current = {
          contentX: preview.originX,
          contentY: preview.originY,
          screenX: preview.midX,
          screenY: preview.midY,
          width: preview.width,
        };
        setZoom(clampReaderZoom(preview.finalZoom));
      } else {
        // A pure two-finger pan is folded into the scroll offset.
        if (content) {
          content.style.transform = "";
          content.style.transformOrigin = "";
          content.style.willChange = "";
        }
        if (container) {
          container.scrollLeft = Math.max(0, container.scrollLeft - (preview.midX - preview.startMidX));
          container.scrollTop -= preview.midY - preview.startMidY;
        }
      }
      return;
    }
    const pan = panRef.current;
    if (!pan || pan.pointerId !== event.pointerId) return;
    panRef.current = null;
    if (hasActiveTextSelection()) return;
    if (Math.abs(event.clientX - pan.startX) + Math.abs(event.clientY - pan.startY) > 8) return;
    const now = Date.now();
    const previous = lastTapRef.current;
    if (
      previous &&
      now - previous.time < 320 &&
      Math.abs(previous.x - event.clientX) < 40 &&
      Math.abs(previous.y - event.clientY) < 40
    ) {
      lastTapRef.current = null;
      onDoubleTap();
      setZoom((current) => doubleTapZoom(current));
    } else {
      lastTapRef.current = { x: event.clientX, y: event.clientY, time: now };
      onSingleTap();
    }
  };

  // Once the debounced page width has settled, drop the gesture transform and
  // put the content point that was under the pinch midpoint back under the
  // finger; measuring the real rect keeps the centring of narrow pages out of
  // the equation.
  useLayoutEffect(() => {
    const content = contentRef.current;
    if (content && pinchPreviewRef.current === null) {
      content.style.transform = "";
      content.style.transformOrigin = "";
      content.style.willChange = "";
    }
    const focal = pinchFocalRef.current;
    if (!focal) return;
    pinchFocalRef.current = null;
    const container = scrollRef.current;
    if (!container || !content) return;
    const bounds = content.getBoundingClientRect();
    const factor = renderWidth / Math.max(1, focal.width);
    container.scrollLeft = Math.max(0, container.scrollLeft + bounds.left + focal.contentX * factor - focal.screenX);
    container.scrollTop += bounds.top + focal.contentY * factor - focal.screenY;
  }, [renderWidth]);
  const runSearch = useCallback(
    async (nextMatchCase?: boolean) => {
      const trimmed = query.trim();
      const caseSensitive = nextMatchCase ?? matchCase;
      if (!session.primary || !trimmed) {
        setSearchResult(null);
        setAppliedQuery("");
        setActiveMatchIndex(0);
        return;
      }
      const jobId = uid("search");
      setSearchJobId(jobId);
      try {
        const result = await searchDocument(
          session.primary.path,
          trimmed,
          caseSensitive,
          300,
          session.password || undefined,
          jobId,
        );
        setSearchResult(result);
        setAppliedQuery(trimmed);
        setActiveMatchIndex(0);
        if (result.matches.length) scrollToPage(result.matches[0].page);
      } catch (error) {
        const appError = toAppError(error);
        if (appError.code !== "cancelled") reportError(error, t);
        setSearchResult(null);
        setAppliedQuery("");
        setActiveMatchIndex(0);
      } finally {
        setSearchJobId(null);
      }
    },
    [matchCase, query, scrollToPage, session.password, session.primary, t],
  );

  const toggleMatchCase = useCallback(() => {
    const next = !matchCase;
    setMatchCase(next);
    if (query.trim()) {
      void runSearch(next);
    }
  }, [matchCase, query, runSearch]);

  const selectSearchMatch = useCallback(
    (index: number) => {
      const matches = searchResult?.matches ?? [];
      if (matches.length === 0) return;
      const clamped = ((index % matches.length) + matches.length) % matches.length;
      setActiveMatchIndex(clamped);
      scrollToPage(matches[clamped]!.page);
    },
    [scrollToPage, searchResult],
  );

  const stepSearchMatch = useCallback(
    (delta: 1 | -1) => {
      const matches = searchResult?.matches ?? [];
      if (matches.length === 0) return;
      const next = stepMatchIndex(activeMatchIndex, matches.length, delta);
      setActiveMatchIndex(next);
      scrollToPage(matches[next]!.page);
    },
    [activeMatchIndex, scrollToPage, searchResult],
  );

  // The text layer is loaded once per document. A scanned PDF simply has no
  // runs, which is not an error: the Reader then offers the OCR hint instead.
  useEffect(() => {
    const primary = session.primary;
    let cancelled = false;
    const load = async () => {
      if (!primary) {
        if (!cancelled) setRunsByPage(new Map());
        return;
      }
      try {
        const runs = await pdfReaderTextRuns(primary.path, session.password || undefined);
        if (cancelled) return;
        const grouped = new Map<number, TextRunInfo[]>();
        for (const run of runs) {
          const list = grouped.get(run.page);
          if (list) list.push(run);
          else grouped.set(run.page, [run]);
        }
        setRunsByPage(grouped);
      } catch {
        if (!cancelled) setRunsByPage(new Map());
      }
    };
    void load();
    return () => {
      cancelled = true;
    };
  }, [session.primary, session.password]);

  const currentRuns = runsByPage.get(currentPage);
  const hasTextLayer = Boolean(currentRuns && currentRuns.length > 0);
  const toggleFocus = useCallback(() => {
    if (isAndroid()) {
      // Phones already have immersive reading; the button just enters it.
      setImmersive(!useReaderImmersive.getState().immersive);
      return;
    }
    const next = !useReaderImmersive.getState().focus;
    setFocus(next);
    if (next) setSideOpen(false);
    void setWindowFullscreen(next);
  }, [setFocus, setImmersive]);
  // Leaving the reader always restores the window and the shell.
  useEffect(
    () => () => {
      if (useReaderImmersive.getState().focus) {
        useReaderImmersive.getState().setFocus(false);
        void setWindowFullscreen(false);
      }
    },
    [],
  );
  const toggleAiPanel = () => {
    if (sideTab === "ai" && sideOpen) {
      setSideOpen(false);
      return;
    }
    setSideTab("ai");
    setSideOpen(true);
  };
  const askSelectionInAi = (text: string) => {
    setDraftAiPrompt((prev) => ({ id: (prev?.id ?? 0) + 1, text }));
    setSideTab("ai");
    setSideOpen(true);
  };
  const cycleTheme = () =>
    setReaderTheme((current) => {
      const next = nextReaderTheme(current);
      writeReaderPrefs({ theme: next });
      return next;
    });
  const toggleLayoutMode = () =>
    setLayoutMode((current) => {
      const next: ReaderLayoutMode = current === "single" ? "spread" : "single";
      writeReaderPrefs({ layoutMode: next });
      return next;
    });
  const toggleCoverAlone = () =>
    setCoverAlone((current) => {
      const next = !current;
      writeReaderPrefs({ coverAlone: next });
      return next;
    });
  const toggleScrollMode = () =>
    setScrollMode((current) => {
      const next: ReaderScrollMode = current === "continuous" ? "paged" : "continuous";
      writeReaderPrefs({ scrollMode: next });
      return next;
    });
  useEffect(() => {
    const primary = session.primary;
    let cancelled = false;
    void Promise.resolve().then(() => {
      if (cancelled) return;
      setFormFields([]);
      setFormActive(false);
      setFormValues({});
      setFormIssues([]);
      if (!primary) return;
      void import("../lib/typed-call")
        .then(({ call }) => call((c) => c.pdfListFormFields(primary.path, session.password || null)))
        .then((list) => {
          if (!cancelled && Array.isArray(list)) setFormFields(list);
        })
        .catch(() => {
          // Non-form or unreadable form dictionary is not an error in the Reader.
        });
    });
    return () => {
      cancelled = true;
    };
  }, [docKey, session.password, session.primary]);
  const handleQuickHighlight = (
    color: string,
    captured: CapturedHighlightSelection,
    kind?: "highlight" | "underline" | "strike" | "note",
    text?: string,
  ) => {
    const primary = session.primary;
    if (!primary) return;
    void import("./reader/reader-highlight-save")
      .then((mod) =>
        mod.saveQuickHighlight({
          path: primary.path,
          displayName: primary.name,
          password: session.password || undefined,
          geometries,
          captured,
          color,
          kind,
          text,
        }),
      )
      .then(({ savedName }) => pushToast({ kind: "success", title: t("reader.highlightSaved", { name: savedName }) }))
      .catch(() => pushToast({ kind: "error", title: t("reader.highlightFailed") }));
  };

  // Reading keyboard shortcuts.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      const typing = ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
        return;
      }
      if (event.key === "F3") {
        event.preventDefault();
        if (searchResult?.matches.length) {
          stepSearchMatch(event.shiftKey ? -1 : 1);
        } else if (query.trim()) {
          void runSearch();
        }
        return;
      }
      if ((event.ctrlKey || event.metaKey) && (event.key === "+" || event.key === "=")) {
        event.preventDefault();
        zoomBy(1.25);
        return;
      }
      if ((event.ctrlKey || event.metaKey) && event.key === "-") {
        event.preventDefault();
        zoomBy(0.8);
        return;
      }
      if ((event.ctrlKey || event.metaKey) && event.key === "0") {
        event.preventDefault();
        applyZoom("fit");
        return;
      }
      if (event.key === "F11") {
        event.preventDefault();
        toggleFocus();
        return;
      }
      if (event.key === "Escape" && useReaderImmersive.getState().focus && !typing) {
        event.preventDefault();
        toggleFocus();
        return;
      }
      if (typing) return;
      if (event.key === "PageDown") {
        event.preventDefault();
        scrollRef.current?.scrollBy({ top: scrollRef.current.clientHeight * 0.9, behavior: "smooth" });
      } else if (event.key === "PageUp") {
        event.preventDefault();
        scrollRef.current?.scrollBy({ top: -scrollRef.current.clientHeight * 0.9, behavior: "smooth" });
      } else if (event.key === "Home") {
        event.preventDefault();
        scrollToPage(1);
      } else if (event.key === "End") {
        event.preventDefault();
        scrollToPage(pageCount || 1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pageCount, query, runSearch, scrollToPage, searchResult, stepSearchMatch, toggleFocus, zoom]);
  const matchesByPage = useMemo(() => {
    const map = new Map<number, TextMatch[]>();
    for (const match of searchResult?.matches ?? []) {
      const list = map.get(match.page) ?? [];
      list.push(match);
      map.set(match.page, list);
    }
    return map;
  }, [searchResult]);
  const activeMatchLocation = useMemo(() => {
    const matches = searchResult?.matches ?? [];
    const current = matches[activeMatchIndex];
    if (!current) return null;
    let ordinal = 0;
    for (let i = 0; i < activeMatchIndex; i += 1) {
      if (matches[i]?.page === current.page) ordinal += 1;
    }
    return { page: current.page, indexOnPage: ordinal };
  }, [activeMatchIndex, searchResult]);
  if (!session.primary) {
    return (
      <Screen title={t("reader.title")} subtitle={t("reader.subtitle")}>
        <DropZone onPaths={(paths) => void session.addPaths(paths)} dragging={dragging} accept="pdf" />
      </Screen>
    );
  }
  const zoomLabel = typeof zoom === "number" ? `${Math.round(zoom * 100)}%` : t("reader.fitWidth");
  const rawLbl = (session.info as { pageLabels?: string[] } | null)?.pageLabels?.[currentPage - 1]?.trim();
  const pageTextLbl =
    rawLbl && rawLbl !== String(currentPage)
      ? `${rawLbl} (${currentPage} / ${pageCount})`
      : `${currentPage} / ${pageCount}`;

  return (
    <div className="h-full flex min-h-0 relative">
      <div className="flex-1 min-w-0 flex flex-col min-h-0 relative">
        {immersive ? <div className="reader-page-pill">{pageTextLbl}</div> : null}
        <div
          className={`flex items-center gap-2 px-4 py-2.5 border-b shrink-0 flex-wrap${immersive ? " hidden" : ""}`}
          style={{ borderColor: "var(--border)", background: "var(--bg-soft)" }}
        >
          <BookOpen size={16} style={{ color: "var(--accent)" }} />
          <span className="font-semibold text-[13.5px] truncate max-w-[220px]" title={session.primary.path}>
            {session.primary.name}
          </span>
          <Badge tone="accent">{pageTextLbl}</Badge>

          <div className="flex items-center gap-1 ml-2">
            <IconButton label={t("common.zoomOut")} onClick={() => zoomBy(0.8)}>
              <ZoomOut size={15} />
            </IconButton>
            <button className="btn btn-sm" onClick={() => applyZoom("fit")} style={{ minWidth: 76 }}>
              {zoomLabel}
            </button>
            <IconButton label={t("common.zoomIn")} onClick={() => zoomBy(1.25)}>
              <ZoomIn size={15} />
            </IconButton>
          </div>

          <div className="flex items-center gap-1">
            <IconButton
              label={t("common.page")}
              onClick={() => scrollToPage(Math.max(1, currentPage - 1))}
              disabled={currentPage <= 1}
            >
              <ChevronLeft size={15} />
            </IconButton>
            <IconButton
              label={t("common.page")}
              onClick={() => scrollToPage(Math.min(pageCount, currentPage + 1))}
              disabled={currentPage >= pageCount}
            >
              <ChevronRight size={15} />
            </IconButton>
            <Suspense fallback={null}>
              <ReaderCertButton path={session.primary.path} />
            </Suspense>
          </div>

          <div className="relative flex-1 min-w-[180px] max-w-[380px]">
            <Search size={14} className="absolute left-2.5 top-1/2 -translate-y-1/2 muted" />
            <input
              ref={searchInputRef}
              className="input input-sm input-lead-icon input-trail-icon"
              placeholder={t("reader.searchPlaceholder")}
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  if (searchResult && searchResult.matches.length > 0 && appliedQuery === query.trim()) {
                    event.preventDefault();
                    stepSearchMatch(event.shiftKey ? -1 : 1);
                  } else {
                    void runSearch();
                  }
                }
                if (event.key === "Escape") {
                  setQuery("");
                  setAppliedQuery("");
                  setSearchResult(null);
                  setActiveMatchIndex(0);
                }
              }}
            />
            {query ? (
              <button
                className="icon-btn absolute right-0 top-1/2 -translate-y-1/2"
                onClick={() => {
                  setQuery("");
                  setAppliedQuery("");
                  setSearchResult(null);
                  setActiveMatchIndex(0);
                }}
                aria-label={t("common.clear")}
              >
                <X size={13} />
              </button>
            ) : null}
          </div>
          <Button size="sm" onClick={() => void runSearch()} disabled={!query.trim() || searchJobId !== null}>
            {t("reader.search")}
          </Button>
          <Suspense fallback={null}>
            <ReaderSearchNav
              matchCase={matchCase}
              onToggleMatchCase={toggleMatchCase}
              matchCount={searchResult?.matches.length ?? 0}
              activeMatchIndex={activeMatchIndex}
              onStepMatch={stepSearchMatch}
            />
          </Suspense>
          {verification ? (
            <Button
              size="sm"
              variant="ghost"
              title={verification.code ? t("reader.verifyHint", { code: verification.code }) : t("reader.verify")}
              onClick={() => void openExternalLink(verification.url)}
            >
              <ShieldCheck size={15} /> {t("reader.verify")}
            </Button>
          ) : null}
          <div className="flex items-center gap-1 ml-auto">
            <Suspense fallback={null}>
              <ReaderViewToolbar
                theme={readerTheme}
                onCycleTheme={cycleTheme}
                onRotate={() => setViewRotation((current) => rotateReaderView(current, 90))}
                allowSpread={allowSpread}
                layoutMode={effectiveLayoutMode}
                onToggleLayoutMode={toggleLayoutMode}
                scrollMode={scrollMode}
                onToggleScrollMode={toggleScrollMode}
                coverAlone={coverAlone}
                onToggleCoverAlone={toggleCoverAlone}
                measureOpen={measureOpen}
                onToggleMeasure={() => setMeasureOpen((open) => !open)}
              />
            </Suspense>
            <IconButton
              label={t("reader.aiAssistant")}
              onClick={toggleAiPanel}
              aria-pressed={sideOpen && sideTab === "ai"}
            >
              <Sparkles size={15} style={sideOpen && sideTab === "ai" ? { color: "var(--accent)" } : undefined} />
            </IconButton>
            <IconButton label={focus ? t("reader.exitFullscreen") : t("reader.fullscreen")} onClick={toggleFocus}>
              {focus ? <Minimize2 size={15} /> : <Maximize2 size={15} />}
            </IconButton>
            <IconButton
              label={showTextLayer ? t("reader.hideTextLayer") : t("reader.showTextLayer")}
              onClick={() => setShowTextLayer((value) => !value)}
              disabled={!hasTextLayer}
            >
              {showTextLayer ? <Eye size={15} /> : <EyeOff size={15} />}
            </IconButton>
            <Suspense fallback={null}>
              <ReaderToolbarExtras
                path={session.primary.path}
                password={session.password || undefined}
                currentPage={currentPage}
                currentRuns={currentRuns}
                docKey={docKey}
                onCopiedPage={setCopiedPage}
              />
            </Suspense>
            {onNavigate ? (
              <Suspense fallback={null}>
                <LazyReaderQuickActions path={session.primary.path} onNavigate={onNavigate} />
              </Suspense>
            ) : null}
          </div>
        </div>

        {formFields.length > 0 ? (
          <Suspense fallback={null}>
            <ReaderFormBar
              path={session.primary.path}
              password={session.password || undefined}
              fields={formFields}
              values={formValues}
              issues={formIssues}
              active={formActive}
              onToggleActive={() => setFormActive((v) => !v)}
              onIssues={setFormIssues}
              onReset={() => {
                setFormValues({});
                setFormIssues([]);
              }}
            />
          </Suspense>
        ) : null}

        {searchJobId ? (
          <div
            className="px-4 py-1.5 text-xs muted shrink-0 flex items-center gap-2"
            style={{ background: "var(--surface-2)" }}
          >
            <Spinner size={12} /> {t("reader.searching")}
            {searchProgress?.total ? ` (${searchProgress.current} / ${searchProgress.total})` : ""}
          </div>
        ) : null}

        {searchResult ? (
          <div
            className="px-4 py-1.5 text-xs shrink-0 flex items-center gap-3"
            style={{ background: "var(--surface-2)" }}
          >
            <span className={searchResult.totalMatches ? "" : "muted"}>
              {searchResult.totalMatches
                ? t("reader.matches", { count: searchResult.totalMatches, pages: searchResult.pagesWithMatches })
                : t("reader.noMatches")}
            </span>
            {searchResult.truncated ? (
              <span style={{ color: "var(--warn)" }}>
                {t("reader.truncated", { count: searchResult.totalMatches })}
              </span>
            ) : null}
          </div>
        ) : null}

        {session.primary && !focus ? (
          <Suspense fallback={null}>
            <ReaderSignatureBanner path={session.primary.path} onNavigate={onNavigate} />
          </Suspense>
        ) : null}
        <div
          ref={scrollRef}
          onScroll={handleScroll}
          onPointerDown={handleReaderPointerDown}
          onPointerMove={handleReaderPointerMove}
          onPointerUp={handleReaderPointerUp}
          onPointerCancel={handleReaderPointerUp}
          className="reader-scroll relative flex-1 min-h-0 overflow-y-auto overflow-x-hidden touch-pan-y"
          style={{ background: "var(--bg)" }}
          data-scroll-mode={scrollMode}
        >
          {measureOpen && session.primary ? (
            <Suspense fallback={null}>
              <LazyReaderMeasureOverlay
                pageWidthPt={geometries[currentPage - 1]?.display_width_pt ?? 595.28}
                pageHeightPt={geometries[currentPage - 1]?.display_height_pt ?? 841.89}
                scale={renderWidth / (geometries[currentPage - 1]?.display_width_pt ?? 595.28)}
                onClose={() => setMeasureOpen(false)}
                t={t}
              />
            </Suspense>
          ) : null}
          {/* `w-max` + `min-w-full` allows horizontal panning when zoomed wider than viewport. */}
          <div
            ref={contentRef}
            className={`${compact ? "px-2 py-2 gap-2" : "px-6 py-5 gap-5"} flex flex-col items-center min-w-full w-max mx-auto`}
          >
            {/* Cap note width so narrow phones do not widen the scrollable column. */}
            <LoadError loaded={Boolean(session.info)} error={session.infoError} />
            {session.info && !session.info.hasTextLayer ? (
              <div className="text-xs muted text-center" style={{ maxWidth: Math.min(620, renderWidth) }}>
                {t("reader.noTextLayer")}
              </div>
            ) : null}
            {(() => {
              const sideways = viewRotation === 90 || viewRotation === 270;
              const pageThemeFilter = readerPageFilter(readerTheme);
              const { rows, rowHeights, cardWidth } = computeReaderLayoutRows(
                geometries,
                renderWidth,
                sideways,
                effectiveLayoutMode,
                coverAlone,
              );
              const isPaged = scrollMode === "paged";
              const pagedRowIndex = Math.max(
                0,
                rows.findIndex((row) => row.includes(currentPage)),
              );
              const range = isPaged
                ? { startIndex: pagedRowIndex, endIndex: pagedRowIndex, topSpacerPx: 0, bottomSpacerPx: 0 }
                : computeVirtualPageRange(rowHeights, 20, scrollMetrics.top, scrollMetrics.height, 3);
              const renderPage = (pageNum: number) => {
                const geometry = geometries[pageNum - 1];
                if (!geometry) return null;
                return (
                  <Suspense key={`${docId}-${geometry.page}`} fallback={null}>
                    <ReaderPage
                      docId={docId}
                      path={session.primary!.path}
                      page={geometry.page}
                      geometry={geometry}
                      width={cardWidth}
                      password={session.password || undefined}
                      cache={imageCacheMap}
                      tileCache={tileCacheMap}
                      tileQueue={tileQueue}
                      register={register}
                      runs={runsByPage.get(geometry.page)}
                      showTextLayer={showTextLayer}
                      themeFilter={pageThemeFilter}
                      rotation={viewRotation}
                      searchQuery={appliedQuery || undefined}
                      matchCase={matchCase}
                      activeMatchOnPage={
                        activeMatchLocation?.page === geometry.page ? activeMatchLocation.indexOnPage : null
                      }
                      formOverlay={
                        formActive && formFields.length > 0 ? (
                          <Suspense fallback={null}>
                            <ReaderFormOverlay
                              fields={formFields}
                              page={geometry.page}
                              geometry={geometry}
                              values={formValues}
                              issues={formIssues}
                              onChange={(name, value) => setFormValues((prev) => ({ ...prev, [name]: value }))}
                            />
                          </Suspense>
                        ) : undefined
                      }
                      highlight={
                        matchesByPage.get(geometry.page)?.[0]?.snippet
                          ? `${matchesByPage.get(geometry.page)!.length}× ${matchesByPage.get(geometry.page)![0].snippet}`
                          : undefined
                      }
                    />
                  </Suspense>
                );
              };
              return (
                <>
                  {range.topSpacerPx > 0 ? <div aria-hidden="true" style={{ height: range.topSpacerPx }} /> : null}
                  {rows.slice(range.startIndex, range.endIndex + 1).map((row) =>
                    row.length > 1 ? (
                      <div
                        key={`spread-${row[0]}`}
                        className="flex items-start justify-center gap-5"
                        data-spread-row="true"
                      >
                        {row.map(renderPage)}
                      </div>
                    ) : (
                      renderPage(row[0]!)
                    ),
                  )}
                  {range.bottomSpacerPx > 0 ? (
                    <div aria-hidden="true" style={{ height: range.bottomSpacerPx }} />
                  ) : null}
                </>
              );
            })()}
            {/* Keyboard shortcuts mean nothing on a phone; the space goes to the page. */}
            {showShortcutHint() ? (
              <div className="text-center text-xs muted py-3" style={{ maxWidth: renderWidth }}>
                {t("reader.shortcutHint")}
              </div>
            ) : null}
          </div>
        </div>
        <Suspense fallback={null}>
          <LazyReaderSelectionBar
            key={docId}
            containerRef={scrollRef}
            path={session.primary.path}
            page={currentPage}
            onNavigate={onNavigate}
            onAskAi={askSelectionInAi}
            onQuickHighlight={handleQuickHighlight}
          />
        </Suspense>
      </div>
      <Suspense fallback={null}>
        <ReaderSidePanel
          tab={sideTab}
          onTab={setSideTab}
          open={sideOpen}
          onClose={() => setSideOpen(false)}
          focus={focus}
          docId={docId}
          path={session.primary.path}
          password={session.password || undefined}
          pageCount={pageCount}
          currentPage={currentPage}
          scrollToPage={scrollToPage}
          onNavigate={onNavigate}
          info={session.info}
          infoError={session.infoError}
          searchResult={searchResult}
          activeMatchIndex={activeMatchIndex}
          onSelectMatch={selectSearchMatch}
          copiedPage={copiedPage}
          draftPrompt={draftAiPrompt}
        />
      </Suspense>
    </div>
  );
}
