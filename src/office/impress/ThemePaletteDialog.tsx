import { useState } from "react";
import { useT } from "../../lib/i18n";
import type { Theme } from "./shared";

const FONT_CHOICES = ["Calibri", "Georgia", "Arial", "Inter", "Times New Roman", "Consolas"];

export type CustomThemePatch = Partial<{
  background: string;
  title: string;
  body: string;
  accent: string;
  titleColor: string;
  bodyColor: string;
}>;

export function ThemePaletteDialog({
  baseTheme,
  initial,
  onSave,
  onReset,
  onClose,
}: {
  baseTheme: Theme;
  initial: CustomThemePatch | null | undefined;
  onSave: (patch: CustomThemePatch) => void;
  onReset: () => void;
  onClose: () => void;
}) {
  const t = useT();
  const [background, setBackground] = useState(initial?.background ?? baseTheme.background);
  const [titleColor, setTitleColor] = useState(initial?.titleColor ?? baseTheme.titleColor);
  const [bodyColor, setBodyColor] = useState(initial?.bodyColor ?? baseTheme.bodyColor);
  const [accent, setAccent] = useState(initial?.accent ?? baseTheme.accent);
  const [title, setTitle] = useState(initial?.title ?? baseTheme.title);
  const [body, setBody] = useState(initial?.body ?? baseTheme.body);

  return (
    <div
      className="modal-backdrop"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-label={t("impress.themeEditor.title")}
        data-testid="theme-palette-dialog"
        style={{ width: 420, maxWidth: "95vw" }}
      >
        <div className="modal-head">
          <h3>{t("impress.themeEditor.title")}</h3>
          <button type="button" className="btn btn-soft" onClick={onClose}>
            {t("common.close")}
          </button>
        </div>
        <div className="modal-body" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <div
            data-testid="theme-preview"
            style={{
              background,
              border: `2px solid ${accent}`,
              borderRadius: 8,
              padding: "14px 16px",
              display: "flex",
              flexDirection: "column",
              gap: 6,
            }}
          >
            <strong style={{ color: titleColor, fontFamily: title, fontSize: 18 }}>
              {t("impress.themeEditor.sampleTitle")}
            </strong>
            <span style={{ color: bodyColor, fontFamily: body, fontSize: 12 }}>
              {t("impress.themeEditor.sampleBody")}
            </span>
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
            <label className="field">
              <span>{t("impress.themeEditor.background")}</span>
              <input
                type="color"
                aria-label={t("impress.themeEditor.background")}
                value={background}
                onChange={(e) => setBackground(e.target.value)}
              />
            </label>
            <label className="field">
              <span>{t("impress.themeEditor.accent")}</span>
              <input
                type="color"
                aria-label={t("impress.themeEditor.accent")}
                value={accent}
                onChange={(e) => setAccent(e.target.value)}
              />
            </label>
            <label className="field">
              <span>{t("impress.themeEditor.titleColor")}</span>
              <input
                type="color"
                aria-label={t("impress.themeEditor.titleColor")}
                value={titleColor}
                onChange={(e) => setTitleColor(e.target.value)}
              />
            </label>
            <label className="field">
              <span>{t("impress.themeEditor.bodyColor")}</span>
              <input
                type="color"
                aria-label={t("impress.themeEditor.bodyColor")}
                value={bodyColor}
                onChange={(e) => setBodyColor(e.target.value)}
              />
            </label>
            <label className="field">
              <span>{t("impress.themeEditor.titleFont")}</span>
              <select className="input" value={title} onChange={(e) => setTitle(e.target.value)}>
                {FONT_CHOICES.map((font) => (
                  <option key={font} value={font}>
                    {font}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>{t("impress.themeEditor.bodyFont")}</span>
              <select className="input" value={body} onChange={(e) => setBody(e.target.value)}>
                {FONT_CHOICES.map((font) => (
                  <option key={font} value={font}>
                    {font}
                  </option>
                ))}
              </select>
            </label>
          </div>
        </div>
        <div className="modal-foot" style={{ justifyContent: "space-between" }}>
          <button
            type="button"
            className="btn btn-soft"
            onClick={() => {
              onReset();
              onClose();
            }}
          >
            {t("impress.themeEditor.reset")}
          </button>
          <div className="row" style={{ gap: 6 }}>
            <button type="button" className="btn btn-soft" onClick={onClose}>
              {t("common.cancel")}
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => {
                onSave({ background, title, body, accent, titleColor, bodyColor });
                onClose();
              }}
            >
              {t("common.save")}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
export default ThemePaletteDialog;
