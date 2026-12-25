import { useState } from "react";
import { ShieldCheck } from "lucide-react";
import { Card, Toggle } from "../components/ui";
import { DropArea, ErrorBanner, FileChips, OptionCard, Results, RunBar, Screen, TwoColumn } from "../components/shell";
import { sanitizePdf } from "../lib/pdf-v2";
import { resultFor, suggestedName, usePdfSession } from "../lib/session";
import type { SanitizeOptions } from "../lib/types";

export function SanitizeScreen() {
  const session = usePdfSession({ accept: "pdf" });
  const [options, setOptions] = useState<SanitizeOptions>({
    stripMetadata: true,
    stripAnnotations: true,
    flattenForms: false,
    stripScripts: true,
  });

  const patch = (values: Partial<SanitizeOptions>) => setOptions((prev) => ({ ...prev, ...values }));

  const run = () =>
    session.run(async () => {
      if (!session.primary) return;
      const res = await sanitizePdf(session.primary.bytes, options);
      const summary = [
        res.removed.metadata ? "metadata cleared" : null,
        res.removed.annotations ? `${res.removed.annotations} annotations removed` : null,
        res.removed.scriptsRemoved ? `${res.removed.scriptsRemoved} actions/scripts removed` : null,
        res.removed.formsFlattened ? "forms flattened" : null,
      ]
        .filter(Boolean)
        .join(" · ");
      return resultFor(suggestedName(session.primary.name, "_sanitized"), res.bytes, summary || "Clean copy saved");
    }, "Sanitizing PDF");

  return (
    <Screen
      title="Sanitize PDF"
      subtitle="Strip hidden metadata, XMP streams, annotations, and JavaScript actions locally."
      actions={<ShieldCheck size={18} className="muted" />}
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
              <OptionCard title="Cleanup options">
                <Toggle
                  checked={options.stripMetadata}
                  onChange={(v) => patch({ stripMetadata: v })}
                  label="Clear document metadata & XMP stream"
                />
                <Toggle
                  checked={options.stripScripts}
                  onChange={(v) => patch({ stripScripts: v })}
                  label="Remove OpenAction, AA & JavaScript triggers"
                />
                <Toggle
                  checked={options.stripAnnotations}
                  onChange={(v) => patch({ stripAnnotations: v })}
                  label="Remove comments, links & page annotations"
                />
                <Toggle
                  checked={options.flattenForms}
                  onChange={(v) => patch({ flattenForms: v })}
                  label="Flatten interactive AcroForm fields"
                />
              </OptionCard>
            </>
          )
        }
        side={
          <>
            <Card soft className="p-4 text-xs muted leading-relaxed">
              Sanitization runs completely inside this browser tab. The original file is untouched and a clean copy is saved.
            </Card>
            <ErrorBanner error={session.error} />
            <Results results={session.results} onClear={() => session.setResults([])} />
          </>
        }
      />
      <RunBar session={session} runLabel="Sanitize & download" onRun={() => void run()} disabled={!session.primary} />
    </Screen>
  );
}
