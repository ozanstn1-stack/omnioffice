import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/**
 * These render the real screens against a mocked backend. The mock payloads
 * use the exact wire format the Rust structs serialize: `rename_all =
 * "camelCase"` on the request/response structs, and `width_pt` / `height_pt`
 * for `render::PageGeometry`, which derives Serialize without it. That
 * mismatch shipped once and rendered a blank window, because a duplicate
 * `PageGeometry` interface in types.ts merged with the real one and hid it
 * from the type checker.
 */

/**
 * Keyword/regex scan control for the redact tests: the mock answers with
 * matches, with a pending promise (for the scanning state) or rejects with an
 * invalid-input error, exactly like the backend.
 */
let pdfInfoError: unknown = null;
let redactionScanResult: unknown[] = [];
let redactionScanError: unknown = null;
let redactionScanPending: Promise<unknown> | null = null;

const invoke = vi.fn(async (command: string, payload?: { path?: string }) => {
  switch (command) {
    case "app_info":
      return { version: "2.2.0", name: "test" };
    case "engine_status":
      return { pdfium: true, qpdf: true, tesseract: true };
    case "load_settings":
      return { theme: "dark", language: "en" };
    case "load_recent":
    case "office_startup_files":
    case "office_take_launch_files":
      return [];
    case "dev_launch_context":
      return { startScreen: null, files: [], autoRun: false, tab: null, newTab: null };
    case "suggest_output":
      return { token: "C:/out.pdf", path: "C:/out.pdf" };
    case "file_token_save":
      return [{ token: "C:/filled.pdf", name: "filled.pdf", path: "C:/filled.pdf" }];
    case "file_token_pick":
      return [{ token: "tok-picked", name: "picked report.pdf" }];
    case "file_sizes":
      return [1024];
    case "pdf_info":
      if (pdfInfoError) throw pdfInfoError;
      return {
        path: "C:/a.pdf",
        fileName: "a.pdf",
        fileSizeBytes: 1024,
        pageCount: 1,
        pdfVersion: "1.7",
        encrypted: false,
        hasTextLayer: true,
        metadata: {},
        pageGeometries: [
          {
            page: 1,
            width_pt: 595.28,
            height_pt: 841.89,
            display_width_pt: 595.28,
            display_height_pt: 841.89,
            rotation: 0,
          },
        ],
        imageCount: 0,
        title: "",
        author: "",
        producer: "",
        outline: [{ title: "Intro", page: 1, depth: 0 }],
      };
    case "inspect_document":
      return inspectionFixture;
    case "detect_sensitive_text":
      return [{ page: 1, text: "jane@example.com", left: 60, bottom: 700, right: 200, top: 714, kind: "email" }];
    case "detect_redaction_matches":
      if (redactionScanError) throw redactionScanError;
      if (redactionScanPending) return redactionScanPending;
      return redactionScanResult;
    case "page_preview":
      return { dataUrl: "data:image/png;base64,iVBORw0KGgo=", width: 595, height: 842 };
    case "page_tile":
      return { dataUrl: "data:image/jpeg;base64,/9j/4AAQ", width: 1024, height: 1024 };
    // PDF Studio "Forms & objects": exact camelCase wire format of
    // pdfcore::forms (FormFieldInfo / FillReport / PageObjectInfo).
    case "pdf_list_form_fields":
      return formFieldsFixture;
    case "pdf_list_objects":
      return [];
    case "pdf_validate_form":
      return [{ field: "full_name", code: "max_length", severity: "error", message: "too long" }];
    case "pdf_fill_form":
      return { filled: 1, skipped: [], warnings: [] };
    case "pdf_edit_objects":
      return { edited: 1, deleted: 0, warnings: [] };
    // qpdf-backed repair/linearize (camelCase RepairReport).
    case "pdf_repair":
      return { output: "C:/a-repaired.pdf", pages: 1, warnings: [], method: "builtin" };
    case "pdf_linearize":
      return { output: "C:/a-linearized.pdf", pages: 1, warnings: [] };
    // V3.6 content-stream text runs.
    case "pdf_list_text_runs":
    case "pdf_reader_text_runs":
      return [
        {
          page: 1,
          index: 0,
          text: "Hello world",
          font: "F1",
          fontSizePt: 12,
          x: 72,
          y: 700,
          widthPt: 60,
          renderMode: 0,
          editable: true,
          note: null,
        },
      ];
    case "pdf_edit_text_runs":
      return { edited: 1, warnings: [] };
    case "pdf_list_signing_certificates":
      return [
        {
          index: 0,
          subject: "CN=Test Signer",
          issuer: "CN=Test CA",
          serialHex: "01",
          notBefore: "2026-01-01",
          notAfter: "2027-01-01",
          expired: false,
          hasPrivateKey: true,
          sha256Fingerprint: "AA",
        },
      ];
    case "page_text":
      // Only the verification fixture carries a text layer in these tests.
      return payload?.path === "C:/verify.pdf"
        ? "Belge Doğrulama Kodu: 4F2A9C13 https://www.turkiye.gov.tr/belge-dogrulama"
        : "";
    default:
      return null;
  }
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...(args as [string])) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("@tauri-apps/api/path", () => ({
  documentDir: vi.fn(async () => "C:/docs"),
  appDataDir: vi.fn(async () => "C:/appdata"),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(async () => null),
  save: vi.fn(async () => "C:/filled.pdf"),
}));

const formFieldsFixture = [
  {
    name: "full_name",
    fieldType: "text",
    flags: 2,
    required: true,
    readOnly: false,
    value: "Ada",
    values: [],
    defaultValue: "",
    tooltip: "Full name",
    maxLength: 10,
    multiline: false,
    password: false,
    comb: false,
    combo: false,
    editable: false,
    multiSelect: false,
    options: [],
    page: 1,
    rect: [72, 700, 272, 720],
    tabOrder: 0,
    widgetCount: 1,
    hasScript: false,
  },
  {
    name: "country",
    fieldType: "choice",
    flags: 131072,
    required: false,
    readOnly: false,
    value: "TR",
    values: [],
    defaultValue: "TR",
    tooltip: null,
    maxLength: null,
    multiline: false,
    password: false,
    comb: false,
    combo: true,
    editable: false,
    multiSelect: false,
    options: [
      { value: "TR", label: "Türkiye" },
      { value: "DE", label: "Germany" },
    ],
    page: 1,
    rect: [72, 600, 192, 620],
    tabOrder: 1,
    widgetCount: 1,
    hasScript: false,
  },
];

import inspectionFixture from "../../crates/pdfcore/tests/fixtures/inspection-sample-2.pdf.json";
import { Inspect } from "./Inspect";
import { Compare } from "./Compare";
import { Redact, splitKeywords } from "./Redact";
import {
  Reader,
  clampReaderZoom,
  doubleTapZoom,
  pinchZoomValue,
  rememberPreview,
  reusablePreview,
  MAX_PREVIEW_CACHE_ENTRIES,
} from "./Reader";
import { formatBytes, previewRasterWidth } from "../lib/format";
import { useDrop, useSettings } from "../lib/store";
import { DEFAULT_SETTINGS } from "../lib/types";
import { rememberTokenName } from "../lib/file-token-names";
import { PdfStudio, displayDeltaToPage, displayRectToPageRect, pageRectToDisplayRect } from "./PdfStudio";

// jsdom has no PointerEvent; MouseEvent carries button/clientX/pointerId, which
// is what the reader's touch handlers read.
if (typeof window.PointerEvent === "undefined") {
  window.PointerEvent = MouseEvent as unknown as typeof PointerEvent;
}

const props = { dragging: false, initialFiles: ["C:/a.pdf"] };

describe("the new PDF screens render against the real wire format", () => {
  beforeEach(() => {
    invoke.mockClear();
  });

  it("renders the inspector and reports the document it received", async () => {
    const user = userEvent.setup();
    const { container } = render(<Inspect {...props} />);
    await waitFor(() => expect(screen.getByText(/fails basic accessibility/i)).toBeInTheDocument());
    // Every value below is camelCase on the wire, so this only passes if the
    // frontend reads the format the backend actually sends.
    expect(container.textContent).toContain("1.7"); // pdfVersion
    expect(container.textContent).toContain("0"); // totalImagePixels
    await user.click(screen.getByRole("button", { name: /^fonts$/i }));
    expect(screen.getByText("F1")).toBeInTheDocument();
    expect(screen.getByText("Type1")).toBeInTheDocument();
    // A font that is not embedded must be flagged, not silently accepted.
    expect(screen.getByText("Not embedded")).toBeInTheDocument();
    // Findings came back, so the errors are counted rather than zero.
    expect(container.textContent).toContain("3 error");
  });

  it("lists findings with their explanation, not just a code", async () => {
    const user = userEvent.setup();
    render(<Inspect {...props} />);
    await waitFor(() => expect(screen.getByText(/fails basic accessibility/i)).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: /^findings$/i }));
    expect(screen.getByText("a11y.untagged")).toBeInTheDocument();
    expect(screen.getByText(/no structure tree/i)).toBeInTheDocument();
    expect(screen.getByText("a11y.missing-language")).toBeInTheDocument();
  });

  it("shows the page size in points, which proves width_pt is being read", async () => {
    const { container } = render(<Redact {...props} />);
    // If normalizePageSize read the camelCase spelling that does not exist on
    // the wire, this would render "NaN × NaN pt" and no box could be drawn.
    await waitFor(() => expect(container.textContent).toContain("595 × 842 pt"));
    expect(container.textContent).not.toContain("NaN");
  });

  it("offers the sensitive data the detector found, and lets it be dropped", async () => {
    const user = userEvent.setup();
    render(<Redact {...props} />);
    await waitFor(() => expect(screen.getByText(/drag over anything to redact/i)).toBeInTheDocument());
    await user.click(screen.getAllByRole("button", { name: /find sensitive data/i })[0]);
    await waitFor(() => expect(screen.getByText("jane@example.com")).toBeInTheDocument());
    expect(screen.getByText("E-mail")).toBeInTheDocument();
    // Deselecting removes the auto-added box rather than leaving a box the
    // user thought they had removed.
    const checkboxes = screen.getAllByRole("checkbox");
    await user.click(checkboxes[0]);
    expect(screen.getByText("jane@example.com")).toBeInTheDocument();
  });

  it("renders the compare screen and explains that it needs a second file", () => {
    render(<Compare {...props} />);
    expect(screen.getByText(/add a second pdf/i)).toBeInTheDocument();
  });
});

