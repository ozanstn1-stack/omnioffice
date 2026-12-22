/**
 * Excel 365 array-grouping and trimming evaluators:
 * `PERCENTOF`, `TRIMRANGE`, `GROUPBY`, and `PIVOTBY`.
 *
 * Kept outside `src/office/calc/functions/` so the manually split
 * `calc-functions` chunk stays strictly within its 27 KB gzip budget.
 */
import type { Node } from "./formula";
import { invokeLambda, isLambda, isOmitted, type EvalOps, type EvalState, type EvalValue } from "./lambda-eval";
import { ERR, FormulaError, isError, toBool, toNumber, toText, type CellMatrix, type Scalar } from "./scalars";

const isBlank = (value: Scalar): boolean => value === "" || value === null || value === undefined;

function toMatrix(value: EvalValue, ops: EvalOps): CellMatrix | FormulaError {
  if (isLambda(value)) return ERR.value();
  if (isOmitted(value)) return [[""]];
  if (Array.isArray(value)) return value;
  const scalar = ops.asScalar(value);
  return isError(scalar) ? scalar : [[scalar]];
}

function numericList(values: readonly Scalar[]): number[] {
  const nums: number[] = [];
  for (const v of values) {
    if (typeof v === "number" && Number.isFinite(v)) nums.push(v);
    else if (typeof v === "string" && v.trim() !== "") {
      const parsed = Number(v);
      if (Number.isFinite(parsed)) nums.push(parsed);
    }
  }
  return nums;
}

function builtinAggregate(name: string, values: readonly Scalar[], allValues: readonly Scalar[]): Scalar {
  const upper = name.toUpperCase();
  const nums = numericList(values);
  switch (upper) {
    case "SUM":
      return nums.reduce((acc, n) => acc + n, 0);
    case "AVERAGE":
      return nums.length === 0 ? ERR.div() : nums.reduce((acc, n) => acc + n, 0) / nums.length;
    case "COUNT":
      return nums.length;
    case "COUNTA":
      return values.filter((v) => !isBlank(v)).length;
    case "MIN":
      return nums.length === 0 ? 0 : Math.min(...nums);
    case "MAX":
      return nums.length === 0 ? 0 : Math.max(...nums);
    case "MEDIAN": {
      if (nums.length === 0) return ERR.num();
      const sorted = [...nums].sort((a, b) => a - b);
      const mid = Math.floor(sorted.length / 2);
      return sorted.length % 2 === 1 ? sorted[mid]! : (sorted[mid - 1]! + sorted[mid]!) / 2;
    }
    case "PERCENTOF": {
      const total = numericList(allValues).reduce((acc, n) => acc + n, 0);
      if (total === 0) return ERR.div();
      return nums.reduce((acc, n) => acc + n, 0) / total;
    }
    default:
      return ERR.name();
  }
}

const KNOWN_AGGS = new Set(["SUM", "AVERAGE", "COUNT", "COUNTA", "MIN", "MAX", "MEDIAN", "PERCENTOF"]);

type Aggregator = (values: Scalar[], allValues: Scalar[]) => Scalar;

function resolveAggregator(node: Node, state: EvalState, ops: EvalOps): Aggregator | FormulaError {
  if (node.type === "name" && KNOWN_AGGS.has(node.name.toUpperCase()) && !state.bindings.has(node.name.toUpperCase())) {
    const fnName = node.name.toUpperCase();
    return (values, allValues) => builtinAggregate(fnName, values, allValues);
  }
  const evaluated = ops.evaluateNode(node, state);
  if (isLambda(evaluated)) {
    return (values) => {
      const colVec: CellMatrix = values.map((v) => [v]);
      const out = invokeLambda(evaluated, [colVec.length ? colVec : [[""]]], state, ops);
      return Array.isArray(out) ? ops.asScalar(out[0]?.[0] ?? "") : ops.asScalar(out);
    };
  }
  if (typeof evaluated === "string" && KNOWN_AGGS.has(evaluated.trim().toUpperCase())) {
    const fnName = evaluated.trim().toUpperCase();
    return (values, allValues) => builtinAggregate(fnName, values, allValues);
  }
  return ERR.value();
}

