import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { PdfAttachmentsPanel } from "./PdfAttachmentsPanel";

const mockList = vi.fn();
const mockExtract = vi.fn();
const mockEmbed = vi.fn();
const mockRemove = vi.fn();

vi.mock("../../lib/typed-call", () => ({
  call: (fn: (c: Record<string, unknown>) => unknown) =>
    fn({
      pdfListAttachments: mockList,
      pdfExtractAttachment: mockExtract,
      pdfEmbedAttachment: mockEmbed,
      pdfRemoveAttachment: mockRemove,
    }),
}));

vi.mock("../../lib/file-tokens", () => ({
  pickDocumentToken: vi.fn(async () => ({ token: "/docs/fatura.xml", name: "fatura.xml", path: "/docs/fatura.xml" })),
  pickSaveToken: vi.fn(async (name: string) => ({ token: `/out/${name}`, name, path: `/out/${name}` })),
  suggestedOutputPath: vi.fn(async (p: string, s: string) => `${p}${s}.pdf`),
}));

vi.mock("../../lib/i18n", () => ({
  useT: () => (key: string) => key,
}));

vi.mock("../../lib/mobile", () => ({
  isAndroid: () => false,
  pickAndroidFiles: vi.fn(async () => []),
  saveFileOnAndroid: vi.fn(async () => null),
}));

describe("PdfAttachmentsPanel", () => {
  beforeEach(() => {
    mockList.mockReset();
    mockExtract.mockReset();
    mockEmbed.mockReset();
    mockRemove.mockReset();
  });

  it("lists, embeds, extracts, and removes PDF attachments", async () => {
    const initial = [
      {
        name: "mevcut.xml",
        mimeType: "text/xml",
        description: "E-Fatura XML",
        sizeBytes: 1200,
        relationship: "Alternative",
      },
    ];
    mockList.mockResolvedValue(initial);
    mockExtract.mockResolvedValue("/out/mevcut.xml");
    mockEmbed.mockResolvedValue([
      ...initial,
      {
        name: "fatura.xml",
        mimeType: "text/xml",
        description: "UBL eki",
        sizeBytes: 850,
        relationship: "Source",
      },
    ]);
    mockRemove.mockResolvedValue([]);

    render(<PdfAttachmentsPanel input="/docs/sample.pdf" />);
    expect(await screen.findByText("mevcut.xml")).toBeInTheDocument();
    expect(within(screen.getByTestId("attachment-row")).getByText("Alternative")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "attachments.extract" }));
    await waitFor(() =>
      expect(mockExtract).toHaveBeenCalledWith("/docs/sample.pdf", "mevcut.xml", "/out/mevcut.xml", null),
    );

    fireEvent.change(screen.getByPlaceholderText("attachments.descriptionPlaceholder"), {
      target: { value: "UBL eki" },
    });
    fireEvent.change(screen.getByLabelText("attachments.relationship"), { target: { value: "Source" } });
    fireEvent.click(screen.getByRole("button", { name: "attachments.embed" }));
    await waitFor(() =>
      expect(mockEmbed).toHaveBeenCalledWith(
        "/docs/sample.pdf",
        "/docs/fatura.xml",
        expect.stringContaining("_attached"),
        "UBL eki",
        "Source",
      ),
    );
    expect(await screen.findByText("fatura.xml")).toBeInTheDocument();

    fireEvent.click(screen.getAllByRole("button", { name: "attachments.remove" })[0]);
    await waitFor(() =>
      expect(mockRemove).toHaveBeenCalledWith(
        "/docs/sample.pdf",
        "mevcut.xml",
        expect.stringContaining("_no_attachments"),
      ),
    );
  });
});