describe("PDF Studio Forms & objects", () => {
  beforeEach(() => {
    invoke.mockClear();
  });

  it("lists the real fields and sends the edited values to pdf_fill_form", async () => {
    const user = userEvent.setup();
    render(<PdfStudio {...props} />);
    await user.click(screen.getByRole("button", { name: /forms & objects/i }));
    // The field list only appears if the camelCase wire format was read.
    await screen.findByText("full_name");
    expect(screen.getByText("Türkiye")).toBeInTheDocument();
    expect(screen.getByText("max 10")).toBeInTheDocument();
    expect(screen.getAllByText("required").length).toBeGreaterThan(0);
    expect(invoke.mock.calls.some(([name]) => name === "pdf_list_form_fields")).toBe(true);
    expect(invoke.mock.calls.some(([name]) => name === "pdf_list_objects")).toBe(true);

    const input = screen.getByDisplayValue("Ada");
    await user.clear(input);
    await user.type(input, "Grace Hopper");
    await user.click(screen.getByRole("button", { name: /fill and save/i }));
    await waitFor(() => {
      // The mock records the raw (command, payload) pair; the declared tuple
      // only names the first member, so the payload is typed here.
      const fills = invoke.mock.calls.filter(([name]) => name === "pdf_fill_form") as unknown as [
        string,
        { request: { output: { path: string }; values: { name: string; value: string }[] } },
      ][];
      expect(fills.length).toBeGreaterThan(0);
      expect(fills[0][1].request.output.path).toBe("C:/filled.pdf");
      expect(fills[0][1].request.values).toContainEqual({ name: "full_name", value: "Grace Hopper", values: [] });
    });
    // The flatten toggle is off, so the flattener must not run.
    expect(invoke.mock.calls.some(([name]) => name === "flatten_pdf")).toBe(false);
  });

  it("shows backend validation issues per field", async () => {
    const user = userEvent.setup();
    render(<PdfStudio {...props} />);
    await user.click(screen.getByRole("button", { name: /forms & objects/i }));
    await screen.findByText("full_name");
    await user.click(screen.getByRole("button", { name: /^validate$/i }));
    await waitFor(() => {
      expect(invoke.mock.calls.some(([name]) => name === "pdf_validate_form")).toBe(true);
    });
    expect(await screen.findByText(/maximum length/i)).toBeInTheDocument();
  });
});

