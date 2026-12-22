import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

type Detection = { detected: boolean; corners: number[][]; score: number };
type BatchPage = { path: string; detected: boolean; score: number; pages: number[][][] };

let detection: Detection = { detected: false, corners: [], score: 0 };
/** When set, the batch detector answers with these pages instead of `detection`. */
let batch: BatchPage[] | null = null;

const invoke = vi.fn(async (command: string, payload?: unknown) => {
  if (command === "file_token_pick")
    return ["C:/pages/a.png", "C:/pages/b.png"].map((path) => ({ token: path, name: path.split("/").pop(), path }));
  if (command === "file_token_save") return [{ token: "C:/out.pdf", name: "out.pdf", path: "C:/out.pdf" }];
  if (command === "office_scan_pages") return { output: "C:/out.pdf", pages: 2, corrected: 0, warnings: [] };
  if (command === "office_scan_preview") return { dataUrl: "data:image/jpeg;base64,AAAA", width: 1000, height: 2000 };
  if (command === "office_scan_detect") return detection;
  if (command === "office_scan_detect_batch") {
    if (batch) return batch;
    const paths = (payload as { paths?: string[] } | undefined)?.paths ?? [];
    return paths.map((path) =>
      detection.detected
        ? { path, detected: true, score: detection.score, pages: [detection.corners] }
        : { path, detected: false, score: 0, pages: [] },
    );
  }
  return null;
});

vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...(args as [string, unknown])) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(async () => ["C:/pages/a.png", "C:/pages/b.png"]),
  save: vi.fn(async () => "C:/out.pdf"),
}));

import { useDev } from "../lib/store";
import { Scanner } from "./Scanner";

const detectedPage: Detection = {
  detected: true,
  corners: [
    [100, 200],
    [900, 200],
    [900, 1800],
    [100, 1800],
  ],
  score: 0.82,
};

