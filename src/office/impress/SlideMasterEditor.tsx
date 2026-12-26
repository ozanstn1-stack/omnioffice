import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import type { Deck, Slide, SlideLayout, SlideMaster, SlideObject } from "../../lib/office-types";
import { newSlideMaster, uid } from "../../lib/office-types";
import { useT } from "../../lib/i18n";
import { Dialog } from "../office-ui";
import { THEMES } from "./presets";

function brandObject(
  kind: "topBar" | "footerBar" | "badge" | "watermark",
  accent: string,
  label: string,
  widthPt: number,
  heightPt: number,
): SlideObject {
  const base: SlideObject = {
    id: uid(),
    kind: "rect",
    x: 0,
    y: 0,
    w: widthPt,
    h: 10,
    rotation: 0,
    z: 0,
    text: null,
    image: null,
    style: { fill: accent, stroke: null, strokeWidthPt: 0, opacity: 1, cornerRadiusPt: 0, shadow: false },
    line: null,
    table: null,
    chart: null,
    groupId: null,
    name: kind,
  };
  if (kind === "topBar") return { ...base, y: 0, h: 10, name: "Top Accent Bar" };
  if (kind === "footerBar") return { ...base, y: heightPt - 24, h: 24, name: "Bottom Footer Bar" };
  if (kind === "badge") {
    return {
      ...base,
      kind: "roundRect",
      x: widthPt - 150,
      y: 20,
      w: 126,
      h: 30,
      style: { fill: accent, stroke: null, strokeWidthPt: 0, opacity: 0.92, cornerRadiusPt: 8, shadow: false },
      text: {
        paragraphs: [
          {
            text: label || "BRAND",
            level: 0,
            bold: true,
            italic: false,
            underline: false,
            sizePt: 11,
            color: "#FFFFFF",
            align: "center",
            bullet: false,
            runs: [],
          },
        ],
        valign: "middle",
        font: null,
        sizePt: 11,
        color: "#FFFFFF",
        align: "center",
      },
      name: label || "Brand Badge",
    };
  }
  return {
    ...base,
    kind: "text",
    x: 40,
    y: heightPt - 54,
    w: 280,
    h: 26,
    style: null,
    text: {
      paragraphs: [
        {
          text: label || "Confidential",
          level: 0,
          bold: false,
          italic: true,
          underline: false,
          sizePt: 11,
          color: "#64748B",
          align: "left",
          bullet: false,
          runs: [],
        },
      ],
      valign: "middle",
      font: null,
      sizePt: 11,
      color: "#64748B",
      align: "left",
    },
    name: label || "Tagline",
  };
}