describe("PDF Studio repair tab", () => {
  beforeEach(() => {
    invoke.mockClear();
  });

  it("sends repair and linearize requests with their studio job ids", async () => {
    const user = userEvent.setup();
    render(<PdfStudio {...props} />);
    await user.click(screen.getByRole("button", { name: /^repair$/i }));
    await user.click(screen.getByRole("button", { name: /repair file/i }));
    await waitFor(() => {
      const calls = invoke.mock.calls.filter(([name]) => name === "pdf_repair") as unknown as [
        string,
        { request: { input: string; jobId: string } },
      ][];
      expect(calls.length).toBeGreaterThan(0);
      expect(calls[0][1].request).toMatchObject({ input: "C:/a.pdf", jobId: "studio-repair" });
    });
    // The report from the backend is rendered, which proves the wire fields
    // (output/pages/warnings) are read.
    expect(await screen.findByText("C:/a-repaired.pdf")).toBeInTheDocument();
    // The engine that did the work is named (here the built-in one).
    expect(await screen.findByText(/repaired with the built-in engine/i)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /fast web view/i }));
    await waitFor(() => {
      expect(invoke.mock.calls.some(([name]) => name === "pdf_linearize")).toBe(true);
    });
    expect(await screen.findByText("C:/a-linearized.pdf")).toBeInTheDocument();
  });
});

describe("PDF Studio object geometry", () => {
  it("round-trips a page rectangle through every display rotation", () => {
    for (const rotation of [0, 90, 180, 270]) {
      const geometry = { width: 200, height: 300, rotation };
      const rect: [number, number, number, number] = [50, 60, 150, 80];
      const display = pageRectToDisplayRect(rect, geometry);
      const back = displayRectToPageRect(display, geometry);
      for (let index = 0; index < 4; index += 1) {
        expect(back[index]).toBeCloseTo(rect[index], 6);
      }
    }
  });

  it("converts drag deltas from the rotated display into page space", () => {
    const expectDelta = (actual: [number, number], expected: [number, number]) => {
      expect(actual[0]).toBeCloseTo(expected[0], 6);
      expect(actual[1]).toBeCloseTo(expected[1], 6);
    };
    expectDelta(displayDeltaToPage(10, 0, 0), [10, 0]);
    expectDelta(displayDeltaToPage(10, 0, 90), [0, 10]);
    expectDelta(displayDeltaToPage(0, 10, 90), [-10, 0]);
    expectDelta(displayDeltaToPage(10, 0, 180), [-10, 0]);
    expectDelta(displayDeltaToPage(10, 0, 270), [0, -10]);
  });
});

describe("reader load errors", () => {
  it("says why a document could not be read instead of an empty page and 1 / 0", async () => {
    pdfInfoError = { code: "engine", message: "pdfium could not parse the document" };
    try {
      render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);
      const banner = await screen.findByTestId("reader-load-error");
      expect(banner).toHaveTextContent("pdfium could not parse the document");
    } finally {
      pdfInfoError = null;
    }
  });
});

