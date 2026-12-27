import { describe, expect, it } from "vitest";
import { parseQueryRecipe, runQueryPipeline, serializeQueryRecipe, type QueryTable } from "./query-pipeline";

const SAMPLE: QueryTable = {
  headers: ["Şehir", "Ad", "Tutar"],
  rows: [
    [" istanbul ", "ali", "100"],
    ["Ankara", "ayşe", "250"],
    ["istanbul", "ali", "100"],
    ["İzmir", "mehmet", "150"],
    ["Ankara", "fatma", "50"],
  ],
};

describe("Calc Power Query Lite pipeline", () => {
  it("cleans, deduplicates, filters, sorts, and aggregates tables", () => {
    const cleaned = runQueryPipeline(SAMPLE, [
      { id: "1", kind: "trimClean", columns: [0, 1], casing: "title" },
      { id: "2", kind: "dedupe", columns: [0, 1, 2] },
      { id: "3", kind: "groupAggregate", groupBy: 0, valueColumn: 2, agg: "sum" },
      { id: "4", kind: "sort", column: 1, direction: "desc" },
    ]);
    expect(cleaned.headers).toEqual(["Şehir", "SUM(Tutar)"]);
    expect(cleaned.rows).toEqual([
      ["Ankara", "300"],
      ["İzmir", "150"],
      ["İstanbul", "100"],
    ]);
  });

  it("splits and merges columns cleanly", () => {
    const res = runQueryPipeline({ headers: ["Full"], rows: [["Ali Veli"], ["Ayşe Kaya"]] }, [
      { id: "s1", kind: "splitColumn", column: 0, delimiter: " ", maxParts: 2 },
      { id: "m1", kind: "mergeColumns", columns: [1, 0], separator: ", ", newHeader: "Reversed" },
    ]);
    expect(res.headers).toEqual(["Full_1", "Full_2", "Reversed"]);
    expect(res.rows[0]).toEqual(["Ali", "Veli", "Veli, Ali"]);
  });

  it("round-trips valid recipes and rejects invalid JSON", () => {
    const json = serializeQueryRecipe("Temizlik", [{ id: "1", kind: "filter", column: 0, op: "nonEmpty", value: "" }]);
    expect(parseQueryRecipe(json).name).toBe("Temizlik");
    expect(() => parseQueryRecipe('{"steps":[{"kind":"bogus"}]}')).toThrow(/Invalid query step/);
  });
});
