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
    expect(parseQueryRecipe('{"steps":[]}').name).toBe("Query");
    expect(() => parseQueryRecipe("{}")).toThrow(/missing steps array/);
    expect(() => parseQueryRecipe('{"steps":[{"kind":"bogus"}]}')).toThrow(/Invalid query step/);
  });

  it("covers all filter operators, casings, aggregations, and edge cases", () => {
    const table: QueryTable = {
      headers: ["Ad", "Değer"],
      rows: [
        ["  ali   veli ", "10"],
        ["Ayşe", "20,5"],
        ["", "abc"],
        ["mehmet", "5"],
      ],
    };
    expect(
      runQueryPipeline(table, [{ id: "f1", kind: "filter", column: 0, op: "eq", value: "ayşe" }]).rows,
    ).toHaveLength(1);
    expect(
      runQueryPipeline(table, [{ id: "f2", kind: "filter", column: 0, op: "neq", value: "ayşe" }]).rows,
    ).toHaveLength(3);
    expect(
      runQueryPipeline(table, [{ id: "f3", kind: "filter", column: 0, op: "contains", value: "eh" }]).rows,
    ).toHaveLength(1);
    expect(
      runQueryPipeline(table, [{ id: "f4", kind: "filter", column: 0, op: "startsWith", value: "ali" }]).rows,
    ).toHaveLength(1);
    expect(runQueryPipeline(table, [{ id: "f5", kind: "filter", column: 1, op: "gt", value: "10" }]).rows).toHaveLength(
      1,
    );
    expect(runQueryPipeline(table, [{ id: "f6", kind: "filter", column: 1, op: "lt", value: "10" }]).rows).toHaveLength(
      1,
    );
    expect(
      runQueryPipeline(table, [{ id: "f7", kind: "filter", column: 0, op: "nonEmpty", value: "" }]).rows,
    ).toHaveLength(3);

    expect(runQueryPipeline(table, [{ id: "t1", kind: "trimClean", columns: [], casing: "upper" }]).rows[0]?.[0]).toBe(
      "ALİ VELİ",
    );
    expect(runQueryPipeline(table, [{ id: "t2", kind: "trimClean", columns: [0], casing: "lower" }]).rows[1]?.[0]).toBe(
      "ayşe",
    );
    expect(runQueryPipeline(table, [{ id: "t3", kind: "trimClean", columns: [0], casing: "keep" }]).rows[0]?.[0]).toBe(
      "ali veli",
    );

    expect(runQueryPipeline(table, [{ id: "d1", kind: "dedupe", columns: [] }]).rows).toHaveLength(4);
    expect(runQueryPipeline(table, [{ id: "s1", kind: "sort", column: 0, direction: "asc" }]).rows[0]?.[0]).toBe("");
    expect(
      runQueryPipeline(table, [{ id: "m1", kind: "mergeColumns", columns: [], separator: ",", newHeader: "" }]).headers,
    ).toEqual(["Ad", "Değer"]);

    const aggInput: QueryTable = {
      headers: ["G", "V"],
      rows: [
        ["A", "2"],
        ["A", "4"],
        ["B", "x"],
      ],
    };
    expect(
      runQueryPipeline(aggInput, [{ id: "a1", kind: "groupAggregate", groupBy: 0, valueColumn: 1, agg: "count" }]).rows,
    ).toEqual([
      ["A", "2"],
      ["B", "1"],
    ]);
    expect(
      runQueryPipeline(aggInput, [{ id: "a2", kind: "groupAggregate", groupBy: 0, valueColumn: 1, agg: "avg" }]).rows,
    ).toEqual([
      ["A", "3"],
      ["B", "0"],
    ]);
    expect(
      runQueryPipeline(aggInput, [{ id: "a3", kind: "groupAggregate", groupBy: 0, valueColumn: 1, agg: "min" }]).rows,
    ).toEqual([
      ["A", "2"],
      ["B", "0"],
    ]);
    expect(
      runQueryPipeline(aggInput, [{ id: "a4", kind: "groupAggregate", groupBy: 0, valueColumn: 1, agg: "max" }]).rows,
    ).toEqual([
      ["A", "4"],
      ["B", "0"],
    ]);

    const splitRes = runQueryPipeline({ headers: ["Col"], rows: [["a-b-c"], ["x"]] }, [
      { id: "sp", kind: "splitColumn", column: 0, delimiter: "-", maxParts: 2 },
    ]);
    expect(splitRes.rows).toEqual([
      ["a", "b-c"],
      ["x", ""],
    ]);
  });
});