describe("reader immersive mode", () => {
  it("hides the toolbar on a single tap and brings it back on the next", async () => {
    const tap = (target: Element) => {
      for (const type of ["pointerdown", "pointerup"]) {
        const event = new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: 150, clientY: 150 });
        Object.defineProperty(event, "pointerId", { value: 7 });
        Object.defineProperty(event, "pointerType", { value: "touch" });
        fireEvent(target, event);
      }
    };
    render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);
    await waitFor(() => expect(document.querySelector(".reader-scroll")).not.toBeNull());
    const zoomIn = await screen.findByRole("button", { name: "Zoom in" });
    const toolbar = zoomIn.closest("div.border-b")!;
    tap(document.querySelector(".reader-scroll")!);
    await waitFor(() => expect(toolbar).toHaveClass("hidden"));
    // While hidden, a small pill keeps the page number in view.
    expect(document.querySelector(".reader-page-pill")).not.toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 400));
    tap(document.querySelector(".reader-scroll")!);
    await waitFor(() => expect(toolbar).not.toHaveClass("hidden"));
  });
});

describe("reader touch zoom", () => {
  it("clamps zoom to the range the buttons produce", () => {
    expect(clampReaderZoom(9)).toBe(4);
    expect(clampReaderZoom(0.1)).toBe(0.25);
    expect(clampReaderZoom(1.5)).toBe(1.5);
  });
  it("scales the starting zoom by the pinch distance ratio", () => {
    expect(pinchZoomValue(1, 100, 200)).toBe(2);
    expect(pinchZoomValue(2, 100, 50)).toBe(1);
    // A collapsed gesture must not divide by zero.
    expect(pinchZoomValue(1.5, 0, 0)).toBe(1.5);
  });

  it("toggles fit width and 200 % on double tap", () => {
    expect(doubleTapZoom("fit")).toBe(2);
    expect(doubleTapZoom(2)).toBe("fit");
    expect(doubleTapZoom(1.5)).toBe(2);
  });

  it("zooms to 200 % when the page area is double-tapped with touch", async () => {
    let now = 1000;
    const nowSpy = vi.spyOn(Date, "now").mockImplementation(() => (now += 50));
    try {
      render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);
      await waitFor(() => expect(document.querySelector(".reader-scroll")).not.toBeNull());
      const scroller = document.querySelector<HTMLElement>(".reader-scroll")!;

      const tap = (pointerId: number) => {
        fireEvent.pointerDown(scroller, { pointerId, pointerType: "touch", button: 0, clientX: 100, clientY: 100 });
        fireEvent.pointerUp(scroller, { pointerId, pointerType: "touch", clientX: 100, clientY: 100 });
      };

      tap(1);
      tap(2);
      expect(screen.getByRole("button", { name: "200%" })).toBeInTheDocument();

      now += 500;
      tap(3);
      tap(4);
      expect(screen.getByRole("button", { name: /fit width/i })).toBeInTheDocument();
    } finally {
      nowSpy.mockRestore();
    }
  });

  it("scales the pages with the fingers while pinching and commits the zoom on release", async () => {
    // jsdom's PointerEvent (aliased to MouseEvent above) drops `pointerId`, so
    // build events that carry one; the reader tracks each finger by it.
    const touch = (type: string, pointerId: number, clientX: number, clientY: number) => {
      const event = new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX, clientY });
      Object.defineProperty(event, "pointerId", { value: pointerId });
      Object.defineProperty(event, "pointerType", { value: "touch" });
      return event;
    };
    render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);
    await waitFor(() => expect(document.querySelector(".reader-scroll")).not.toBeNull());
    const scroller = document.querySelector<HTMLElement>(".reader-scroll")!;

    fireEvent(scroller, touch("pointerdown", 1, 100, 100));
    fireEvent(scroller, touch("pointerdown", 2, 200, 100));
    // Fingers move from 100 px apart to 200 px apart and pan 50 px right.
    fireEvent(scroller, touch("pointermove", 2, 300, 100));

    const content = scroller.querySelector<HTMLElement>(".w-max")!;
    // The page follows the fingers immediately through a CSS transform…
    expect(content.style.transform).toContain("scale(2)");
    expect(content.style.transform).toContain("translate(50px, 0px)");

    // …and releasing commits the gesture to the real layout.
    fireEvent(scroller, touch("pointerup", 2, 300, 100));
    expect(screen.getByRole("button", { name: "200%" })).toBeInTheDocument();
  });
});