function optionalInt(node: Node | undefined, fallback: number, state: EvalState, ops: EvalOps): number | FormulaError {
  if (!node || node.type === "omitted") return fallback;
  const raw = ops.evaluateNode(node, state);
  if (isOmitted(raw)) return fallback;
  const num = toNumber(ops.asScalar(raw));
  return isError(num) ? num : Math.trunc(num);
}

/** `PERCENTOF(data_subset, data_all)` -> sum(subset) / sum(all). */
export function evaluatePercentOf(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length !== 2) return ERR.value();
  const sub = toMatrix(ops.evaluateNode(node.args[0]!, state), ops);
  const all = toMatrix(ops.evaluateNode(node.args[1]!, state), ops);
  if (isError(sub)) return sub;
  if (isError(all)) return all;
  const total = numericList(all.flat()).reduce((acc, n) => acc + n, 0);
  if (total === 0) return ERR.div();
  return numericList(sub.flat()).reduce((acc, n) => acc + n, 0) / total;
}

/** `TRIMRANGE(range, [trim_rows=3], [trim_cols=3])` (0=none, 1=leading, 2=trailing, 3=both). */
export function evaluateTrimRange(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length < 1 || node.args.length > 3) return ERR.value();
  const matrix = toMatrix(ops.evaluateNode(node.args[0]!, state), ops);
  if (isError(matrix)) return matrix;
  const trimRows = optionalInt(node.args[1], 3, state, ops);
  const trimCols = optionalInt(node.args[2], 3, state, ops);
  if (isError(trimRows)) return trimRows;
  if (isError(trimCols)) return trimCols;
  if (trimRows < 0 || trimRows > 3 || trimCols < 0 || trimCols > 3) return ERR.value();

  let rStart = 0;
  let rEnd = matrix.length - 1;
  const rowEmpty = (r: number) => (matrix[r] ?? []).every(isBlank);
  if (trimRows === 1 || trimRows === 3) {
    while (rStart <= rEnd && rowEmpty(rStart)) rStart += 1;
  }
  if (trimRows === 2 || trimRows === 3) {
    while (rEnd >= rStart && rowEmpty(rEnd)) rEnd -= 1;
  }
  if (rStart > rEnd) return [[""]];

  const width = matrix.reduce((max, row) => Math.max(max, row.length), 0);
  let cStart = 0;
  let cEnd = width - 1;
  const colEmpty = (c: number) => {
    for (let r = rStart; r <= rEnd; r += 1) {
      if (!isBlank(matrix[r]?.[c] ?? "")) return false;
    }
    return true;
  };
  if (trimCols === 1 || trimCols === 3) {
    while (cStart <= cEnd && colEmpty(cStart)) cStart += 1;
  }
  if (trimCols === 2 || trimCols === 3) {
    while (cEnd >= cStart && colEmpty(cEnd)) cEnd -= 1;
  }
  if (cStart > cEnd) return [[""]];

  const out: CellMatrix = [];
  for (let r = rStart; r <= rEnd; r += 1) {
    out.push((matrix[r] ?? []).slice(cStart, cEnd + 1));
  }
  return out;
}

function compareScalar(a: Scalar, b: Scalar): number {
  if (typeof a === "number" && typeof b === "number") return a - b;
  return toText(a).localeCompare(toText(b), undefined, { numeric: true, sensitivity: "base" });
}

function keyTuple(row: readonly Scalar[]): string {
  return JSON.stringify(row.map((cell) => (isBlank(cell) ? "" : cell)));
}

function buildFilterMask(
  node: Node | undefined,
  rowCount: number,
  state: EvalState,
  ops: EvalOps,
): boolean[] | FormulaError | null {
  if (!node || node.type === "omitted") return null;
  const raw = ops.evaluateNode(node, state);
  if (isOmitted(raw)) return null;
  const mat = toMatrix(raw, ops);
  if (isError(mat)) return mat;
  if (mat.length !== rowCount) return ERR.value();
  return mat.map((r) => Boolean(toBool(r[0] ?? false)));
}

