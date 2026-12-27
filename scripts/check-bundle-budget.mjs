#!/usr/bin/env node
// Enforces the production bundle budget. Run after `npx vite build`.
//
// The entry chunk must stay small because every startup pays for it; the
// per-chunk and total budgets catch a screen that stops being tree-shakeable
// or a dependency that creeps into the shared graph.

import { readFileSync, readdirSync } from "node:fs";
import { gzipSync } from "node:zlib";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const dist = join(root, "dist");
const assets = join(dist, "assets");

const html = readFileSync(join(dist, "index.html"), "utf8");
const entryMatch = html.match(/src="[^"]*\/assets\/(index-[^"]+\.js)"/);
if (!entryMatch) {
  console.error("bundle budget: the entry chunk is not referenced from dist/index.html");
  process.exit(1);
}
const entry = entryMatch[1];

const sizes = new Map();
for (const file of readdirSync(assets).filter((name) => name.endsWith(".js"))) {
  sizes.set(file, gzipSync(readFileSync(join(assets, file))).length);
}

const entryKb = (sizes.get(entry) ?? 0) / 1024;
const totalKb = [...sizes.values()].reduce((sum, value) => sum + value, 0) / 1024;
const [largestName, largestBytes] = [...sizes.entries()]
  .filter(([name]) => name !== entry)
  .sort((a, b) => b[1] - a[1])[0] ?? ["", 0];
const largestKb = largestBytes / 1024;

// Raised to 61 in 6.4.5 (#316, group 1): the typed command wrappers and the
// generated specta table the command palette needs at startup add about
// 0.2 KB gzip to the entry, which the Linux CI measured at 60.1 KB against
// the old 60 KB cap. The total cap is unchanged.
//
// Raised to 62 in 7.1 (#531 D13): the desk-task palette commands and the
// disabled-reason rows: the catalogue itself is loaded as its own chunk, but
// the registry wiring and the row rendering the palette needs at startup push
// the entry to 61.3 KB gzip against the old 61 KB cap.
// Reduced to 58 in 11.1.0 (Paket A): extracted `Toasts` into `components/toasts`,
// split prompt Zustand stores into `lib/prompt-stores`, moved `OverwriteDialog`
// and `PasswordDialog` into `components/prompt-dialogs`, and lazy-mounted all
// four global prompt dialogs inside `global-overlays.tsx` so `files.tsx`,
// `data-loss-dialog`, `file-conflict-dialog`, and `compatibility` leave the
// entry chunk (62.0 -> 56.5 KB gzip).
const ENTRY_BUDGET_KB = 58;
const CHUNK_BUDGET_KB = 100;
// The v6.0.0 audit asked for a budget per route, not just one global number: a
// screen can load slowly even while the total stays flat. These caps cover the
// chunks that carry an editor or a large route (measured sizes plus a small
// margin at 6.0.1); anything not listed falls back to CHUNK_BUDGET_KB.
const ROUTE_BUDGETS = {
  react: 72,
  CalcEditor: 52,
  WriterEditor: 35,
  ImpressEditor: 30,
  "calc-functions": 30,
  templates: 14,
  Ai: 14,
  Reader: 12,
  PdfStudio: 12,
  Invoices: 10,
};
const baseName = (file) => file.replace(/\.js$/, "").replace(/-[A-Za-z0-9_-]{8}$/, "");
// History: 450 → 485 (4.7.0) → 500 (4.9.0) → 505 (5.0.0) → 515 (5.4.0) →
// 525 → 530 (6.1 routing/proofing wiring, see 6.0.1 notes).
// Reduced to 480 in 6.0.1 (B5): the English and Turkish dictionaries moved
// from JS chunks to JSON assets (`src/lib/i18n/*.json`, fetched at runtime),
// which took ~71 KB gzip out of the total. The cap now tracks the audit's
// <=480 KB target; a future raise needs its own justified PR.
// Raised to 490 in 6.4 (Phase C, #341): the profession desks, the pre-send
// check, the notification deadline calculator, the period audit and the
// phone bottom bar add about 12 KB gzip in total. Each one is a lazy chunk or
// lazy-mounted dialog; the entry stays under its 60 KB cap.
// Raised to 500 in 6.5 (#341 C3 and C5): the evidence bundle screen and the
// official letter wizard add about 7 KB gzip, both as lazy chunks; the entry
// is unchanged (59.5 KB). That leaves room for C13 before the next review.
// Raised to 505 in 6.7 (#508/#509 C6): the template field form and the person
// card dialog (CSV/vCard import/export, encrypted-card UI) add about 4 KB gzip
// as a lazy route and a lazy dialog; the entry is unchanged.
// Raised to 510 in 6.8 (#341 C13): the model-level office diff engine and its
// viewer add about 3 KB gzip, used by the Compare route and the version-history
// dialog (both lazy); the entry chunk is unchanged.
// Raised to 515 in 6.9 (#341 C7): the Turkish task pack engine and the aiPacks
// route (four packs + verification, both lazy) add about 5 KB gzip; the entry
// chunk is unchanged.
// Raised to 520 in 6.11 (#341 C14): the LAN sync card and its plan list run
// on the Sync screen; the crypto and transport live in Rust.
// Raised to 524 in 7.31 (new interface): the hub sidebar, the New menu and
// the Home create row add about 3 KB gzip; the sidebar is its own lazy chunk,
// so the entry chunk stays inside its budget.
// Raised to 526 in 7.32 (Tools hub): the shared tool catalogue chunk
// (lib/tool-cards.tsx, ~2.3 KB gzip) gives fourteen more screens a card and
// the hub its tiles; the entry chunk is unchanged.
// Raised to 530 in 7.32.1 (office launchers out of App.tsx): the launcher is
// now a lazy screen, so useOfficeSession, save-destination, share and the
// recent table left the entry chunk (61.7 -> 58.1 KB) for small shared
// chunks; their per-chunk gzip overhead adds ~3.9 KB to the total.
// Raised to 532 in the 7.35 editor split (3.3a): Writer's Find & replace and
// four side panes moved into office/writer/panels; the props they now take
// keep their names under minification (~0.6 KB gzip in the Writer chunk).
// Raised to 533 in 3.5 (the command palette and global search load on first
// open): the entry chunk drops 58.7 -> 57.6 KB, the new palette chunk (1.8 KB)
// and its search icon add ~1 KB of per-chunk overhead to the total.
// Raised to 534 in 4.1a (Calc chart properties): editing a chart's title, kind,
// legend and ranges adds ~0.8 KB gzip to the CalcEditor chunk (50.7 / 52 KB).
// Raised to 535 in 4.1b (move and resize Calc charts): the drag layer and the
// measured head and legend add ~0.8 KB gzip to the CalcEditor chunk (51.5 / 52 KB).
// Raised to 536 in 4.1c (stacked Calc charts, value labels, axis titles): the
// cartesian plot and the three new chart properties add ~0.6 KB gzip; the
// CalcEditor chunk is 52,155 bytes (50.9 / 52 KB; the two notes above counted
// thousands of bytes, not KB).
// Raised to 537 in 4.2b (Excel dynamic arrays on XLSX save): the save path
// loads calc/spill-export lazily, which moves the Calc cell evaluator into its
// own shared chunk (~1 KB of chunk overhead; the code itself adds 0.5 KB).
// Raised to 538 in 4.5b (remembered AI data notice): the notice component and
// the provider/host scope helper add ~0.5 KB gzip to the AI screen chunk.
// Raised to 539 in 7.45 (unified useJobs eviction + WriterRibbon split):
// extracting WriterRibbon/WriterRibbonTabs out of WriterEditor (-531 lines)
// keeps ribbon state/action prop names under minification (~0.4 KB gzip in
// the WriterEditor chunk at 32.1 / 35 KB), plus bounded progressById eviction
// (~0.3 KB gzip); entry stays 58.0 / 62 KB and total measures 538.3 KB.
// Raised to 548 in 8.0.0 (Phase F): FormBuilderPanel, AiMatrixPanel, Watched
// Folder live status/log, and Reader 3D/BIM controls add ~5.9 KB gzip across
// lazy chunks (total measured at 544.2 KB); entry and per-route caps hold.
// Raised to 551 in 8.1.0: the reader's "ask this document" AI panel (its own
// lazy chunk, loaded on first use) and the side-panel/focus-mode wiring add
// about 1.5 KB gzip; the entry and the Reader route cap hold.
// Raised to 562 in 8.2.0: the radical hybrid UI (lazy Windows WorkbenchShell +
// Split View + live tabs, lazy Android Bottom-First MobileShell + pull-up sheet
// + visual tab grid, and Bento Studio Home) adds ~7.2 KB gzip across lazy
// chunks (total measured at 558.2 KB); entry stays at 60.5 / 62 KB and all
// per-route caps hold.
// Raised to 567 in 8.4.0: Workbench tab pinning/reordering/context menu,
// Split View swap/50-50 reset, lazy ReaderSelectionBar floating toolbar, and
// Reader AI multi-turn report export add ~3.9 KB across lazy chunks (total
// measured at 565.0 KB; entry stays 60.2 / 62 KB and Reader stays 11.7 / 12 KB
// via dynamic e-Devlet verification import).
// Raised to 570 in 8.5.0: Writer Native Chart UI (`WriterChartBlock`, `WriterChartModal`),
// shared `ChartPlots` (`ScatterPlot`, doughnut `holePct`), and `ChartDialog` (`holeSize`,
// `scatterStyle`) add ~3.0 KB gzip across lazy/shared chunks (`568.0 / 570 KB`); `entry`
// `entry` stays at 60.0 / 62 KB and all per-route caps hold.
// Raised to 578 in Phase G2: Calc Pivot v2 + Excel 365 regex functions (`regex.ts`),
// lazy `PivotDialog` and `ConditionalDialog` (`CalcEditor` 51.7 / 52 KB), and Impress
// smart snap + lazy `ImpressFindBar` measure 576.2 KB gzip total (`entry` 60.0 / 62 KB);
// all per-route caps hold.
// Raised to 583 in 8.8.0 (Phase G3): PDF Reader on-page search highlights (`ReaderTextLayer` +
// `reader-search.ts`), match-case / prev-next / theme / rotation controls (`ReaderViewControls`),
// and lazy `ReaderSidePanel` add ~3.5 KB across lazy chunks (total measured 581.4 KB gzip;
// `entry` stays under 62 KB and `Reader` stays under 12 KB).
// Raised to 594 in 8.9.0: lazy `ReaderPage`, `SymbolPickerPopover`,
// `WriterStatsPopover`, `ReaderViewControls` + Quick Highlight + spread view,
// Calc `LAMBDA` family, Impress hyperlinks/notes export, and Workbench tab
// reordering + split presets add ~10.3 KB across lazy chunks (total measured
// 591.7 KB gzip; `entry` 60.4 / 62 KB, and all route caps hold).
// Raised to 605 in 9.0.0: lazy `VaultAskPanel`, `ReaderAnnotationsTab`,
// `TrustStoreDrawer`, grouped `CalcDialogsBundle` (Goal Seek + Sparkline
// dialogs), Impress handout PDF controls, and Android tablet navigation rail
// add ~11.1 KB across lazy chunks (total measured 602.8 KB gzip; `entry`
// 61.96 / 62 KB, `CalcEditor` 49.24 / 52 KB, `Reader` 11.93 / 12 KB, and all
// route caps hold).
// Raised to 607 in 9.1.0: wiring `slide-export.ts` (+1.1 KB gzip, previously
// tree-shaken in 9.0.0) into `ImpressEditor` and UYAP `.udf` acceptance brings
// total JS to 605.3 / 607 KB gzip while `Reader` shrank from 11.93 KB to
// 10.21 / 12 KB gzip and `entry` stays 60.5 / 62 KB.
// Raised to 613 in 9.2.0: lazy `ReaderAttachmentsTab` (1.1 KB), lazy
// `PdfAttachmentsPanel` (1.7 KB), `VaultAskPanel` multi-turn/collections
// controls, hybrid PDF/A-3b invoice UI, and Scanner Magic Color / OCR controls
// bring total JS to 610.4 / 613 KB gzip; every per-route cap holds (`entry`
// 60.6 / 62 KB, `Reader` 10.3 / 12 KB, `PdfStudio` 11.0 / 12 KB, `Invoices`
// 8.1 / 10 KB).
// Raised to 630 in 10.0.0 (Paket C): lazy `ReaderFormBar` (1.7 KB),
// `ReaderFormOverlay` (1.4 KB), `WriterEquationBlock` (2.4 KB),
// `ThemePaletteDialog` (1.1 KB), `CalcDialogsBundle` What-If dialog,
// `group-eval.ts` (`GROUPBY`/`PIVOTBY`/`PERCENTOF`/`TRIMRANGE`), trendlines,
// Pivot Slicer, `ImpressArrangeBar`, Presenter View 2.0, `MailMerge` preview,
// `stylus-ink.ts`, and `TabletMasterDetail` bring total JS to 627.0 / 630 KB
// gzip; every per-route cap holds (`entry` 60.8 / 62 KB, `Reader` 10.8 / 12 KB,
// `CalcEditor` 49.7 / 52 KB, `WriterEditor` 32.4 / 35 KB, `ImpressEditor`
// 27.2 / 30 KB, `calc-functions` 26.1 / 27 KB, `Invoices` 8.4 / 10 KB).
// Raised to 633 in 10.1.0 (Paket A): lazy `SignaturesPanel` UYAP `.udf` signing,
// Smart PDF Split 2.0 (max MB presets & bookmark split), Recipes 2.0 (presets &
// JSON import/export), and PDF Compare Redline PDF/Markdown export bring total
// JS to 630.2 / 633 KB gzip while every per-route cap holds (and `PdfStudio`
// shrank further thanks to lazy-loading `SignaturesPanel`).
// Raised to 640 in 10.2.0 (Paket B): lazy `privacy-lock-overlay` (1.3 KB),
// lazy `privacy-lock-card` (1.4 KB), lazy `WriterQrDialog`, PDF QR watermark,
// and LAN pairing QR UI bring total JS to 637.3 / 640 KB gzip while every
// per-route cap holds unchanged.
// Raised to 660 in 11.0.0 (Paket C): lazy `CalcSheetOverlays` (8.6 kB) +
// `pivot-chart` (bringing `CalcEditor` down to 44.2 / 52 KB), lazy
// `SolverDialog`, `calc-functions` (+8 functions: 26.7 / 27 KB), lazy
// `SlideSorterView` (1.8 kB) + HTML5 deck export, lazy `WriterCitationDialog`
// (2.0 kB), lazy `workbench-workspaces-popover` (1.8 kB), lazy
// `shortcuts-editor-card`, and AI Packs 2.0 (`custom-ai-pack-dialog` + 2 new
// packs) bring total JS to 657.7 / 660 KB gzip while `entry` (61.9 / 62 KB)
// and every per-route cap hold unchanged.
// Raised to 680 in 11.1.0 (Paket A): extracting `Toasts`, `prompt-stores`,
// `prompt-dialogs`, and lazy-mounting the global prompt dialogs drops `entry`
// from 62.0 to 56.6 KB gzip (ratcheting `ENTRY_BUDGET_KB` 62 -> 58) and drops
// `PdfStudio` to 9.3 / 12 KB via lazy `FormBuilderPanel`; the new lazy panels
// (`FormDesignOverlay`, `BatchVerifyPanel`, `BookletPosterPanel`), visual
// signature box / QR controls, KEP PDF export, accessibility fixer, and extra
// chunk-header overhead bring total JS to 676.5 / 680 KB gzip while every
// per-route cap holds unchanged.
// Raised to 694 in 11.2.0 (Paket B): lazy `WriterOutlinePane` (2.0 KB, keeping
// `WriterEditor` at 34.6 / 35 KB), lazy `SlideMasterEditor` (2.8 KB), lazy
// `SmartDiagramDialog` (2.7 KB), `ConsolidateDialog`, `NameManagerDialog`
// LAMBDA tester, `solver-report.ts`, `calc-functions` (+16 functions: 28.3 / 30 KB),
// HTML5 Deck 2.0, and MailMerge ZIP/AES-256 controls bring total JS to
// 690.7 / 694 KB gzip while `entry` (55.4 / 58 KB), `CalcEditor` (45.7 / 52 KB),
// `WriterEditor` (34.6 / 35 KB), and `ImpressEditor` (27.6 / 30 KB) all hold.
// Raised to 706 in 12.0.0 (Paket C): Presenter Remote dialog, unified TTS,
// Plugin Studio 3.0 API v3 runtime + lazy playground, and lazy-loaded Writer
// Spell/Regulation/CrossReference panels bring total JS to 702.7 / 706 KB gzip
// while every per-route cap holds (`entry` 55.4 / 58, `WriterEditor` 34.3 / 35,
// `ImpressEditor` 28.4 / 30, `CalcEditor` 45.7 / 52, `Reader` 11.0 / 12).
// Raised to 712 in 12.1.0 (Paket A): lazy `PdfFormBatchPanel`, lazy
// `ReaderSignatureBanner`, lazy `ReaderThumbnailsTab`, and Merge TOC/bookmark
// controls bring total JS to 707.8 / 712 KB gzip while every per-route cap
// holds unchanged (`entry` 55.4 / 58, `Reader` 11.1 / 12, `WriterEditor`
// 34.3 / 35, `CalcEditor` 45.7 / 52, `ImpressEditor` 28.4 / 30).
// Raised to 716 in 12.2.0 (Paket B): lazy `QueryPipelineDialog`, +17 Calc
// engineering functions (`calc-functions` 29.7 / 30 KB), and Notes/Planner 2.0
// bring total JS to 712.9 / 716 KB gzip while `WriterEditor` shrinks to
// 33.4 / 35 KB via lazy dialog splits and every per-route cap holds.
const TOTAL_BUDGET_KB = 716;

const failures = [];
if (!sizes.has(entry)) failures.push(`entry chunk ${entry} is missing from dist/assets`);
if (entryKb > ENTRY_BUDGET_KB)
  failures.push(`entry ${entry} is ${entryKb.toFixed(1)} KB gzip (budget ${ENTRY_BUDGET_KB} KB)`);
if (largestKb > CHUNK_BUDGET_KB)
  failures.push(`largest chunk ${largestName} is ${largestKb.toFixed(1)} KB gzip (budget ${CHUNK_BUDGET_KB} KB)`);
for (const [file, bytes] of sizes) {
  const cap = ROUTE_BUDGETS[baseName(file)];
  if (cap !== undefined && bytes / 1024 > cap) {
    failures.push(`${file} is ${(bytes / 1024).toFixed(1)} KB gzip (${baseName(file)} budget ${cap} KB)`);
  }
}
if (totalKb > TOTAL_BUDGET_KB)
  failures.push(`total JS is ${totalKb.toFixed(1)} KB gzip (budget ${TOTAL_BUDGET_KB} KB)`);

if (failures.length > 0) {
  for (const failure of failures) console.error(`bundle budget: ${failure}`);
  console.error("Split the growing screen with React.lazy or shrink the dependency that got in.");
  process.exit(1);
}
console.log(
  `Bundle budget OK: entry ${entryKb.toFixed(1)} KB, largest ${largestName} ${largestKb.toFixed(1)} KB, total ${totalKb.toFixed(1)} KB gzip.`,
);