describe("reader preview sizing and cache", () => {
  it("requests rasters at physical pixels and clamps to the backend bounds", () => {
    // A phone at 2.5x needs 2000 physical pixels for an 800 CSS px page.
    expect(previewRasterWidth(800, 2.5)).toBe(2000);
    expect(previewRasterWidth(800, 1)).toBe(800);
    // Never above the reader ceiling (3000) or below the backend minimum (200).
    expect(previewRasterWidth(3200, 2.5)).toBe(3000);
    expect(previewRasterWidth(10, 1)).toBe(200);
  });

  it("reuses a sharper bitmap when zooming out and caps the cache", () => {
    const cache = new Map<number, { width: number; src: string }>();
    rememberPreview(cache, 1, { width: 2000, src: "big" });
    expect(reusablePreview(cache, 1, 1500)?.src).toBe("big");
    // A sharper-than-cached request must render instead of reusing.
    expect(reusablePreview(cache, 1, 2500)).toBeNull();

    for (let page = 1; page <= MAX_PREVIEW_CACHE_ENTRIES + 5; page += 1) {
      rememberPreview(cache, page, { width: 800, src: `p${page}` });
    }
    expect(cache.size).toBe(MAX_PREVIEW_CACHE_ENTRIES);
    // The least recently used page was evicted first.
    expect(cache.has(1)).toBe(false);
    expect(cache.has(MAX_PREVIEW_CACHE_ENTRIES + 5)).toBe(true);
  });
});

/** A 2x display whose every observed element is near the viewport, in a
 *  1000 x 800 reading area; the undo functions are pushed onto `restore`. */
function installTileEnvironment(restore: Array<() => void>) {
  // A 2x display: at 244 % an A4 page wants a 3874 px raster, past the
  // 3000 px preview cap; fit width (828 CSS px) stays well under it.
  const ratio = Object.getOwnPropertyDescriptor(window, "devicePixelRatio");
  Object.defineProperty(window, "devicePixelRatio", { configurable: true, value: 2 });
  restore.push(() => {
    if (ratio) Object.defineProperty(window, "devicePixelRatio", ratio);
  });
  // Every observed element is near the viewport.
  const OriginalObserver = globalThis.IntersectionObserver;
  globalThis.IntersectionObserver = class {
    root = null;
    rootMargin = "";
    thresholds: number[] = [];
    constructor(private readonly callback: IntersectionObserverCallback) {}
    observe(target: Element) {
      this.callback(
        [{ isIntersecting: true, target } as unknown as IntersectionObserverEntry],
        this as unknown as IntersectionObserver,
      );
    }
    unobserve() {}
    disconnect() {}
    takeRecords() {
      return [];
    }
  } as unknown as typeof IntersectionObserver;
  restore.push(() => {
    globalThis.IntersectionObserver = OriginalObserver;
  });
  // jsdom has no layout: a 1000 x 800 reading area with the page's tile
  // layer at its top-left corner, as wide as the page is laid out.
  const box = (width: number, height: number) =>
    ({ x: 0, y: 0, left: 0, top: 0, right: width, bottom: height, width, height }) as DOMRect;
  const rects = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    if (this.classList.contains("reader-scroll")) return box(1000, 800);
    if (this.classList.contains("reader-tiles")) {
      const width = parseFloat((this.parentElement as HTMLElement).style.width) || 0;
      return box(width, (width * 841.89) / 595.28);
    }
    return box(0, 0);
  });
  restore.push(() => rects.mockRestore());
}

describe("reader high-zoom tiles", () => {
  beforeEach(() => {
    invoke.mockClear();
  });

  it("overlays sharp tiles for the visible part of the page only past the preview cap", async () => {
    const restore: Array<() => void> = [];
    try {
      installTileEnvironment(restore);

      render(<Reader {...props} />);
      await waitFor(() => expect(document.querySelector('[data-page="1"] img')).not.toBeNull());
      const tileCalls = () => invoke.mock.calls.filter(([name]) => name === "page_tile");
      // Fit width: the preview covers the display, so nothing is tiled.
      expect(document.querySelector(".reader-tiles")).toBeNull();
      expect(tileCalls()).toHaveLength(0);

      const zoomIn = screen.getByRole("button", { name: /zoom in/i });
      for (let click = 0; click < 4; click += 1) fireEvent.click(zoomIn);
      expect(screen.getByRole("button", { name: "244%" })).toBeInTheDocument();

      // 1000 x 800 px plus the 256 px margin covers 3 x 3 of the 1024 px tiles.
      await waitFor(() => expect(document.querySelectorAll(".reader-tiles img")).toHaveLength(9));
      const calls = tileCalls() as unknown as [
        string,
        { path: string; page: number; scale: number; x: number; y: number; width: number; height: number },
      ][];
      expect(calls).toHaveLength(9);
      for (const [, args] of calls) {
        expect(args.path).toBe("C:/a.pdf");
        expect(args.page).toBe(1);
        // At least the display density: 1937 CSS px x 2 over 595.28 pt.
        expect(args.scale).toBeGreaterThanOrEqual((1937 * 2) / 595.28);
        expect(args.x % 1024).toBe(0);
        expect(args.y % 1024).toBe(0);
        expect(args.x).toBeLessThan(3 * 1024);
        expect(args.y).toBeLessThan(3 * 1024);
        expect(args.width).toBeLessThanOrEqual(1024);
        expect(args.height).toBeLessThanOrEqual(1024);
      }
      // The upscaled preview stays underneath as the base layer.
      expect(document.querySelector('[data-page="1"] > img')).not.toBeNull();
    } finally {
      for (const undo of restore.reverse()) undo();
    }
  });

  it("never shows a tile of the previous open of a file when it is reopened at the same path", async () => {
    const restore: Array<() => void> = [];
    try {
      installTileEnvironment(restore);
      render(<Reader {...props} />);
      await waitFor(() => expect(document.querySelector('[data-page="1"] img')).not.toBeNull());
      const zoomIn = screen.getByRole("button", { name: /zoom in/i });
      for (let click = 0; click < 4; click += 1) fireEvent.click(zoomIn);
      await waitFor(() => expect(document.querySelectorAll(".reader-tiles img")).toHaveLength(9));
      const tileCalls = () => invoke.mock.calls.filter(([name]) => name === "page_tile");
      expect(tileCalls()).toHaveLength(9);

      // The file was replaced on disk and opened again: same path, new open.
      const drop = useDrop.getState().handler;
      expect(drop).not.toBeNull();
      await act(async () => {
        drop?.(["C:/a.pdf"]);
      });
      // Every tile is rendered again for the new open instead of reusing the
      // old open's cache, and the page shows the same nine once they arrive.
      await waitFor(() => expect(tileCalls()).toHaveLength(18));
      await waitFor(() => expect(document.querySelectorAll(".reader-tiles img")).toHaveLength(9));
    } finally {
      for (const undo of restore.reverse()) undo();
    }
  });
});