/** `GROUPBY(row_fields, values, function, [field_headers], [total_depth], [sort_order], [filter_array])`. */
export function evaluateGroupBy(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length < 3 || node.args.length > 7) return ERR.value();
  const rowMat = toMatrix(ops.evaluateNode(node.args[0]!, state), ops);
  const valMat = toMatrix(ops.evaluateNode(node.args[1]!, state), ops);
  if (isError(rowMat)) return rowMat;
  if (isError(valMat)) return valMat;
  if (rowMat.length === 0 || rowMat.length !== valMat.length) return ERR.value();

  const agg = resolveAggregator(node.args[2]!, state, ops);
  if (isError(agg)) return agg;

  const fieldHeaders = optionalInt(node.args[3], 0, state, ops);
  const totalDepth = optionalInt(node.args[4], 1, state, ops);
  const sortOrder = optionalInt(node.args[5], 1, state, ops);
  if (isError(fieldHeaders)) return fieldHeaders;
  if (isError(totalDepth)) return totalDepth;
  if (isError(sortOrder)) return sortOrder;

  const hasHeaders = fieldHeaders === 1 || fieldHeaders === 3;
  const showHeaders = fieldHeaders === 2 || fieldHeaders === 3;
  const startRow = hasHeaders ? 1 : 0;
  const rowCols = rowMat[0]?.length ?? 0;
  const valCols = valMat[0]?.length ?? 0;
  if (rowCols === 0 || valCols === 0) return ERR.value();

  const mask = buildFilterMask(node.args[6], rowMat.length, state, ops);
  if (isError(mask)) return mask;

  const groups = new Map<string, { keys: Scalar[]; cols: Scalar[][] }>();
  const allByCol: Scalar[][] = Array.from({ length: valCols }, () => []);
  for (let r = startRow; r < rowMat.length; r += 1) {
    if (mask && !mask[r]) continue;
    const keys = (rowMat[r] ?? []).slice(0, rowCols);
    const sig = keyTuple(keys);
    let entry = groups.get(sig);
    if (!entry) {
      entry = { keys, cols: Array.from({ length: valCols }, () => []) };
      groups.set(sig, entry);
    }
    for (let c = 0; c < valCols; c += 1) {
      const cell = valMat[r]?.[c] ?? "";
      entry.cols[c]!.push(cell);
      allByCol[c]!.push(cell);
    }
  }

  const rows: CellMatrix = [];
  for (const entry of groups.values()) {
    const computed = entry.cols.map((col, c) => agg(col, allByCol[c]!));
    rows.push([...entry.keys, ...computed]);
  }
  const sortIdx = Math.min(Math.max(Math.abs(sortOrder) - 1, 0), rowCols + valCols - 1);
  if (sortOrder !== 0) {
    const dir = sortOrder > 0 ? 1 : -1;
    rows.sort((a, b) => compareScalar(a[sortIdx] ?? "", b[sortIdx] ?? "") * dir);
  }

  const out: CellMatrix = [];
  if (showHeaders && hasHeaders) {
    out.push([...(rowMat[0] ?? []).slice(0, rowCols), ...(valMat[0] ?? []).slice(0, valCols)]);
  }
  const totalRow: Scalar[] | null =
    totalDepth !== 0
      ? [
          "Total",
          ...Array.from({ length: Math.max(0, rowCols - 1) }, () => ""),
          ...allByCol.map((col) => agg(col, col)),
        ]
      : null;
  if (totalDepth < 0 && totalRow) out.push(totalRow);
  out.push(...rows);
  if (totalDepth > 0 && totalRow) out.push(totalRow);
  return out.length ? out : [[""]];
}

