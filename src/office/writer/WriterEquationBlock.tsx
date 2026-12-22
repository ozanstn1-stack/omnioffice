import { useState } from "react";
import { Trash2 } from "lucide-react";
import { useT } from "../../lib/i18n";
import { renderLatexHtml } from "./latex-math";

export interface EquationBlockValue {
  type: "equation";
  latex: string;
  display?: boolean;
  label?: string;
}

const QUICK_SNIPPETS = [
  { key: "frac", text: "\\frac{a}{b}", title: "a/b" },
  { key: "sqrt", text: "\\sqrt{x}", title: "√x" },
  { key: "sum", text: "\\sum_{i=1}^{n}", title: "∑" },
  { key: "int", text: "\\int_{a}^{b}", title: "∫" },
  { key: "alpha", text: "\\alpha", title: "α" },
  { key: "pi", text: "\\pi", title: "π" },
  { key: "pm", text: "\\pm", title: "±" },
];

export function StaticEquationBlock({ block }: { block: EquationBlockValue }) {
  const display = block.display !== false;
  return (
    <div
      className="writer-equation-block"
      data-testid="writer-equation"
      style={{
        display: display ? "flex" : "inline-flex",
        alignItems: "center",
        justifyContent: display ? "space-between" : "center",
        gap: 12,
        padding: display ? "8px 14px" : "2px 6px",
        margin: display ? "8px 0" : "0 2px",
        borderRadius: 6,
        background: "var(--surface-2, #f8fafc)",
        fontFamily: "'Cambria Math', Georgia, serif",
        fontSize: "1.08em",
      }}
    >
      <span
        style={{ flex: 1, textAlign: display ? "center" : "left" }}
        dangerouslySetInnerHTML={{ __html: renderLatexHtml(block.latex || "") }}
      />
      {block.label ? (
        <span className="muted" style={{ fontSize: "0.85em", fontFamily: "inherit" }}>
          ({block.label})
        </span>
      ) : null}
    </div>
  );
}

export function WriterEquationBlock({
  block,
  onUpdate,
  onDelete,
}: {
  block: EquationBlockValue;
  onUpdate?: (next: EquationBlockValue) => void;
  onDelete?: () => void;
}) {
  const t = useT();
  const [editing, setEditing] = useState(!block.latex.trim());
  const display = block.display !== false;

  if (!editing || !onUpdate) {
    return (
      <div
        role="button"
        tabIndex={0}
        contentEditable={false}
        onClick={() => onUpdate && setEditing(true)}
        onKeyDown={(event) => {
          if (onUpdate && (event.key === "Enter" || event.key === " ")) {
            event.preventDefault();
            setEditing(true);
          }
        }}
        style={{ cursor: onUpdate ? "pointer" : "default" }}
        title={onUpdate ? t("writer.equationEditHint") : undefined}
      >
        <StaticEquationBlock block={block} />
      </div>
    );
  }

  return (
    <div
      contentEditable={false}
      data-testid="writer-equation-editor"
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 8,
        padding: 10,
        margin: "8px 0",
        borderRadius: 8,
        border: "1px solid var(--border)",
        background: "var(--surface)",
      }}
    >
      <StaticEquationBlock block={block} />
      <input
        type="text"
        className="input"
        aria-label={t("writer.equationLatex")}
        value={block.latex}
        placeholder={t("writer.equationLatexPlaceholder")}
        onChange={(event) => onUpdate({ ...block, latex: event.target.value })}
      />
      <div className="row" style={{ flexWrap: "wrap", gap: 4 }}>
        {QUICK_SNIPPETS.map((snippet) => (
          <button
            key={snippet.key}
            type="button"
            className="btn btn-soft"
            style={{ fontSize: 11, padding: "2px 6px" }}
            onClick={() => onUpdate({ ...block, latex: `${block.latex}${block.latex ? " " : ""}${snippet.text}` })}
          >
            {snippet.title}
          </button>
        ))}
      </div>
      <div className="row" style={{ flexWrap: "wrap", gap: 8, alignItems: "center" }}>
        <label className="row" style={{ gap: 4, fontSize: 12 }}>
          <input
            type="checkbox"
            checked={display}
            onChange={(event) => onUpdate({ ...block, display: event.target.checked })}
          />
          {t("writer.equationDisplay")}
        </label>
        <input
          type="text"
          className="input"
          aria-label={t("writer.equationLabel")}
          value={block.label ?? ""}
          placeholder={t("writer.equationLabelPlaceholder")}
          onChange={(event) => onUpdate({ ...block, label: event.target.value })}
          style={{ width: 120, fontSize: 12 }}
        />
        <span className="spacer" />
        <button type="button" className="btn btn-primary" style={{ fontSize: 12 }} onClick={() => setEditing(false)}>
          {t("common.done")}
        </button>
        {onDelete ? (
          <button type="button" className="icon-btn" title={t("common.delete")} onClick={onDelete}>
            <Trash2 size={14} />
          </button>
        ) : null}
      </div>
    </div>
  );
}
export default WriterEquationBlock;