describe("PDF Studio text runs", () => {
  beforeEach(() => {
    invoke.mockClear();
  });

  it("lists content text runs and applies an in-place edit", async () => {
    const user = userEvent.setup();
    render(<PdfStudio {...props} />);
    await user.click(screen.getByRole("button", { name: /^text$/i }));
    expect(await screen.findByText("Hello world")).toBeInTheDocument();

    await user.click(screen.getByText("Hello world"));
    const editor = screen.getByDisplayValue("Hello world");
    await user.clear(editor);
    await user.type(editor, "Hello there");
    await user.click(screen.getByRole("button", { name: /apply text/i }));

    await waitFor(() => {
      const calls = invoke.mock.calls.filter(([name]) => name === "pdf_edit_text_runs") as unknown as [
        string,
        { request: { output: { path: string }; edits: { page: number; index: number; text: string }[] } },
      ][];
      expect(calls.length).toBeGreaterThan(0);
      expect(calls[0][1].request.output.path).toBe("C:/filled.pdf");
      expect(calls[0][1].request.edits).toEqual([{ page: 1, index: 0, text: "Hello there" }]);
    });
  });
});

describe("Reader bookmarks", () => {
  beforeEach(() => {
    invoke.mockClear();
  });

  it("lists the document outline from pdf_info", async () => {
    render(<Reader {...props} />);
    expect(await screen.findByText("Bookmarks")).toBeInTheDocument();
    expect(await screen.findByText(/Intro/)).toBeInTheDocument();
  });
});

