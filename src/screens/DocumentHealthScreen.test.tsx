import { describe, expect, it, vi } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { DocumentHealthScreen } from "./DocumentHealthScreen";
import en from "../lib/i18n/en.json";

const { mockFixA11y, mockInspect, mockPickDoc, mockPickSave, mockPageText, mockVerifySigs } = vi.hoisted(() => ({
  mockFixA11y: vi.fn(),
  mockInspect: vi.fn(),
  mockPickDoc: vi.fn(),
  mockPickSave: vi.fn(),
  mockPageText: vi.fn(),
  mockVerifySigs: vi.fn(),
}));

vi.mock("../lib/api", () => ({
  editMetadata: vi.fn(),
  inspectDocument: mockInspect,
  pageText: mockPageText,
  pdfVerifySignatures: mockVerifySigs,
  pdfFixAccessibility: mockFixA11y,
}));

vi.mock("../lib/file-tokens", () => ({
  pickDocumentToken: mockPickDoc,
  pickSaveToken: mockPickSave,
}));

describe("DocumentHealthScreen (v5.4.0)", () => {
  it("renders health screen with high score on clean text", () => {
    render(<DocumentHealthScreen initialText="Temiz metin içeriği" />);
    expect(screen.getByText(en["health.title"])).toBeInTheDocument();
    expect(screen.getByText(en["health.score"])).toBeInTheDocument();
    expect(screen.getByText(en["health.clean"])).toBeInTheDocument();
  });

  it("detects personal data and allows 1-click fix interaction", () => {
    const dirtyText = "Ad: Mehmet, TCKN: 10000000146, IBAN: TR33 0006 1005 1978 6457 8412 01";
    render(
      <DocumentHealthScreen initialText={dirtyText} initialMetadata={{ author: "Mehmet Yılmaz", creator: "Word" }} />,
    );

    expect(screen.getByText(en["health.issue.tcknTitle"])).toBeInTheDocument();
    expect(screen.getByText(en["health.issue.ibanTitle"])).toBeInTheDocument();
    expect(screen.getByText(en["health.issue.metadataTitle"])).toBeInTheDocument();

    const fixButtons = screen.getAllByText(en["health.fixAll"]);
    expect(fixButtons.length).toBeGreaterThan(0);

    // Click the metadata fix button
    fireEvent.click(fixButtons[0]);
  });

  it("applies real PDF accessibility title and language fixes", async () => {
    mockPickDoc.mockResolvedValue({ token: "/tmp/report.pdf", name: "report.pdf" });
    mockPickSave.mockResolvedValue({ token: "/tmp/report-fixed.pdf", name: "report-fixed.pdf" });
    mockPageText.mockResolvedValue("Clean text");
    mockVerifySigs.mockResolvedValue({ signatures: [], warnings: [] });
    mockInspect.mockResolvedValue({
      pageCount: 1,
      fonts: [],
      titleOverride: "",
      language: "",
      authorOverride: "",
      creator: "",
      producer: "",
      subjectOverride: "",
    });
    mockFixA11y.mockResolvedValue({
      output: "/tmp/doc-accessible.pdf",
      titleSet: true,
      languageSet: true,
      displayDocTitleSet: true,
      markInfoSet: true,
      warnings: [],
    });

    render(<DocumentHealthScreen />);
    fireEvent.click(screen.getByText(en["health.pickFile"]));
    await waitFor(() => {
      expect(mockInspect).toHaveBeenCalledWith("/tmp/report.pdf");
    });
    const fixButtons = await screen.findAllByText(en["health.fixAll"]);
    fireEvent.click(fixButtons[0]);
    await waitFor(() => {
      expect(mockFixA11y).toHaveBeenCalled();
    });
  });
});
