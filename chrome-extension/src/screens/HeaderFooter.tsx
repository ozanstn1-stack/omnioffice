import { useState } from "react";
import { AlignJustify } from "lucide-react";
import { Card, ColorInput, Field, Slider, TextInput } from "../components/ui";
import { DropArea, ErrorBanner, FileChips, OptionCard, Results, RunBar, Screen, TwoColumn } from "../components/shell";
import { stampHeaderFooter } from "../lib/pdf-v2";
import { parsePageSelection } from "../lib/format";
import { resultFor, suggestedName, usePdfSession } from "../lib/session";
import type { HeaderFooterOptions } from "../lib/types";

export function HeaderFooterScreen() {
  const session = usePdfSession({ accept: "pdf" });
  const [options, setOptions] = useState<HeaderFooterOptions>({
    headerLeft: "",
    headerCenter: "",
    headerRight: "",
    footerLeft: "",
    footerCenter: "Page {page} of {pages}",
    footerRight: "{bates}",
    batesPrefix: "DOC-",
    batesStart: 1,
    batesDigits: 6,
    fontSize: 9,
    margin: 24,
    color: "#333333",
    pages: [],
  });
  const [selection, setSelection] = useState("");

  const patch = (values: Partial<HeaderFooterOptions>) => setOptions((prev) => ({ ...prev, ...values }));

  const run = () =>
    session.run(async () => {
      if (!session.primary) return;
      const pages = selection.trim() ? (parsePageSelection(selection, session.info?.pageCount ?? 0) ?? []) : [];
      const bytes = await stampHeaderFooter(session.primary.bytes, { ...options, pages });
      return resultFor(
        suggestedName(session.primary.name, "_stamped"),
        bytes,
        `Bates ${options.batesPrefix}${String(options.batesStart).padStart(options.batesDigits, "0")}`,
      );
    }, "Applying headers, footers & Bates");

  return (
    <Screen
      title="Headers, Footers & Bates"
      subtitle="Use {page}, {pages}, and {bates} placeholders offline in your browser."
      actions={<AlignJustify size={18} className="muted" />}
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
              <OptionCard title="Headers & footers">
                <div className="grid gap-2" style={{ gridTemplateColumns: "1fr 1fr 1fr" }}>
                  <Field label="Header left">
                    <TextInput value={options.headerLeft} onChange={(e) => patch({ headerLeft: e.target.value })} />
                  </Field>
                  <Field label="Header center">
                    <TextInput value={options.headerCenter} onChange={(e) => patch({ headerCenter: e.target.value })} />
                  </Field>
                  <Field label="Header right">
                    <TextInput value={options.headerRight} onChange={(e) => patch({ headerRight: e.target.value })} />
                  </Field>
                  <Field label="Footer left">
                    <TextInput value={options.footerLeft} onChange={(e) => patch({ footerLeft: e.target.value })} />
                  </Field>
                  <Field label="Footer center">
                    <TextInput value={options.footerCenter} onChange={(e) => patch({ footerCenter: e.target.value })} />
                  </Field>
                  <Field label="Footer right">
                    <TextInput value={options.footerRight} onChange={(e) => patch({ footerRight: e.target.value })} />
                  </Field>
                </div>
              </OptionCard>
              <OptionCard title="Bates & style">
                <div className="grid gap-2" style={{ gridTemplateColumns: "1fr 1fr 1fr" }}>
                  <Field label="Prefix">
                    <TextInput value={options.batesPrefix} onChange={(e) => patch({ batesPrefix: e.target.value })} />
                  </Field>
                  <Field label="Start">
                    <TextInput
                      type="number"
                      value={options.batesStart}
                      onChange={(e) => patch({ batesStart: Math.max(0, Number(e.target.value) || 0) })}
                    />
                  </Field>
                  <Field label="Digits">
                    <TextInput
                      type="number"
                      value={options.batesDigits}
                      onChange={(e) => patch({ batesDigits: Math.max(1, Math.min(12, Number(e.target.value) || 6)) })}
                    />
                  </Field>
                </div>
                <Field label="Font size">
                  <Slider value={options.fontSize} min={6} max={24} onChange={(v) => patch({ fontSize: v })} />
                </Field>
                <Field label="Margin (pt)">
                  <Slider value={options.margin} min={8} max={90} onChange={(v) => patch({ margin: v })} />
                </Field>
                <Field label="Color">
                  <ColorInput value={options.color} onChange={(v) => patch({ color: v })} />
                </Field>
                <Field label="Pages" hint="Empty = all pages">
                  <TextInput value={selection} onChange={(e) => setSelection(e.target.value)} placeholder="all" />
                </Field>
              </OptionCard>
            </>
          )
        }
        side={
          <>
            <Card soft className="p-4 text-xs muted leading-relaxed">
              Supports <code>{"{page}"}</code>, <code>{"{pages}"}</code>, and <code>{"{bates}"}</code> tokens. Runs 100% locally.
            </Card>
            <ErrorBanner error={session.error} />
            <Results results={session.results} onClear={() => session.setResults([])} />
          </>
        }
      />
      <RunBar session={session} runLabel="Stamp & download" onRun={() => void run()} disabled={!session.primary} />
    </Screen>
  );
}