export function SlideMasterEditor({
  deck,
  slide,
  update,
  onClose,
  onUseLayout,
}: {
  deck: Deck;
  slide: Slide;
  update: (mutate: (deck: Deck) => Deck, recordUndo?: boolean) => void;
  onClose: () => void;
  onUseLayout: (masterId: string, layout: SlideLayout) => void;
}) {
  const t = useT();
  const masters = deck.masters ?? [];
  const [activeId, setActiveId] = useState(
    slide.masterId && masters.some((m) => m.id === slide.masterId) ? slide.masterId : (masters[0]?.id ?? ""),
  );
  const [brandLabel, setBrandLabel] = useState("OmniOffice");
  const active = masters.find((m) => m.id === activeId) ?? masters[0];
  const widthPt = deck.size?.widthPt || 960;
  const heightPt = deck.size?.heightPt || 540;
  const themeObj = THEMES.find((th) => th.id === (active?.theme || deck.theme)) ?? THEMES[0]!;
  const previewBg = active?.background ?? themeObj.background;

  const patchMaster = (masterId: string, fn: (m: SlideMaster) => SlideMaster, undo = true) =>
    update(
      (cur) => ({
        ...cur,
        masters: (cur.masters ?? []).map((m) => (m.id === masterId ? fn(m) : m)),
      }),
      undo,
    );

  const addMaster = () => {
    const master = newSlideMaster(`Master ${masters.length + 1}`);
    setActiveId(master.id);
    update((cur) => ({ ...cur, masters: [...(cur.masters ?? []), master] }));
  };

  const deleteMaster = (masterId: string) => {
    if (masters.length <= 1) return;
    const remaining = masters.filter((m) => m.id !== masterId);
    setActiveId(remaining[0]?.id ?? "");
    update((cur) => ({ ...cur, masters: remaining }));
  };

  const addLayout = (masterId: string) => {
    const layout: SlideLayout = {
      id: uid(),
      name: `Layout ${(active?.layouts.length ?? 0) + 1}`,
      kind: "blank",
      objects: [],
    };
    patchMaster(masterId, (m) => ({ ...m, layouts: [...m.layouts, layout] }));
  };

  return (
    <Dialog title={t("impress.masters")} onClose={onClose} wide>
      <div className="row" style={{ alignItems: "flex-start", gap: 14 }} data-testid="slide-master-editor">
        <div className="stack" style={{ minWidth: 150, gap: 6 }}>
          {masters.map((master) => (
            <div key={master.id} className="row" style={{ gap: 4 }}>
              <button
                type="button"
                className={`btn btn-sm ${master.id === active?.id ? "btn-primary" : "btn-soft"}`}
                style={{ flex: 1, justifyContent: "flex-start" }}
                onClick={() => setActiveId(master.id)}
              >
                {master.name}
              </button>
              {masters.length > 1 ? (
                <button
                  type="button"
                  className="icon-btn"
                  aria-label={t("common.delete")}
                  onClick={() => deleteMaster(master.id)}
                >
                  <Trash2 size={12} />
                </button>
              ) : null}
            </div>
          ))}
          <button type="button" className="btn btn-sm btn-soft" onClick={addMaster}>
            <Plus size={12} /> {t("impress.addMaster")}
          </button>
        </div>

        {active ? (
          <div className="stack" style={{ flex: 1, gap: 10 }}>
            <div className="grid gap-2" style={{ gridTemplateColumns: "1fr 1fr auto" }}>
              <label className="field">
                <span>{t("impress.masterName")}</span>
                <input
                  className="input input-sm"
                  value={active.name}
                  onChange={(e) => patchMaster(active.id, (m) => ({ ...m, name: e.target.value }), false)}
                />
              </label>
              <label className="field">
                <span>{t("impress.theme")}</span>
                <select
                  className="input input-sm"
                  value={active.theme || deck.theme}
                  onChange={(e) => patchMaster(active.id, (m) => ({ ...m, theme: e.target.value }))}
                >
                  {THEMES.map((th) => (
                    <option key={th.id} value={th.id}>
                      {th.name}
                    </option>
                  ))}
                </select>
              </label>
              <label className="field">
                <span>{t("impress.background")}</span>
                <div className="row" style={{ gap: 4, alignItems: "center" }}>
                  <input
                    type="color"
                    aria-label={t("impress.background")}
                    value={previewBg}
                    onChange={(e) => patchMaster(active.id, (m) => ({ ...m, background: e.target.value }))}
                  />
                  <button
                    type="button"
                    className="btn btn-sm btn-soft"
                    onClick={() => patchMaster(active.id, (m) => ({ ...m, background: null }))}
                  >
                    {t("impress.clearBackground")}
                  </button>
                </div>
              </label>
            </div>

            <div
              data-testid="master-mini-preview"
              style={{
                position: "relative",
                width: "100%",
                aspectRatio: `${widthPt}/${heightPt}`,
                maxHeight: 150,
                background: previewBg,
                border: "1px solid var(--border)",
                borderRadius: 6,
                overflow: "hidden",
              }}
            >
              {active.objects.map((obj) => (
                <div
                  key={obj.id}
                  style={{
                    position: "absolute",
                    left: `${(obj.x / widthPt) * 100}%`,
                    top: `${(obj.y / heightPt) * 100}%`,
                    width: `${(obj.w / widthPt) * 100}%`,
                    height: `${(obj.h / heightPt) * 100}%`,
                    background: obj.style?.fill ?? "transparent",
                    borderRadius: obj.kind === "roundRect" ? 4 : 0,
                    color: obj.text?.color ?? themeObj.bodyColor,
                    fontSize: 9,
                    display: "flex",
                    alignItems: "center",
                    justifyContent: obj.text?.align === "center" ? "center" : "flex-start",
                    padding: "0 4px",
                    overflow: "hidden",
                    whiteSpace: "nowrap",
                  }}
                >
                  {obj.text?.paragraphs?.[0]?.text ?? ""}
                </div>
              ))}
            </div>

            <div className="stack" style={{ gap: 6 }}>
              <div className="row wrap" style={{ gap: 6, alignItems: "center" }}>
                <input
                  className="input input-sm"
                  style={{ maxWidth: 160 }}
                  aria-label={t("impress.masterBrandLabel")}
                  value={brandLabel}
                  onChange={(e) => setBrandLabel(e.target.value)}
                />
                {(["topBar", "footerBar", "badge", "watermark"] as const).map((kind) => (
                  <button
                    key={kind}
                    type="button"
                    className="btn btn-sm btn-soft"
                    onClick={() =>
                      patchMaster(active.id, (m) => ({
                        ...m,
                        objects: [...m.objects, brandObject(kind, themeObj.accent, brandLabel, widthPt, heightPt)],
                      }))
                    }
                  >
                    + {t(`impress.masterObj.${kind}`)}
                  </button>
                ))}
              </div>
              {active.objects.length > 0 ? (
                <div className="row wrap" style={{ gap: 4 }}>
                  {active.objects.map((obj) => (
                    <span
                      key={obj.id}
                      className="btn btn-sm btn-soft"
                      style={{ cursor: "default", gap: 4, padding: "2px 8px" }}
                    >
                      {obj.name || obj.kind}
                      <button
                        type="button"
                        className="icon-btn"
                        aria-label={t("common.remove")}
                        onClick={() =>
                          patchMaster(active.id, (m) => ({
                            ...m,
                            objects: m.objects.filter((cand) => cand.id !== obj.id),
                          }))
                        }
                      >
                        ×
                      </button>
                    </span>
                  ))}
                </div>
              ) : null}
            </div>

            <div className="stack" style={{ gap: 4 }}>
              <strong className="small">{t("impress.layouts")}</strong>
              {active.layouts.map((layout) => (
                <div key={layout.id} className="row" style={{ gap: 4, alignItems: "center" }}>
                  <input
                    className="input input-sm"
                    value={layout.name}
                    onChange={(e) =>
                      patchMaster(
                        active.id,
                        (m) => ({
                          ...m,
                          layouts: m.layouts.map((l) => (l.id === layout.id ? { ...l, name: e.target.value } : l)),
                        }),
                        false,
                      )
                    }
                  />
                  <button
                    type="button"
                    className={`btn btn-sm ${slide.masterId === active.id && slide.layoutId === layout.id ? "btn-primary" : "btn-soft"}`}
                    onClick={() => onUseLayout(active.id, layout)}
                  >
                    {t("impress.useLayout")}
                  </button>
                  <button
                    type="button"
                    className="icon-btn"
                    aria-label={t("common.delete")}
                    onClick={() =>
                      patchMaster(active.id, (m) => ({ ...m, layouts: m.layouts.filter((l) => l.id !== layout.id) }))
                    }
                  >
                    ×
                  </button>
                </div>
              ))}
              <button type="button" className="btn btn-sm btn-soft" onClick={() => addLayout(active.id)}>
                + {t("impress.addLayout")}
              </button>
            </div>

            <div className="row wrap" style={{ justifyContent: "flex-end", gap: 6 }}>
              <button
                type="button"
                className="btn btn-sm btn-soft"
                onClick={() =>
                  update((cur) => ({
                    ...cur,
                    slides: cur.slides.map((s) => (s.id === slide.id ? { ...s, masterId: active.id } : s)),
                  }))
                }
              >
                {t("impress.applyMasterCurrent")}
              </button>
              <button
                type="button"
                className="btn btn-sm btn-primary"
                onClick={() =>
                  update((cur) => ({
                    ...cur,
                    slides: cur.slides.map((s) => ({ ...s, masterId: active.id })),
                  }))
                }
              >
                {t("impress.applyMasterAll")}
              </button>
            </div>
          </div>
        ) : null}
      </div>
    </Dialog>
  );
}
export default SlideMasterEditor;
