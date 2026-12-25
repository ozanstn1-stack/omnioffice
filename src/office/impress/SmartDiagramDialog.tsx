import { useMemo, useState } from "react";
import type { SlideObject } from "../../lib/office-types";
import { useT } from "../../lib/i18n";
import { Dialog } from "../office-ui";
import { buildSmartDiagram, type SmartDiagramKind } from "./smart-diagrams";

const KINDS: SmartDiagramKind[] = ["process", "cycle", "hierarchy", "matrix", "pyramid", "timeline"];

export function SmartDiagramDialog({
  defaultAccent,
  widthPt,
  heightPt,
  onInsert,
  onClose,
}: {
  defaultAccent: string;
  widthPt: number;
  heightPt: number;
  onInsert: (objects: SlideObject[]) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [kind, setKind] = useState<SmartDiagramKind>("process");
  const [accent, setAccent] = useState(defaultAccent || "#2563EB");
  const [itemsText, setItemsText] = useState("Plan\nBuild\nVerify\nRelease");

  const objects = useMemo(
    () =>
      buildSmartDiagram({
        kind,
        items: itemsText.split(/\r?\n/),
        accent,
        x: Math.round(widthPt * 0.08),
        y: Math.round(heightPt * 0.24),
        w: Math.round(widthPt * 0.84),
        h: Math.round(heightPt * 0.56),
      }),
    [kind, itemsText, accent, widthPt, heightPt],
  );

  return (
    <Dialog title={t("impress.smartDiagram.title")} onClose={onClose} wide>
      <div className="stack" data-testid="smart-diagram-dialog" style={{ gap: 10 }}>
        <div className="row wrap" style={{ gap: 6 }}>
          {KINDS.map((candidate) => (
            <button
              key={candidate}
              type="button"
              className={`btn btn-sm ${kind === candidate ? "btn-primary" : "btn-soft"}`}
              onClick={() => setKind(candidate)}
            >
              {t(`impress.smartDiagram.${candidate}`)}
            </button>
          ))}
        </div>
        <div className="row" style={{ gap: 10, alignItems: "flex-start" }}>
          <label className="field" style={{ flex: 1 }}>
            <span>{t("impress.smartDiagram.items")}</span>
            <textarea className="input" rows={5} value={itemsText} onChange={(e) => setItemsText(e.target.value)} />
          </label>
          <label className="field">
            <span>{t("impress.smartDiagram.accent")}</span>
            <input
              type="color"
              aria-label={t("impress.smartDiagram.accent")}
              value={accent}
              onChange={(e) => setAccent(e.target.value)}
            />
          </label>
        </div>

        <svg
          viewBox={`0 0 ${widthPt} ${heightPt}`}
          style={{
            width: "100%",
            maxHeight: 170,
            background: "#F8FAFC",
            border: "1px solid var(--border)",
            borderRadius: 6,
          }}
        >
          {objects.map((obj) => {
            if (obj.kind === "line" && obj.line) {
              return (
                <line
                  key={obj.id}
                  x1={obj.x}
                  y1={obj.y}
                  x2={obj.line.x2}
                  y2={obj.line.y2}
                  stroke={obj.style?.stroke ?? accent}
                  strokeWidth={2}
                />
              );
            }
            const label = obj.text?.paragraphs?.[0]?.text ?? "";
            if (obj.kind === "ellipse") {
              return (
                <g key={obj.id}>
                  <ellipse
                    cx={obj.x + obj.w / 2}
                    cy={obj.y + obj.h / 2}
                    rx={obj.w / 2}
                    ry={obj.h / 2}
                    fill={obj.style?.fill ?? accent}
                  />
                  <text
                    x={obj.x + obj.w / 2}
                    y={obj.y + obj.h / 2 + 5}
                    textAnchor="middle"
                    fontSize={12}
                    fill="#FFFFFF"
                  >
                    {label}
                  </text>
                </g>
              );
            }
            return (
              <g key={obj.id}>
                <rect
                  x={obj.x}
                  y={obj.y}
                  width={obj.w}
                  height={obj.h}
                  rx={obj.kind === "roundRect" ? 10 : 0}
                  fill={obj.style?.fill ?? accent}
                />
                <text x={obj.x + obj.w / 2} y={obj.y + obj.h / 2 + 5} textAnchor="middle" fontSize={13} fill="#FFFFFF">
                  {label}
                </text>
              </g>
            );
          })}
        </svg>

        <div className="row" style={{ justifyContent: "flex-end", gap: 8 }}>
          <button type="button" className="btn btn-sm btn-soft" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button
            type="button"
            className="btn btn-sm btn-primary"
            onClick={() => {
              onInsert(objects);
              onClose();
            }}
          >
            {t("impress.smartDiagram.insert")}
          </button>
        </div>
      </div>
    </Dialog>
  );
}
export default SmartDiagramDialog;
