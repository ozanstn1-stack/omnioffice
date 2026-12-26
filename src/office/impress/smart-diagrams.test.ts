import { describe, expect, it } from "vitest";
import { buildSmartDiagram, type SmartDiagramKind } from "./smart-diagrams";

const KINDS: SmartDiagramKind[] = ["process", "cycle", "hierarchy", "matrix", "pyramid", "timeline"];

describe("Impress Smart Diagrams", () => {
  it("builds grouped SlideObjects for all 6 diagram kinds using valid SlideObject schema", () => {
    for (const kind of KINDS) {
      const objects = buildSmartDiagram({
        kind,
        items: ["Alpha", "Beta", "Gamma", "Delta"],
        accent: "#0ea5e9",
        x: 60,
        y: 120,
        w: 840,
        h: 320,
      });
      expect(objects.length).toBeGreaterThanOrEqual(4);
      const groupId = objects[0]!.groupId;
      expect(groupId).toBeTruthy();
      for (const obj of objects) {
        expect(obj.groupId).toBe(groupId);
        expect(obj.w).toBeGreaterThan(0);
        expect(obj.h).toBeGreaterThan(0);
        if (obj.kind === "line") {
          expect(obj.line).toBeTruthy();
          expect(typeof obj.line!.x2).toBe("number");
          expect(typeof obj.line!.y2).toBe("number");
        } else {
          expect(obj.style).toBeTruthy();
          expect(typeof obj.style!.strokeWidthPt).toBe("number");
          expect(typeof obj.style!.cornerRadiusPt).toBe("number");
        }
      }
      const labels = objects.flatMap((o) => o.text?.paragraphs.map((p) => p.text) ?? []);
      expect(labels).toContain("Alpha");
      expect(labels).toContain("Delta");
    }
  });
});