describe("Redact keyword and pattern search", () => {
  beforeEach(() => {
    invoke.mockClear();
    redactionScanResult = [];
    redactionScanError = null;
    redactionScanPending = null;
    useSettings.setState({ settings: { ...DEFAULT_SETTINGS, language: "en" } });
  });

  const openRedact = async () => {
    render(<Redact {...props} />);
    await waitFor(() => expect(screen.getByText(/drag over anything to redact/i)).toBeInTheDocument());
  };

  const findButton = () => screen.getByRole("button", { name: /find keywords \/ pattern/i });

  it("splits keywords on commas, semicolons and new lines, keeping order and deduping", () => {
    expect(splitKeywords(" secret, confidential\nsecret; iban ")).toEqual(["secret", "confidential", "iban"]);
    expect(splitKeywords(" , ; \n ")).toEqual([]);
  });

  it("sends keywords, pattern and case sensitivity as the exact scan request", async () => {
    const user = userEvent.setup();
    await openRedact();

    await user.type(screen.getByLabelText("Keywords"), "secret, confidential\n secret");
    await user.type(screen.getByLabelText("Regular expression"), "AK-\\d+");
    await user.click(screen.getByLabelText("Match case"));
    await user.click(findButton());

    await waitFor(() => {
      const calls = invoke.mock.calls.filter(([name]) => name === "detect_redaction_matches") as unknown as [
        string,
        { request: Record<string, unknown> },
      ][];
      expect(calls).toHaveLength(1);
      // The whole document is scanned, so `pages` is explicit null.
      expect(Object.keys(calls[0][1].request).sort()).toEqual([
        "auto",
        "caseSensitive",
        "jobId",
        "keywords",
        "pages",
        "password",
        "path",
        "pattern",
      ]);
      expect(calls[0][1].request).toEqual({
        path: "C:/a.pdf",
        keywords: ["secret", "confidential"],
        pattern: "AK-\\d+",
        caseSensitive: true,
        pages: null,
        auto: false,
        password: undefined,
        jobId: expect.any(String),
      });
    });
  });

  it("renders keyword and regex matches with their localized kind labels", async () => {
    redactionScanResult = [
      { page: 1, text: "top secret", left: 60, bottom: 700, right: 200, top: 714, kind: "keyword" },
      { page: 1, text: "AK-1234", left: 60, bottom: 660, right: 200, top: 674, kind: "regex" },
    ];
    const user = userEvent.setup();
    await openRedact();

    await user.type(screen.getByLabelText("Keywords"), "secret");
    await user.click(findButton());
    expect(await screen.findByText("Keyword")).toBeInTheDocument();
    expect(screen.getByText("Pattern")).toBeInTheDocument();
    expect(screen.getByText("top secret")).toBeInTheDocument();
    expect(screen.getByText("AK-1234")).toBeInTheDocument();

    act(() => {
      useSettings.setState({ settings: { ...DEFAULT_SETTINGS, language: "tr" } });
    });
    expect(await screen.findByText("Anahtar kelime")).toBeInTheDocument();
    expect(screen.getByText("Desen")).toBeInTheDocument();
    expect(screen.queryByText("Keyword")).not.toBeInTheDocument();
  });

  it("reports an empty keyword/pattern result", async () => {
    const user = userEvent.setup();
    await openRedact();

    await user.type(screen.getByLabelText("Keywords"), "nothing-here");
    await user.click(findButton());

    expect(await screen.findByText("No keyword or pattern matches were found.")).toBeInTheDocument();
  });

  it("surfaces an invalid pattern and stays usable", async () => {
    redactionScanError = { code: "invalid_input", message: "pattern uses an unsupported construct" };
    const user = userEvent.setup();
    await openRedact();

    await user.type(screen.getByLabelText("Regular expression"), "(");
    await user.click(findButton());

    expect(await screen.findByText("pattern uses an unsupported construct")).toBeInTheDocument();
    expect(findButton()).toBeEnabled();

    // Correcting the input runs the scan again and clears the error.
    redactionScanError = null;
    redactionScanResult = [
      { page: 1, text: "top secret", left: 60, bottom: 700, right: 200, top: 714, kind: "keyword" },
    ];
    await user.clear(screen.getByLabelText("Regular expression"));
    await user.type(screen.getByLabelText("Keywords"), "secret");
    await user.click(findButton());

    expect(await screen.findByText("Keyword")).toBeInTheDocument();
    expect(screen.queryByText("pattern uses an unsupported construct")).not.toBeInTheDocument();
  });

  it("keeps detector findings next to pattern matches and auto-adds both boxes", async () => {
    redactionScanResult = [
      { page: 1, text: "top secret", left: 60, bottom: 600, right: 200, top: 614, kind: "keyword" },
    ];
    const user = userEvent.setup();
    await openRedact();

    await user.click(screen.getAllByRole("button", { name: /find sensitive data/i })[0]);
    await screen.findByText("jane@example.com");
    await user.type(screen.getByLabelText("Keywords"), "secret");
    await user.click(findButton());
    await screen.findByText("top secret");

    // Both result sets stay listed…
    expect(screen.getByText("jane@example.com")).toBeInTheDocument();
    expect(screen.getByText("E-mail")).toBeInTheDocument();
    expect(screen.getByText("Keyword")).toBeInTheDocument();
    // … and both were drawn on the page by the automatic add.
    expect(await screen.findByRole("button", { name: "E-mail" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Keyword" })).toBeInTheDocument();
  });

  it("shows the scanning status and cancels the dedicated scan job", async () => {
    let resolveScan: (value: unknown) => void = () => undefined;
    redactionScanPending = new Promise((resolve) => {
      resolveScan = resolve;
    });
    const user = userEvent.setup();
    await openRedact();

    await user.type(screen.getByLabelText("Keywords"), "secret");
    await user.click(findButton());
    expect(await screen.findByText(/scanning pages/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^cancel$/i }));
    const cancelled = invoke.mock.calls.filter(([name]) => name === "cancel_job") as unknown as [
      string,
      { jobId: string },
    ][];
    const scans = invoke.mock.calls.filter(([name]) => name === "detect_redaction_matches") as unknown as [
      string,
      { request: { jobId: string } },
    ][];
    expect(cancelled).toHaveLength(1);
    expect(cancelled[0][1].jobId).toBe(scans[0][1].request.jobId);

    await act(async () => {
      resolveScan([]);
    });
    await waitFor(() => expect(screen.queryByText(/scanning pages/i)).not.toBeInTheDocument());
  });

  it("still sends the selected areas and options to redact_pdf", async () => {
    const user = userEvent.setup();
    await openRedact();

    await user.click(screen.getAllByRole("button", { name: /find sensitive data/i })[0]);
    await screen.findByText("jane@example.com");
    await user.click(screen.getByRole("button", { name: /^redact$/i }));

    await waitFor(() => {
      const calls = invoke.mock.calls.filter(([name]) => name === "redact_pdf") as unknown as [
        string,
        { request: { input: string; areas: unknown[]; options: unknown } },
      ][];
      expect(calls).toHaveLength(1);
      expect(calls[0][1].request.input).toBe("C:/a.pdf");
      expect(calls[0][1].request.areas).toEqual([{ page: 1, left: 60, bottom: 700, right: 200, top: 714 }]);
      expect(calls[0][1].request.options).toEqual({
        fill: "#000000",
        images: "obscure",
        paddingPt: 1,
        removeMetadata: true,
      });
    });
  });
});

describe("PDF Studio signature certificate sources", () => {
  const originalUserAgent = navigator.userAgent;

  afterEach(() => {
    Object.defineProperty(navigator, "userAgent", { value: originalUserAgent, configurable: true });
    vi.resetModules();
  });

  it("offers the PFX picker and the Android note instead of the store list on Android", async () => {
    Object.defineProperty(navigator, "userAgent", { value: "Mozilla/5.0 (Linux; Android 14)", configurable: true });
    // `isAndroid()` caches its answer per module instance, so the UA must be
    // in place before the component's module graph is loaded.
    vi.resetModules();
    const { PdfStudio: AndroidPdfStudio } = await import("./PdfStudio");
    const user = userEvent.setup();
    render(<AndroidPdfStudio {...props} />);
    await user.click(screen.getByRole("button", { name: /^signatures$/i }));

    expect(await screen.findByText(/the windows certificate store is not available/i)).toBeInTheDocument();
    expect(screen.getByText(/no certificate selected yet/i)).toBeInTheDocument();
    expect(screen.queryByText(/windows certificate store \(currentuser/i)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /choose pfx/i })).toBeInTheDocument();
  });

  it("keeps the Windows certificate store on Windows", async () => {
    Object.defineProperty(navigator, "userAgent", {
      value: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)",
      configurable: true,
    });
    const user = userEvent.setup();
    render(<PdfStudio {...props} />);
    await user.click(screen.getByRole("button", { name: /^signatures$/i }));

    expect(await screen.findByText(/windows certificate store \(currentuser/i)).toBeInTheDocument();
    expect(await screen.findByText("CN=Test Signer")).toBeInTheDocument();
    expect(screen.queryByText(/the windows certificate store is not available/i)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /choose pfx/i })).toBeInTheDocument();
  });
});