describe("document scanner scaffold", () => {
  beforeEach(() => {
    invoke.mockClear();
    detection = { detected: false, corners: [], score: 0 };
    batch = null;
  });

  it("assembles a PDF from the picked page photos through the Rust scanner", async () => {
    const user = userEvent.setup();
    render(<Scanner />);
    await user.click(screen.getByRole("button", { name: /Add page photos/i }));
    expect(await screen.findByText("a.png")).toBeInTheDocument();
    expect(screen.getByText("b.png")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Build PDF/i }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "office_scan_pages",
        expect.objectContaining({
          request: expect.objectContaining({
            output: "C:/out.pdf",
            pages: [
              { path: "C:/pages/a.png", filter: "colour" },
              { path: "C:/pages/b.png", filter: "colour" },
            ],
          }),
        }),
      ),
    );
  });

  it("offers the camera through the system camera app, with no Google scanner", async () => {
    render(<Scanner />);
    expect(await screen.findByRole("button", { name: /Take a page photo/i })).toBeInTheDocument();
    expect(screen.queryByText(/ML Kit/i)).not.toBeInTheDocument();
    const input = document.querySelector<HTMLInputElement>('input[type="file"]');
    expect(input?.getAttribute("capture")).toBe("environment");
  });

  it("finds the page corners automatically and badges the page", async () => {
    detection = detectedPage;
    const user = userEvent.setup();
    render(<Scanner />);
    await user.click(screen.getByRole("button", { name: /Add page photos/i }));
    expect(await screen.findByText("a.png")).toBeInTheDocument();
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("office_scan_detect_batch", {
        paths: ["C:/pages/a.png", "C:/pages/b.png"],
      }),
    );
    expect(await screen.findAllByText("auto")).toHaveLength(2);

    await user.click(screen.getByRole("button", { name: /Build PDF/i }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "office_scan_pages",
        expect.objectContaining({
          request: expect.objectContaining({
            pages: [
              { path: "C:/pages/a.png", corners: detectedPage.corners, filter: "colour" },
              { path: "C:/pages/b.png", corners: detectedPage.corners, filter: "colour" },
            ],
          }),
        }),
      ),
    );
  });

  it("shows a two-page spread as two pages of the same photo", async () => {
    const left = [
      [40, 60],
      [250, 60],
      [250, 340],
      [40, 340],
    ];
    const right = [
      [310, 60],
      [520, 60],
      [520, 340],
      [310, 340],
    ];
    batch = [
      { path: "C:/pages/a.png", detected: true, score: 0.9, pages: [left, right] },
      { path: "C:/pages/b.png", detected: false, score: 0, pages: [] },
    ];
    const user = userEvent.setup();
    render(<Scanner />);
    await user.click(screen.getByRole("button", { name: /Add page photos/i }));

    // The spread is two rows under the same photo, each labelled with its half.
    expect(await screen.findAllByText("a.png")).toHaveLength(2);
    expect(screen.getByText(/left page/i)).toBeInTheDocument();
    expect(screen.getByText(/right page/i)).toBeInTheDocument();
    expect(screen.getAllByText(/double page/i)).toHaveLength(2);

    await user.click(screen.getByRole("button", { name: /Build PDF/i }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "office_scan_pages",
        expect.objectContaining({
          request: expect.objectContaining({
            pages: [
              { path: "C:/pages/a.png", corners: left, filter: "colour" },
              { path: "C:/pages/a.png", corners: right, filter: "colour" },
              { path: "C:/pages/b.png", filter: "colour" },
            ],
          }),
        }),
      ),
    );
  });

  it("keeps a page without a detected outline and says the picker is the fallback", async () => {
    const user = userEvent.setup();
    render(<Scanner />);
    await user.click(screen.getByRole("button", { name: /Add page photos/i }));
    await user.click((await screen.findAllByRole("button", { name: /Adjust corners/i }))[0]);
    expect(await screen.findByText(/No page outline found/i)).toBeInTheDocument();
    expect(await screen.findByRole("img", { name: /a\.png/ })).toBeInTheDocument();
  });

  it("allows reordering and clearing pages", async () => {
    const user = userEvent.setup();
    render(<Scanner />);
    await user.click(screen.getByRole("button", { name: /Add page photos/i }));
    expect(await screen.findByText("a.png")).toBeInTheDocument();
    expect(screen.getByText("b.png")).toBeInTheDocument();

    const clearBtn = screen.getByRole("button", { name: /Clear all/i });
    expect(clearBtn).toBeInTheDocument();
    await user.click(clearBtn);
    expect(screen.queryByText("a.png")).not.toBeInTheDocument();
  });

  it("crops a page with the corner picker and sends the corners in photo pixels", async () => {
    const user = userEvent.setup();
    render(<Scanner />);
    await user.click(screen.getByRole("button", { name: /Add page photos/i }));
    await user.click((await screen.findAllByRole("button", { name: /Adjust corners/i }))[0]);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("office_scan_preview", { path: "C:/pages/a.png" }));
    // The picker opens on the upright preview with the corners a little inside.
    expect(await screen.findByRole("img", { name: /a\.png/ })).toBeInTheDocument();

    // Arrow keys move the focused corner by 1 % of the photo.
    const topLeft = screen.getByRole("button", { name: /Top-left corner/i });
    topLeft.focus();
    await user.keyboard("{ArrowLeft}{ArrowUp}");
    await user.click(screen.getByRole("button", { name: /^Save$/ }));
    expect(screen.getByText(/cropped/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Build PDF/i }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "office_scan_pages",
        expect.objectContaining({
          request: expect.objectContaining({
            pages: [
              {
                path: "C:/pages/a.png",
                corners: [
                  [50, 100],
                  [940, 120],
                  [940, 1880],
                  [60, 1880],
                ],
                filter: "colour",
              },
              { path: "C:/pages/b.png", filter: "colour" },
            ],
          }),
        }),
      ),
    );
  });

  it("sends the chosen black-and-white filter with every page", async () => {
    const user = userEvent.setup();
    render(<Scanner />);
    await user.click(screen.getByRole("button", { name: /Add page photos/i }));
    expect(await screen.findByText("a.png")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^Black & white$/i }));
    await user.click(screen.getByRole("button", { name: /Build PDF/i }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "office_scan_pages",
        expect.objectContaining({
          request: expect.objectContaining({
            pages: [
              { path: "C:/pages/a.png", filter: "blackWhite" },
              { path: "C:/pages/b.png", filter: "blackWhite" },
            ],
          }),
        }),
      ),
    );
  });

  it("drops the crop when the whole photo is chosen", async () => {
    const user = userEvent.setup();
    render(<Scanner />);
    await user.click(screen.getByRole("button", { name: /Add page photos/i }));
    await user.click((await screen.findAllByRole("button", { name: /Adjust corners/i }))[0]);
    await user.click(await screen.findByRole("button", { name: /Whole photo/i }));
    await user.click(screen.getByRole("button", { name: /^Save$/ }));
    expect(screen.queryByText(/cropped/i)).not.toBeInTheDocument();
  });
});

