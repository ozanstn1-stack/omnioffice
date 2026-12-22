/**
 * Catalogue metadata for the Excel 365 higher-order `LAMBDA` family.
 *
 * Evaluation is handled lazily inside `../lambda-eval.ts` (invoked by
 * `../formula.ts`) because these functions take unevaluated expressions,
 * lexical closures, or callable arguments. These stubs keep autocomplete,
 * signatures, and `functionCount()` (281 -> 289) accurate.
 */
import { registerFunction } from "../registry";
import { ERR } from "../scalars";

const SPECIAL_META = { category: "Lambda" };

registerFunction("LAMBDA", () => ERR.calc(), 1, 254, true, {
  ...SPECIAL_META,
  signature: "LAMBDA([param1, ...], calculation)",
});
registerFunction("ISOMITTED", () => false, 1, 1, true, {
  ...SPECIAL_META,
  signature: "ISOMITTED(argument)",
});
registerFunction("MAP", () => ERR.value(), 2, 254, true, {
  ...SPECIAL_META,
  signature: "MAP(array1, [array2, ...], lambda)",
});
registerFunction("REDUCE", () => ERR.value(), 2, 3, true, {
  ...SPECIAL_META,
  signature: "REDUCE([initial_value], array, lambda)",
});
registerFunction("SCAN", () => ERR.value(), 2, 3, true, {
  ...SPECIAL_META,
  signature: "SCAN([initial_value], array, lambda)",
});
registerFunction("BYROW", () => ERR.value(), 2, 2, true, {
  ...SPECIAL_META,
  signature: "BYROW(array, lambda)",
});
registerFunction("BYCOL", () => ERR.value(), 2, 2, true, {
  ...SPECIAL_META,
  signature: "BYCOL(array, lambda)",
});
registerFunction("MAKEARRAY", () => ERR.value(), 3, 3, true, {
  ...SPECIAL_META,
  signature: "MAKEARRAY(rows, cols, lambda)",
});
registerFunction("PERCENTOF", () => ERR.value(), 2, 2, true, {
  ...SPECIAL_META,
  signature: "PERCENTOF(data_subset, data_all)",
});
registerFunction("TRIMRANGE", () => ERR.value(), 1, 3, true, {
  ...SPECIAL_META,
  signature: "TRIMRANGE(range, [trim_rows], [trim_cols])",
});
registerFunction("GROUPBY", () => ERR.value(), 3, 7, true, {
  ...SPECIAL_META,
  signature: "GROUPBY(row_fields, values, function, [field_headers], [total_depth], [sort_order], [filter_array])",
});
registerFunction("PIVOTBY", () => ERR.value(), 4, 10, true, {
  ...SPECIAL_META,
  signature:
    "PIVOTBY(row_fields, col_fields, values, function, [field_headers], [row_total_depth], [row_sort_order], [col_total_depth], [col_sort_order], [filter_array])",
});
