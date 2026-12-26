import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { PresenterRemoteDialog } from "./PresenterRemoteDialog";
import { ViewTab } from "./ImpressRibbonTabs";
import { PresenterPanel } from "./SlideshowChrome";
import { THEMES } from "./presets";
import { newDeck } from "../../lib/office-types";
import * as remoteApi from "../../lib/presenter-remote";

vi.mock("../../lib/presenter-remote", async () => {
  const actual = await vi.importActual<typeof import("../../lib/presenter-remote")>("../../lib/presenter-remote");
  return {
    ...actual,
    getPresenterRemoteStatus: vi.fn(),
    startPresenterRemote: vi.fn(),
    stopPresenterRemote: vi.fn(),
    updatePresenterRemoteState: vi.fn(),
  };
});

const SAMPLE_DECK = newDeck("Demo");

describe("presenter remote", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("encodes SVG as an image data URI without injecting markup", () => {
    const uri = remoteApi.svgToDataUrl('<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>');
    expect(uri.startsWith("data:image/svg+xml;charset=utf-8,")).toBe(true);
    expect(uri).not.toContain("<svg");
  });

  it("starts, displays QR img (never raw SVG), and stops the remote server", async () => {
    vi.mocked(remoteApi.getPresenterRemoteStatus).mockResolvedValue({
      running: false,
      url: null,
      token: null,
      port: null,
      qrSvg: null,
    });
    vi.mocked(remoteApi.startPresenterRemote).mockResolvedValue({
      running: true,
      url: "http://192.168.1.10:55443/?t=0123456789abcdef0123456789abcdef",
      token: "0123456789abcdef0123456789abcdef",
      port: 55443,
      qrSvg: '<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>',
    });
    vi.mocked(remoteApi.stopPresenterRemote).mockResolvedValue(undefined);
    const onStatusChange = vi.fn();
    const onClose = vi.fn();

    const { container } = render(
      <PresenterRemoteDialog
        initialState={{
          slideIndex: 0,
          totalSlides: 1,
          title: "Demo",
          notes: "Intro notes",
          shade: "none",
          elapsedMs: 0,
          active: false,
        }}
        onStatusChange={onStatusChange}
        onClose={onClose}
      />,
    );

    const startBtn = await screen.findByRole("button", { name: /start/i });
    fireEvent.click(startBtn);

    const img = await screen.findByRole("img");
    expect(img.getAttribute("src")?.startsWith("data:image/svg+xml;charset=utf-8,")).toBe(true);
    expect(img.parentElement?.querySelector(":scope > svg")).toBeNull();
    expect(container.querySelector("svg[width='180']")).toBeNull();
    expect(onStatusChange).toHaveBeenCalledWith(true);

    const stopBtn = screen.getByRole("button", { name: /stop/i });
    fireEvent.click(stopBtn);

    await waitFor(() => expect(remoteApi.stopPresenterRemote).toHaveBeenCalledTimes(1));
    expect(onStatusChange).toHaveBeenLastCalledWith(false);
  });

  it("renders remote trigger in ViewTab and PresenterPanel", () => {
    const openFromRibbon = vi.fn();
    const openFromPanel = vi.fn();
    render(
      <>
        <ViewTab view="normal" onView={vi.fn()} onStart={vi.fn()} onOpenRemote={openFromRibbon} />
        <PresenterPanel
          deck={SAMPLE_DECK}
          slide={SAMPLE_DECK.slides[0]!}
          nextSlide={undefined}
          theme={THEMES[0]!}
          objectStyle={() => undefined}
          elapsedMs={15_000}
          onOpenRemote={openFromPanel}
          onPrevious={vi.fn()}
          onNext={vi.fn()}
        />
      </>,
    );

    const buttons = screen.getAllByRole("button", { name: /remote/i });
    expect(buttons.length).toBe(2);
    fireEvent.click(buttons[0]!);
    fireEvent.click(buttons[1]!);
    expect(openFromRibbon).toHaveBeenCalledTimes(1);
    expect(openFromPanel).toHaveBeenCalledTimes(1);
  });
});
