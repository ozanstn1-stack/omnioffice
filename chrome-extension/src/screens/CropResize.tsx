import { useState } from "react";
import { Crop } from "lucide-react";
import { Card } from "../components/ui";
import { DropArea, ErrorBanner, FileChips, OptionCard, Results, RunBar, Screen, TwoColumn } from "../components/shell";
import { cropOrResizePdf, type ResizePreset } from "../lib/pdf-v22";
import { resultFor, suggestedName, usePdfSession } from "../lib/session";

export function CropResizeScreen() {
  const session = usePdfSession({ accept: "pdf" });
  const [margin, setMargin] = useState(0);
  const [resizeTo, setResizeTo] = useState<ResizePreset>("keep");

  const run = () =>
    session.run(async () => {
      if (!session.primary) return;
      const out = await cropOrResizePdf(session.primary.bytes, {
        marginPt: margin > 0 ? { top: margin, right: margin, bottom: margin, left: margin } : undefined,
        resizeTo,
      });
      return resultFor(
        suggestedName(session.primary.name, "_resized"),
        out,
        `Margin ${margin} pt · ${resizeTo.toUpperCase()}`,
      );
    }, "Cropping & resizing");

  return (
    <Screen
      title="Crop & Resize"
      subtitle="Trim page margins and scale PDFs to A4 or Letter completely offline."
      actions={<Crop size={18} className="muted" />}
    >
      <TwoColumn
        main={
          !session.primary ? (
            <DropArea session={session} />
          ) : (
            <>
              <OptionCard title="Document">
                <FileChips session={session} />
              </OptionCard>
              <OptionCard title="Options">
                <div className="flex flex-col gap-3 text-xs">
                  <label className="flex items-center justify-between gap-3">
                    <span>Crop margin (pt)</span>
                    <input
                      type="number"
                      className="input w-24"
                      min={0}
                      max={200}
                      value={margin}
                      onChange={(e) => setMargin(Math.max(0, Number(e.target.value) || 0))}
                    />
                  </label>
                  <label className="flex items-center justify-between gap-3">
                    <span>Page size preset</span>
                    <select
                      className="input w-32"
                      value={resizeTo}
                      onChange={(e) => setResizeTo(e.target.value as ResizePreset)}
                    >
                      <option value="keep">Keep original</option>
                      <option value="a4">A4</option>
                      <option value="letter">Letter</option>
                    </select>
                  </label>
                </div>
              </OptionCard>
            </>
          )
        }
        side={
          <>
            <Card soft className="p-4 text-xs muted leading-relaxed">
              Margins are applied to every page via CropBox. Standard presets scale page content proportionally.
            </Card>
            <ErrorBanner error={session.error} />
            <Results results={session.results} onClear={() => session.setResults([])} />
          </>
        }
      />
      <RunBar session={session} runLabel="Apply & save" onRun={() => void run()} disabled={!session.primary} />
    </Screen>
  );
}
