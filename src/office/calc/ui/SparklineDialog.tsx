import { useState } from "react";
import { useT } from "../../../lib/i18n";
import type { Sparkline } from "../../../lib/office-types";
import { Dialog } from "../../office-ui";

/** Sparkline creation/management dialog bundled inside CalcDialogsBundle. */
export function SparklineDialog({
  defaultLocation,
  defaultRange,
  onAdd,
  onClose,
}: {
  defaultLocation: string;
  defaultRange: string;
  onAdd: (sparkline: Sparkline) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [location, setLocation] = useState(defaultLocation);
  const [range, setRange] = useState(defaultRange);
  const [kind, setKind] = useState<"line" | "column" | "winLoss">("line");
  const [showMarkers, setShowMarkers] = useState(false);

  return (
    <Dialog title={t("calc.sparkline.title")} onClose={onClose}>
      <div className="flex flex-col gap-3">
        <label className="flex flex-col gap-1 text-xs">
          <span>{t("calc.sparkline.location")}</span>
          <input className="input input-sm" value={location} onChange={(e) => setLocation(e.target.value)} />
        </label>
        <label className="flex flex-col gap-1 text-xs">
          <span>{t("calc.sparkline.range")}</span>
          <input className="input input-sm" value={range} onChange={(e) => setRange(e.target.value)} />
        </label>
        <label className="flex flex-col gap-1 text-xs">
          <span>{t("calc.sparkline.kind")}</span>
          <select
            className="input input-sm"
            value={kind}
            onChange={(e) => setKind(e.target.value as "line" | "column" | "winLoss")}
          >
            <option value="line">{t("calc.sparkline.line")}</option>
            <option value="column">{t("calc.sparkline.column")}</option>
            <option value="winLoss">{t("calc.sparkline.winLoss")}</option>
          </select>
        </label>
        <label className="flex items-center gap-2 text-xs">
          <input type="checkbox" checked={showMarkers} onChange={(e) => setShowMarkers(e.target.checked)} />
          <span>{t("calc.sparkline.markers")}</span>
        </label>
        <div className="flex items-center justify-end gap-2 pt-1">
          <button type="button" className="btn btn-sm" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button
            type="button"
            className="btn btn-sm btn-primary"
            disabled={!location.trim() || !range.trim()}
            onClick={() => {
              onAdd({
                location: location.trim().toUpperCase(),
                range: range.trim().toUpperCase(),
                kind,
                color: "#2563EB",
                negativeColor: "#DC2626",
                showMarkers,
              });
              onClose();
            }}
          >
            {t("common.add")}
          </button>
        </div>
      </div>
    </Dialog>
  );
}