/** `PIVOTBY(row_fields, col_fields, values, function, [field_headers], [row_total_depth], [row_sort_order], [col_total_depth], [col_sort_order], [filter_array])`. */
export function evaluatePivotBy(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length < 4 || node.args.length > 10) return ERR.value();
  const rowMat = toMatrix(ops.evaluateNode(node.args[0]!, state), ops);
  const colMat = toMatrix(ops.evaluateNode(node.args[1]!, state), ops);
  const valMat = toMatrix(ops.evaluateNode(node.args[2]!, state), ops);
  if (isError(rowMat)) return rowMat;
  if (isError(colMat)) return colMat;
  if (isError(valMat)) return valMat;
  if (rowMat.length === 0 || rowMat.length !== colMat.length || rowMat.length !== valMat.length) return ERR.value();

  const agg = resolveAggregator(node.args[3]!, state, ops);
  if (isError(agg)) return agg;

  const fieldHeaders = optionalInt(node.args[4], 0, state, ops);
  const rowTotalDepth = optionalInt(node.args[5], 1, state, ops);
  const rowSortOrder = optionalInt(node.args[6], 1, state, ops);
  const colTotalDepth = optionalInt(node.args[7], 1, state, ops);
  const colSortOrder = optionalInt(node.args[8], 1, state, ops);
  for (const v of [fieldHeaders, rowTotalDepth, rowSortOrder, colTotalDepth, colSortOrder]) {
    if (isError(v)) return v;
  }

  const hasHeaders = fieldHeaders === 1 || fieldHeaders === 3;
  const startRow = hasHeaders ? 1 : 0;
  const mask = buildFilterMask(node.args[9], rowMat.length, state, ops);
  if (isError(mask)) return mask;

  const rowKeyMap = new Map<string, Scalar>();
  const colKeyMap = new Map<string, Scalar>();
  const buckets = new Map<string, Scalar[]>();
  const byRow = new Map<string, Scalar[]>();
  const byCol = new Map<string, Scalar[]>();
  const allVals: Scalar[] = [];

  for (let r = startRow; r < rowMat.length; r += 1) {
    if (mask && !mask[r]) continue;
    const rKey = rowMat[r]?.[0] ?? "";
    const cKey = colMat[r]?.[0] ?? "";
    const v = valMat[r]?.[0] ?? "";
    const rSig = toText(rKey);
    const cSig = toText(cKey);
    rowKeyMap.set(rSig, rKey);
    colKeyMap.set(cSig, cKey);
    const cellSig = `${rSig}\0${cSig}`;
    const bucket = buckets.get(cellSig) ?? [];
    bucket.push(v);
    buckets.set(cellSig, bucket);
    const rList = byRow.get(rSig) ?? [];
    rList.push(v);
    byRow.set(rSig, rList);
    const cList = byCol.get(cSig) ?? [];
    cList.push(v);
    byCol.set(cSig, cList);
    allVals.push(v);
  }

  const rowEntries = [...rowKeyMap.entries()];
  const colEntries = [...colKeyMap.entries()];
  if ((rowSortOrder as number) !== 0) {
    const dir = (rowSortOrder as number) > 0 ? 1 : -1;
    rowEntries.sort((a, b) => compareScalar(a[1], b[1]) * dir);
  }
  if ((colSortOrder as number) !== 0) {
    const dir = (colSortOrder as number) > 0 ? 1 : -1;
    colEntries.sort((a, b) => compareScalar(a[1], b[1]) * dir);
  }

  const header: Scalar[] = [hasHeaders ? (rowMat[0]?.[0] ?? "") : "", ...colEntries.map(([, label]) => label)];
  if ((colTotalDepth as number) !== 0) header.push("Total");
  const out: CellMatrix = [header];

  for (const [rSig, rLabel] of rowEntries) {
    const line: Scalar[] = [rLabel];
    for (const [cSig] of colEntries) {
      const vals = buckets.get(`${rSig}\0${cSig}`) ?? [];
      line.push(vals.length ? agg(vals, allVals) : "");
    }
    if ((colTotalDepth as number) !== 0) {
      line.push(agg(byRow.get(rSig) ?? [], allVals));
    }
    out.push(line);
  }
  if ((rowTotalDepth as number) !== 0) {
    const totals: Scalar[] = ["Total"];
    for (const [cSig] of colEntries) totals.push(agg(byCol.get(cSig) ?? [], allVals));
    if ((colTotalDepth as number) !== 0) totals.push(agg(allVals, allVals));
    out.push(totals);
  }
  return out;
}
