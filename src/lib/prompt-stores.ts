/** Lightweight Zustand prompt stores kept separate from dialog UI so GlobalOverlays can lazy-load dialogs. */
import { create } from "zustand";
import type { CompatibilityReport } from "../components/compatibility";

export type DataLossChoice = "continue" | "cancel" | "oswk";

interface DataLossPromptState {
  request: { target: string; report: CompatibilityReport; resolve: (choice: DataLossChoice) => void } | null;
  ask: (target: string, report: CompatibilityReport) => Promise<DataLossChoice>;
  answer: (choice: DataLossChoice) => void;
}

export const useDataLossPrompt = create<DataLossPromptState>((set, get) => ({
  request: null,
  ask: (target, report) =>
    new Promise<DataLossChoice>((resolve) => {
      const previous = get().request;
      if (previous) previous.resolve("cancel");
      set({ request: { target, report, resolve } });
    }),
  answer: (choice) => {
    const current = get().request;
    if (current) {
      current.resolve(choice);
      set({ request: null });
    }
  },
}));

export type ConflictChoice = "reload" | "saveAs" | "cancel";

export interface ConflictDetails {
  /** File name shown to the user. */
  name: string;
  /** SHA-256 (short) of the file when it was opened/saved. */
  openedHash: string;
  /** SHA-256 (short) of the file now on disk. */
  currentHash: string;
  /** true when the file was deleted outside the app. */
  missing: boolean;
}

interface FileConflictPromptState {
  request: { details: ConflictDetails; resolve: (choice: ConflictChoice) => void } | null;
  ask: (details: ConflictDetails) => Promise<ConflictChoice>;
  answer: (choice: ConflictChoice) => void;
}

export const useFileConflictPrompt = create<FileConflictPromptState>((set, get) => ({
  request: null,
  ask: (details) =>
    new Promise<ConflictChoice>((resolve) => {
      const previous = get().request;
      if (previous) previous.resolve("cancel");
      set({ request: { details, resolve } });
    }),
  answer: (choice) => {
    const current = get().request;
    if (current) {
      current.resolve(choice);
      set({ request: null });
    }
  },
}));
