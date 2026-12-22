import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import type { FieldIssue_Serialize, PdfFormFieldInfo_Serialize } from "../../lib/generated/specta";
import { ReaderFormBar } from "./ReaderFormBar";
import { ReaderFormOverlay, pdfRectToPercentBox } from "./ReaderFormOverlay";

const mockValidate = vi.fn();
const mockFill = vi.fn();

vi.mock("../../lib/typed-call", () => ({
  call: (fn: (c: Record<string, unknown>) => unknown) =>
    fn({
      pdfValidateForm: mockValidate,
      pdfFillForm: mockFill,
    }),
}));

vi.mock("../../lib/file-tokens", () => ({
  pickSaveToken: vi.fn(async () => ({
    token: "/out/form_filled.pdf",
    name: "form_filled.pdf",
    path: "/out/form_filled.pdf",
  })),
  suggestedOutputPath: vi.fn(async () => "/out/form_filled.pdf"),
}));

vi.mock("../../lib/mobile", () => ({
  isAndroid: () => false,
  saveFileOnAndroid: vi.fn(async () => null),
}));

vi.mock("../../lib/i18n", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/i18n")>();
  const t = Object.assign((key: string) => key, { plural: (key: string) => key });
  return { ...actual, useT: () => t, makeTranslate: () => t };
});

const geometry = {
  page: 1,
  width_pt: 500,
  height_pt: 800,
  display_width_pt: 500,
  display_height_pt: 800,
  rotation: 0,
};

const fields: PdfFormFieldInfo_Serialize[] = [
  {
    name: "fullName",
    fieldType: "text",
    flags: 0,
    required: true,
    readOnly: false,
    value: "",
    values: [],
    defaultValue: "",
    tooltip: "Full Name",
    maxLength: 80,
    multiline: false,
    password: false,
    comb: false,
    combo: false,
    editable: false,
    multiSelect: false,
    options: [],
    page: 1,
    rect: [50, 700, 250, 720],
    tabOrder: 1,
    widgetCount: 1,
    hasScript: false,
  },
  {
    name: "agree",
    fieldType: "checkbox",
    flags: 0,
    required: false,
    readOnly: false,
    value: "Off",
    values: [],
    defaultValue: "Off",
    tooltip: "Agree Terms",
    maxLength: null,
    multiline: false,
    password: false,
    comb: false,
    combo: false,
    editable: false,
    multiSelect: false,
    options: [],
    page: 1,
    rect: [50, 640, 70, 660],
    tabOrder: 2,
    widgetCount: 1,
    hasScript: false,
  },
  {
    name: "role",
    fieldType: "choice",
    flags: 0,
    required: false,
    readOnly: false,
    value: "",
    values: [],
    defaultValue: "",
    tooltip: "Role",
    maxLength: null,
    multiline: false,
    password: false,
    comb: false,
    combo: true,
    editable: false,
    multiSelect: false,
    options: [
      { value: "lawyer", label: "Lawyer" },
      { value: "accountant", label: "Accountant" },
    ],
    page: 1,
    rect: [50, 580, 200, 600],
    tabOrder: 3,
    widgetCount: 1,
    hasScript: false,
  },
];

function Harness() {
  const [active, setActive] = useState(true);
  const [values, setValues] = useState<Record<string, string>>({});
  const [issues, setIssues] = useState<FieldIssue_Serialize[]>([]);
  return (
    <div>
      <ReaderFormBar
        path="/docs/form.pdf"
        fields={fields}
        values={values}
        issues={issues}
        active={active}
        onToggleActive={() => setActive((v) => !v)}
        onIssues={setIssues}
        onReset={() => {
          setValues({});
          setIssues([]);
        }}
      />
      {active ? (
        <div style={{ position: "relative", width: 500, height: 800 }}>
          <ReaderFormOverlay
            fields={fields}
            page={1}
            geometry={geometry}
            values={values}
            issues={issues}
            onChange={(name, value) => setValues((prev) => ({ ...prev, [name]: value }))}
          />
        </div>
      ) : null}
    </div>
  );
}

describe("ReaderFormOverlay and ReaderFormBar", () => {
  beforeEach(() => {
    mockValidate.mockReset();
    mockFill.mockReset();
  });

  it("converts PDF bottom-left rects to top-left CSS percentages", () => {
    const box = pdfRectToPercentBox([50, 700, 250, 720], geometry);
    expect(box.left).toBeCloseTo(10);
    expect(box.top).toBeCloseTo(10);
    expect(box.width).toBeCloseTo(40);
    expect(box.height).toBeCloseTo(2.5);
  });

  it("edits text/checkbox/choice fields, displays validation issues, and saves filled copy", async () => {
    mockValidate.mockResolvedValue([
      { field: "fullName", code: "required", severity: "error", message: "Required field" },
    ]);
    mockFill.mockResolvedValue({ filled: 3, skipped: [], warnings: [] });

    render(<Harness />);
    fireEvent.click(screen.getByRole("button", { name: "reader.formValidate" }));
    await waitFor(() => expect(screen.getByLabelText("Full Name")).toHaveAttribute("data-invalid", "true"));

    fireEvent.change(screen.getByLabelText("Full Name"), { target: { value: "Ayse Yilmaz" } });
    fireEvent.click(screen.getByLabelText("Agree Terms"));
    fireEvent.change(screen.getByLabelText("Role"), { target: { value: "lawyer" } });

    fireEvent.click(screen.getByTestId("reader-form-save"));
    await waitFor(() =>
      expect(mockFill).toHaveBeenCalledWith({
        input: "/docs/form.pdf",
        output: { path: "/out/form_filled.pdf", overwrite: "unique_name" },
        values: [
          { name: "fullName", value: "Ayse Yilmaz" },
          { name: "agree", value: "Yes" },
          { name: "role", value: "lawyer" },
        ],
        password: null,
      }),
    );
  });
});