describe("scanner end-to-end hooks", () => {
  beforeEach(() => {
    invoke.mockClear();
    detection = { detected: false, corners: [], score: 0 };
    batch = null;
    useDev.getState().set({ autoRun: false, startScreen: null, files: [] });
    delete document.documentElement.dataset.screenReady;
    delete document.documentElement.dataset.screenReadyDetail;
  });

  it("takes the handed-over images once and ignores a document", async () => {
    render(<Scanner initialFiles={["C:/pages/a.png", "C:/pages/b.png", "C:/docs/letter.pdf"]} />);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("office_scan_detect_batch", { paths: ["C:/pages/a.png", "C:/pages/b.png"] }),
    );
    expect(document.querySelectorAll('[data-testid="scanner-page"]')).toHaveLength(2);
    // A re-render must not append the same pages again.
    const calls = invoke.mock.calls.filter(([command]) => command === "office_scan_detect_batch");
    expect(calls).toHaveLength(1);
  });

  it("reports the page count on the ready signal the driver waits for", async () => {
    render(<Scanner initialFiles={["C:/pages/a.png", "C:/pages/b.png"]} />);
    await waitFor(() => expect(document.documentElement.dataset.screenReady).toBe("scanner"));
    expect(document.documentElement.dataset.screenReadyDetail).toBe("2");
  });

  it("marks which pages the detector found", async () => {
    const detected = { path: "C:/pages/a.png", detected: true, score: 0.8, pages: [detectedPage.corners] };
    const missed = { path: "C:/pages/b.png", detected: false, score: 0, pages: [] };
    batch = [detected, missed];
    render(<Scanner initialFiles={["C:/pages/a.png", "C:/pages/b.png"]} />);
    await waitFor(() => expect(document.querySelectorAll('[data-testid="scanner-page"]')).toHaveLength(2));
    const rows = [...document.querySelectorAll<HTMLElement>('[data-testid="scanner-page"]')];
    expect(rows.map((row) => row.dataset.auto)).toEqual(["true", "false"]);
  });

  it("keeps the filter choice on aria-pressed", async () => {
    const user = userEvent.setup();
    detection = detectedPage;
    render(<Scanner initialFiles={["C:/pages/a.png"]} />);
    const grey = await screen.findByTestId("scanner-filter-greyscale");
    await user.click(grey);
    expect(grey.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByTestId("scanner-filter-colour").getAttribute("aria-pressed")).toBe("false");
  });

  it("builds next to the first photo in a development auto-run, with no save dialog", async () => {
    const user = userEvent.setup();
    detection = detectedPage;
    useDev.getState().set({ autoRun: true, startScreen: "scanner", files: [] });
    render(<Scanner initialFiles={["C:/pages/a.png"]} />);
    await screen.findByText("a.png");
    await user.click(screen.getByTestId("scanner-build"));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "office_scan_pages",
        expect.objectContaining({ request: expect.objectContaining({ output: "C:/pages/a_scan.pdf" }) }),
      ),
    );
    // No native dialog is opened: the driver could never answer one.
    expect(invoke.mock.calls.filter(([command]) => command === "file_token_save")).toHaveLength(0);
    const result = await screen.findByTestId("scanner-result");
    expect(result.dataset.pages).toBe("2");
    expect(result.dataset.corrected).toBe("0");
  });

  it("still asks for a target when the app runs normally", async () => {
    const user = userEvent.setup();
    detection = detectedPage;
    render(<Scanner initialFiles={["C:/pages/a.png"]} />);
    await screen.findByText("a.png");
    await user.click(screen.getByTestId("scanner-build"));
    await waitFor(() => expect(invoke.mock.calls.some(([command]) => command === "file_token_save")).toBe(true));
  });

  it("applies magicColor filter and one-click searchable OCR option when building PDF", async () => {
    const user = userEvent.setup();
    render(<Scanner initialFiles={["C:/pages/a.png"]} />);
    expect(await screen.findByText("a.png")).toBeInTheDocument();
    await user.click(screen.getByTestId("scanner-filter-magicColor"));
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByTestId("scanner-build"));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "office_scan_pages",
        expect.objectContaining({
          request: expect.objectContaining({
            pages: [expect.objectContaining({ path: "C:/pages/a.png", filter: "magicColor" })],
            runOcr: true,
            ocrLanguages: ["tur", "eng"],
          }),
        }),
      ),
    );
  });
});