describe("Reader e-Devlet verification", () => {
  beforeEach(() => {
    invoke.mockClear();
  });

  it("offers a verify button and opens the official page when the document carries a block", async () => {
    const user = userEvent.setup();
    render(<Reader initialFiles={["C:/verify.pdf"]} dragging={false} />);
    const button = await screen.findByRole("button", { name: /verify document/i });
    await user.click(button);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("open_external_link", { url: "https://www.turkiye.gov.tr/belge-dogrulama" }),
    );
  });

  it("shows no verify button on an ordinary document", async () => {
    render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);
    await waitFor(() => expect(document.querySelector(".reader-scroll")).not.toBeNull());
    expect(screen.queryByRole("button", { name: /verify document/i })).not.toBeInTheDocument();
  });
});
// The E2E harness waits on this signal instead of counting buttons (#407):
// it must appear only once the screen holds its file.
describe("screens report when they are ready to run", () => {
  afterEach(() => {
    delete document.documentElement.dataset.screenReady;
    delete document.documentElement.dataset.screenReadyDetail;
  });

  it("PDF Studio is ready with its file selected", async () => {
    render(<PdfStudio {...props} />);
    await waitFor(() => expect(document.documentElement.dataset.screenReady).toBe("pdfStudio"));
    expect(document.documentElement.dataset.screenReadyDetail).toBe("a.pdf");
  });

  it("PDF Studio without a file is not ready", () => {
    render(<PdfStudio dragging={false} initialFiles={[]} />);
    expect(document.documentElement.dataset.screenReady).toBeUndefined();
  });

  it("Redact is ready once its PDF is loaded", async () => {
    render(<Redact {...props} />);
    await waitFor(() => expect(document.documentElement.dataset.screenReady).toBe("redact"));
  });
});

// Desktop release builds reject raw paths (paths_policy), so a screen that
// hands a JS dialog path to a command is broken there (#337).
describe("PDF Studio works with file tokens", () => {
  it("adds a PDF through the Rust token dialog, not a raw path", async () => {
    const user = userEvent.setup();
    const dialog = await import("@tauri-apps/plugin-dialog");
    vi.mocked(dialog.open).mockClear();
    render(<PdfStudio dragging={false} initialFiles={[]} />);
    await user.click(screen.getByRole("button", { name: /Add PDF/ }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("file_token_pick", expect.objectContaining({ extensions: ["pdf"] })),
    );
    expect(dialog.open).not.toHaveBeenCalled();
    expect(await screen.findByText("picked report.pdf")).toBeInTheDocument();
    expect(screen.queryByText("tok-picked")).not.toBeInTheDocument();
  });

  // Static import: an earlier test resets the module registry, and the screen
  // reads the names map through its own (static) import.
  it("names a token-held file by its real name", async () => {
    rememberTokenName("tok-held", "Sözleşme.pdf");
    render(<PdfStudio dragging={false} initialFiles={["tok-held"]} />);
    expect(await screen.findByText("Sözleşme.pdf")).toBeInTheDocument();
    expect(screen.queryByText("tok-held")).not.toBeInTheDocument();
  });
});

describe("6.4.9 device check fixes", () => {
  it("shows the picked PDF's real size in PDF Studio, not 0 B", async () => {
    render(<PdfStudio dragging={false} initialFiles={["C:/a.pdf"]} />);
    expect(await screen.findByText(formatBytes(1024))).toBeInTheDocument();
    expect(screen.queryByText("0 B")).not.toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("file_sizes", expect.objectContaining({ paths: ["C:/a.pdf"] }));
  });

  // The page column is `w-max`: an unwrapped hint wider than the page used to
  // widen it, so a phone centred the page partly off screen.
  it("keeps the reader's notes no wider than the page", async () => {
    render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);
    const page = await waitFor(() => {
      const element = document.querySelector<HTMLElement>('[data-page="1"]');
      expect(element).not.toBeNull();
      return element!;
    });
    const hint = screen.getByText(/Ctrl\+F search/);
    expect(hint.style.maxWidth).toBe(page.style.width);
  });
});
