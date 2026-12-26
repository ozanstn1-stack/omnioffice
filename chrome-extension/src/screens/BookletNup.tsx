import { useState } from "react";
import { BookOpen } from "lucide-react";
import { Card, Toggle } from "../components/ui";
import { DropArea, ErrorBanner, FileChips, OptionCard, Results, RunBar, Screen, TwoColumn } from "../components/shell";
import { imposeNupOrBooklet } from "../lib/pdf-v21";
import { resultFor, suggestedName, usePdfSession } from "../lib/session";
import type { BookletNupOptions } from "../lib/types";

export function BookletNupScreen() {
  const session = usePdfSession({ accept: "pdf" });
  const [options, setOptions] = useState<BookletNupOptions>({
    mode: "booklet",
    orientation: "landscape",
    binding: "ltr",
    marginPt: 18,
    gutterPt: 12,
    drawBorders: false,
  });

  const patch = (values: Partial<BookletNupOptions>) => setOptions((prev) => ({ ...prev, ...values }));

  const run = () =>
    session.run(async () => {
      if (!session.primary) return;
      const out = await imposeNupOrBooklet(session.primary.bytes, options);
      const suffix = options.mode === "booklet" ? "_booklet" : `_${options.mode}`;
      return resultFor(suggestedName(session.primary.name, suffix), out, `${options.mode.toUpperCase()} (${options.orientation})`);
    }, "Imposing pages");

  return (
    <Screen
      title="Booklet & N-up"
      subtitle="Arrange pages into 2-up, 4-up, or saddle-stitch foldable booklets locally."
      actions={<BookOpen size={18} className="muted" />}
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
              <OptionCard title="Layout">
                <div className="grid grid-cols-2 gap-3 text-xs">
                  <label className="flex flex-col gap-1">
                    <span className="muted">Mode</span>
                    <select
                      className="input"
                      value={options.mode}
                      onChange={(e) => patch({ mode: e.target.value as BookletNupOptions["mode"] })}
                    >
                      <option value="booklet">Booklet (saddle-stitch)</option>
                      <option value="2up">2-up sheets</option>
                      <option value="4up">4-up grid</option>
                    </select>
                  </label>
                  <label className="flex flex-col gap-1">
                    <span className="muted">Orientation</span>
                    <select
                      className="input"
                      value={options.orientation}
                      onChange={(e) => patch({ orientation: e.target.value as BookletNupOptions["orientation"] })}
                    >
                      <option value="landscape">Landscape</option>
                      <option value="portrait">Portrait</option>
                    </select>
                  </label>
                  {options.mode === "booklet" ? (
                    <label className="flex flex-col gap-1">
                      <span className="muted">Binding</span>
                      <select
                        className="input"
                        value={options.binding}
                        onChange={(e) => patch({ binding: e.target.value as BookletNupOptions["binding"] })}
                      >
                        <option value="ltr">Left-to-right (LTR)</option>
                        <option value="rtl">Right-to-left (RTL)</option>
                      </select>
                    </label>
                  ) : null}
                  <label className="flex flex-col gap-1">
                    <span className="muted">Margin (pt)</span>
                    <input
                      type="number"
                      className="input"
                      min={0}
                      max={72}
                      value={options.marginPt}
                      onChange={(e) => patch({ marginPt: Number(e.target.value) || 0 })}
                    />
                  </label>
                  <label className="flex flex-col gap-1">
                    <span className="muted">Gutter (pt)</span>
                    <input
                      type="number"
                      className="input"
                      min={0}
                      max={72}
                      value={options.gutterPt}
                      onChange={(e) => patch({ gutterPt: Number(e.target.value) || 0 })}
                    />
                  </label>
                </div>
                <Toggle
                  checked={options.drawBorders}
                  onChange={(v) => patch({ drawBorders: v })}
                  label="Draw thin borders around placed pages"
                />
              </OptionCard>
            </>
          )
        }
        side={
          <>
            <Card soft className="p-4 text-xs muted leading-relaxed">
              Booklet mode pads your PDF to a multiple of 4 pages so front and back sheets fold cleanly in half.
            </Card>
            <ErrorBanner error={session.error} />
            <Results results={session.results} onClear={() => session.setResults([])} />
          </>
        }
      />
      <RunBar session={session} runLabel="Create & download" onRun={() => void run()} disabled={!session.primary} />
    </Screen>
  );
}
