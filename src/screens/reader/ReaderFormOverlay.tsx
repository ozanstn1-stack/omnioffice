import type { CSSProperties } from "react";
import type { FieldIssue_Serialize, PdfFormFieldInfo_Serialize } from "../../lib/generated/specta";
import type { PageGeometry } from "../../lib/types";

export interface PercentBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

const clampPct = (value: number): number => Math.max(0, Math.min(100, value));

/**
 * Converts a PDF bottom-left `/Rect` (`[x1, y1, x2, y2]`) into CSS percentages
 * relative to the page box (`display_width_pt × display_height_pt`).
 */
export function pdfRectToPercentBox(rect: [number, number, number, number], geometry: PageGeometry): PercentBox {
  const pageW = Math.max(1, geometry.display_width_pt);
  const pageH = Math.max(1, geometry.display_height_pt);
  const x1 = Math.min(rect[0], rect[2]);
  const x2 = Math.max(rect[0], rect[2]);
  const y1 = Math.min(rect[1], rect[3]);
  const y2 = Math.max(rect[1], rect[3]);
  const left = clampPct((x1 / pageW) * 100);
  const top = clampPct(((pageH - y2) / pageH) * 100);
  const width = clampPct(((x2 - x1) / pageW) * 100);
  const height = clampPct(((y2 - y1) / pageH) * 100);
  return { left, top, width, height };
}

export function isFillableField(field: PdfFormFieldInfo_Serialize): boolean {
  return !field.readOnly && field.fieldType !== "pushbutton" && field.fieldType !== "signature";
}

export function isCheckedValue(value: string): boolean {
  const norm = value.trim().toLowerCase();
  return norm !== "" && norm !== "off" && norm !== "false" && norm !== "0" && norm !== "no";
}

export function ReaderFormOverlay({
  fields,
  page,
  geometry,
  values,
  issues,
  onChange,
}: {
  fields: readonly PdfFormFieldInfo_Serialize[];
  page: number;
  geometry: PageGeometry;
  values: Readonly<Record<string, string>>;
  issues: readonly FieldIssue_Serialize[];
  onChange: (name: string, value: string) => void;
}) {
  const pageFields = fields.filter((field) => field.page === page && field.rect !== null);
  if (pageFields.length === 0) return null;

  const issueByField = new Map<string, FieldIssue_Serialize>();
  for (const issue of issues) {
    if (!issueByField.has(issue.field)) issueByField.set(issue.field, issue);
  }

  const stopPropagation = (event: { stopPropagation: () => void }) => event.stopPropagation();

  return (
    <div
      className="reader-form-overlay"
      data-testid={`reader-form-overlay-${page}`}
      style={{ position: "absolute", inset: 0, pointerEvents: "none", zIndex: 4 }}
    >
      {pageFields.map((field) => {
        const rect = field.rect!;
        const box = pdfRectToPercentBox(rect, geometry);
        const value = values[field.name] ?? field.value ?? "";
        const issue = issueByField.get(field.name);
        const disabled = field.readOnly || field.fieldType === "pushbutton" || field.fieldType === "signature";
        const borderColor = issue
          ? issue.severity === "error"
            ? "var(--danger, #dc2626)"
            : "var(--warn, #d97706)"
          : "var(--accent, #2563eb)";
        const baseStyle: CSSProperties = {
          position: "absolute",
          left: `${box.left}%`,
          top: `${box.top}%`,
          width: `${Math.max(box.width, 2)}%`,
          height: `${Math.max(box.height, 2)}%`,
          pointerEvents: "auto",
          boxSizing: "border-box",
          border: `1.5px solid ${borderColor}`,
          borderRadius: 2,
          background: disabled ? "rgba(148, 163, 184, 0.16)" : "rgba(255, 255, 255, 0.88)",
          color: "#0f172a",
          fontSize: Math.max(10, Math.min(14, (box.height / 100) * geometry.display_height_pt * 0.58)),
          padding: field.fieldType === "checkbox" ? 0 : "0 4px",
        };
        const title = issue ? `${field.tooltip ?? field.name} — ${issue.message}` : (field.tooltip ?? field.name);

        if (field.fieldType === "checkbox") {
          return (
            <label
              key={field.name}
              title={title}
              style={{
                ...baseStyle,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                cursor: disabled ? "not-allowed" : "pointer",
              }}
            >
              <input
                type="checkbox"
                aria-label={field.tooltip || field.name}
                data-form-field={field.name}
                data-invalid={issue?.severity === "error" ? "true" : undefined}
                checked={isCheckedValue(value)}
                disabled={disabled}
                onPointerDown={stopPropagation}
                onClick={stopPropagation}
                onChange={(event) => onChange(field.name, event.target.checked ? "Yes" : "Off")}
              />
            </label>
          );
        }

        if (field.fieldType === "choice" || field.fieldType === "radio") {
          const opts = field.options ?? [];
          return (
            <select
              key={field.name}
              title={title}
              aria-label={field.tooltip || field.name}
              data-form-field={field.name}
              data-invalid={issue?.severity === "error" ? "true" : undefined}
              value={value}
              disabled={disabled}
              style={baseStyle}
              onPointerDown={stopPropagation}
              onClick={stopPropagation}
              onChange={(event) => onChange(field.name, event.target.value)}
            >
              <option value="">—</option>
              {opts.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label || opt.value}
                </option>
              ))}
            </select>
          );
        }

        if (field.fieldType === "text" && field.multiline) {
          return (
            <textarea
              key={field.name}
              title={title}
              aria-label={field.tooltip || field.name}
              data-form-field={field.name}
              data-invalid={issue?.severity === "error" ? "true" : undefined}
              value={value}
              maxLength={field.maxLength ?? undefined}
              disabled={disabled}
              style={{ ...baseStyle, resize: "none", padding: 3 }}
              onPointerDown={stopPropagation}
              onClick={stopPropagation}
              onChange={(event) => onChange(field.name, event.target.value)}
            />
          );
        }

        return (
          <input
            key={field.name}
            type={field.password ? "password" : "text"}
            title={title}
            aria-label={field.tooltip || field.name}
            data-form-field={field.name}
            data-invalid={issue?.severity === "error" ? "true" : undefined}
            value={value}
            maxLength={field.maxLength ?? undefined}
            disabled={disabled}
            style={baseStyle}
            onPointerDown={stopPropagation}
            onClick={stopPropagation}
            onChange={(event) => onChange(field.name, event.target.value)}
          />
        );
      })}
    </div>
  );
}
