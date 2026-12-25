import { afterEach, describe, expect, it } from "vitest";
import {
  commandKeybinding,
  formatKeyEventChord,
  matchKeybinding,
  registerCommand,
  setKeybindingOverrides,
  unregisterCommand,
} from "./commands";

describe("Command keybinding overrides", () => {
  afterEach(() => {
    setKeybindingOverrides({});
    unregisterCommand("test.customShortcut");
  });

  it("overrides effective keybinding and matches updated chord", () => {
    registerCommand({
      id: "test.customShortcut",
      titleKey: "app.name",
      category: "view",
      keybinding: "Ctrl+J",
      enabled: () => true,
      execute: () => undefined,
    });
    expect(commandKeybinding("test.customShortcut")).toBe("Ctrl+J");
    setKeybindingOverrides({ "test.customShortcut": "Ctrl+Alt+K" });
    expect(commandKeybinding("test.customShortcut")).toBe("Ctrl+Alt+K");
    expect(
      matchKeybinding({ key: "j", ctrlKey: true, metaKey: false, shiftKey: false, altKey: false }),
    ).toBeUndefined();
    expect(matchKeybinding({ key: "k", ctrlKey: true, metaKey: false, shiftKey: false, altKey: true })).toBe(
      "test.customShortcut",
    );
  });

  it("formats valid chords and rejects bare modifiers", () => {
    expect(
      formatKeyEventChord({ key: "Control", ctrlKey: true, metaKey: false, shiftKey: false, altKey: false }),
    ).toBeNull();
    expect(
      formatKeyEventChord({ key: "a", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false }),
    ).toBeNull();
    expect(formatKeyEventChord({ key: "k", ctrlKey: true, metaKey: false, shiftKey: true, altKey: false })).toBe(
      "Ctrl+Shift+K",
    );
    expect(formatKeyEventChord({ key: "F5", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false })).toBe(
      "F5",
    );
  });
});
