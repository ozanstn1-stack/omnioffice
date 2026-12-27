import { useState } from "react";
import { GitCompare } from "lucide-react";
import { Card } from "../components/ui";
import { DropArea, ErrorBanner, FileChips, OptionCard, RunBar, Screen, TwoColumn } from "../components/shell";
import { comparePdfText, type PdfTextDiffResult } from "../lib/pdf-v22";
import { usePdfSession } from "../lib/session";

export function CompareScreen() {
  const session = usePdfSession({ accept: "pdf", multiple: true });
  const [diff, setDiff] = useState<PdfTextDiffResult | null>(null);

  const run = () =>
    session.run(async () => {
      const [left, right] = session.files;
      if (!left || !right) return;
      const result = await comparePdfText(left.bytes, right.bytes);
      setDiff(result);
    }, "Comparing PDFs");

  return (
    <Screen
      title="Compare PDFs"
      subtitle="Select two PDFs to compute a deterministic offline text diff."
      actions={<GitCompare size={18} className="muted" />}
    >
      <TwoColumn
        main={
          session.files.length < 2 ? (
            <DropArea session={session} hint="Choose 2 PDF files to compare" />
          ) : (
            <>
              <OptionCard title="Selected PDFs">
                <FileChips session={session} />
              </OptionCard>
              {diff ? (
                <OptionCard title={`Diff summary (${diff.unchanged} unchanged)`}>
                  <div className="flex flex-col gap-2 text-xs">
                    <p>
                      <strong>+{diff.added.length}</strong> added · <strong>-{diff.removed.length}</strong> removed
                    </p>
                    {diff.added.slice(0, 20).map((line, i) => (
                      <div key={`a-${i}`} className="px-2 py-1 rounded" style={{ background: "rgba(34,197,94,0.14)" }}>
                        + {line}
                      </div>
                    ))}
                    {diff.removed.slice(0, 20).map((line, i) => (
                      <div key={`r-${i}`} className="px-2 py-1 rounded" style={{ background: "rgba(239,68,68,0.14)" }}>
                        - {line}
                      </div>
                    ))}
                  </div>
                </OptionCard>
              ) : null}
            </>
          )
        }
        side={
          <>
            <Card soft className="p-4 text-xs muted leading-relaxed">
              Both PDFs are parsed locally with pdfjs-dist. No text ever leaves this browser tab.
            </Card>
            <ErrorBanner error={session.error} />
          </>
        }
      />
      <RunBar session={session} runLabel="Compare PDFs" onRun={() => void run()} disabled={session.files.length < 2} />
    </Screen>
  );
}
