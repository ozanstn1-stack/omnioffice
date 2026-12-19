/**
 * Higher-order Excel 365 evaluator helpers: `LET`, `LAMBDA`, `ISOMITTED`,
 * `MAP`, `REDUCE`, `SCAN`, `BYROW`, `BYCOL`, and `MAKEARRAY`.
 *
 * Kept separate from `formula.ts` so the core parser/evaluator stays inside
 * its file-size budget while supporting lexical closures, optional arguments,
 * and bounded recursion.
 */
import type { FormulaContext, Node } from "./formula";
import { ERR, FormulaError, isError, toNumber, type CellMatrix, type Scalar } from "./scalars";

export const LAMBDA_TAG = Symbol.for("omnioffice.calc.lambda");
export const OMITTED_TAG = Symbol.for("omnioffice.calc.omitted");
export const MAX_LAMBDA_DEPTH = 64;
export const MAX_ARRAY_CELLS = 20_000;

export interface OmittedValue {
  readonly [OMITTED_TAG]: true;
}

export const OMITTED_SENTINEL: OmittedValue = { [OMITTED_TAG]: true };

export interface LambdaValue {
  readonly [LAMBDA_TAG]: true;
  readonly params: readonly string[];
  readonly body: Node;
  readonly closure: ReadonlyMap<string, EvalValue>;
  readonly selfName?: string;
}

export type EvalValue = Scalar | CellMatrix | LambdaValue | OmittedValue;

export interface EvalState {
  context: FormulaContext;
  /** Lexical bindings from `LET` and `LAMBDA`. */
  bindings: Map<string, EvalValue>;
  /** Defined names currently resolving (cycle detection). */
  resolving: Set<string>;
  /** Current lambda recursion depth. */
  depth: number;
}

export interface EvalOps {
  evaluateNode: (node: Node, state: EvalState) => EvalValue;
  asScalar: (value: EvalValue) => Scalar;
}

export function isLambda(value: unknown): value is LambdaValue {
  return typeof value === "object" && value !== null && LAMBDA_TAG in value;
}

export function isOmitted(value: unknown): value is OmittedValue {
  return typeof value === "object" && value !== null && OMITTED_TAG in value;
}

/** Strips internal-only values (`LambdaValue`, `OMITTED_SENTINEL`) at public API boundaries. */
export function unwrapPublicValue(value: EvalValue): Scalar | CellMatrix {
  if (isLambda(value)) return ERR.calc();
  if (isOmitted(value)) return "";
  return value;
}

/** Converts an evaluated matrix/scalar into a 2D `CellMatrix`, turning omitted into `""`. */
function toMatrix(value: EvalValue, ops: EvalOps): CellMatrix | FormulaError {
  if (isLambda(value)) return ERR.value();
  if (isOmitted(value)) return [[""]];
  if (Array.isArray(value)) return value;
  const scalar = ops.asScalar(value);
  return isError(scalar) ? scalar : [[scalar]];
}

/** Evaluates `LET(name1, value1, ..., result)` with lazy lexical scoping. */
export function evaluateLet(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  const args = node.args;
  if (args.length < 3 || args.length % 2 === 0) return ERR.value();
  const bindings = new Map(state.bindings);
  for (let index = 0; index + 2 < args.length; index += 2) {
    const nameNode = args[index];
    if (nameNode.type !== "name") return ERR.name();
    const key = nameNode.name.toUpperCase();
    const value = ops.evaluateNode(args[index + 1], { ...state, bindings });
    // Attach the bound name so recursive lambdas (e.g. `LET(f, LAMBDA(n, ...f(n-1)), f(5))`) resolve themselves.
    bindings.set(key, isLambda(value) && !value.selfName ? { ...value, selfName: key } : value);
  }
  return ops.evaluateNode(args[args.length - 1], { ...state, bindings });
}

/** Evaluates `LAMBDA(param1, ..., body)` into a closure value. */
export function evaluateLambda(node: Extract<Node, { type: "call" }>, state: EvalState): EvalValue {
  const args = node.args;
  if (args.length < 1) return ERR.value();
  const params: string[] = [];
  const seen = new Set<string>();
  for (let index = 0; index < args.length - 1; index += 1) {
    const paramNode = args[index];
    if (paramNode.type !== "name") return ERR.value();
    const key = paramNode.name.toUpperCase();
    if (seen.has(key)) return ERR.value();
    seen.add(key);
    params.push(key);
  }
  return {
    [LAMBDA_TAG]: true,
    params,
    body: args[args.length - 1]!,
    closure: new Map(state.bindings),
  };
}

/** Invokes a `LambdaValue` with evaluated arguments, enforcing recursion limits. */
export function invokeLambda(
  lambda: LambdaValue,
  argValues: readonly EvalValue[],
  state: EvalState,
  ops: EvalOps,
): EvalValue {
  if (argValues.length > lambda.params.length) return ERR.value();
  if (state.depth >= MAX_LAMBDA_DEPTH) return ERR.num();
  const bindings = new Map(lambda.closure);
  if (lambda.selfName) {
    bindings.set(lambda.selfName, lambda);
  }
  for (let index = 0; index < lambda.params.length; index += 1) {
    const provided = index < argValues.length ? argValues[index]! : OMITTED_SENTINEL;
    bindings.set(lambda.params[index]!, provided);
  }
  return ops.evaluateNode(lambda.body, {
    context: state.context,
    bindings,
    resolving: state.resolving,
    depth: state.depth + 1,
  });
}

/** Evaluates `ISOMITTED(argument)` inside a lambda body. */
export function evaluateIsOmitted(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): Scalar {
  if (node.args.length !== 1) return ERR.value();
  const arg = node.args[0]!;
  if (arg.type === "omitted") return true;
  if (arg.type === "name") {
    const bound = state.bindings.get(arg.name.toUpperCase());
    if (bound !== undefined) return isOmitted(bound);
  }
  return isOmitted(ops.evaluateNode(arg, state));
}

function asLambdaOrError(value: EvalValue): LambdaValue | FormulaError {
  if (isLambda(value)) return value;
  if (isError(value)) return value;
  return ERR.calc();
}

function scalarResult(value: EvalValue, ops: EvalOps): Scalar {
  if (isLambda(value)) return ERR.calc();
  if (isOmitted(value)) return "";
  if (Array.isArray(value)) return value.length === 1 && value[0]?.length === 1 ? value[0][0]! : ERR.calc();
  return ops.asScalar(value);
}

/** `MAP(array1, [array2, ...], lambda)` */
export function evaluateMap(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length < 2) return ERR.value();
  const lambdaVal = asLambdaOrError(ops.evaluateNode(node.args[node.args.length - 1]!, state));
  if (isError(lambdaVal)) return lambdaVal;
  const matrices: CellMatrix[] = [];
  for (let i = 0; i < node.args.length - 1; i += 1) {
    const m = toMatrix(ops.evaluateNode(node.args[i]!, state), ops);
    if (isError(m)) return m;
    matrices.push(m);
  }
  const rows = Math.max(...matrices.map((m) => m.length));
  const cols = Math.max(1, ...matrices.flatMap((m) => m.map((r) => r.length)));
  if (rows * cols > MAX_ARRAY_CELLS) return ERR.num();
  const out: CellMatrix = [];
  for (let r = 0; r < rows; r += 1) {
    const line: Scalar[] = [];
    for (let c = 0; c < cols; c += 1) {
      const callArgs = matrices.map((m) => {
        const single = m.length === 1 && (m[0]?.length ?? 0) <= 1;
        return single ? (m[0]?.[0] ?? "") : (m[r]?.[c] ?? ERR.na());
      });
      line.push(scalarResult(invokeLambda(lambdaVal, callArgs, state, ops), ops));
    }
    out.push(line);
  }
  return out;
}

/** `REDUCE([initial_value], array, lambda)` */
export function evaluateReduce(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length !== 2 && node.args.length !== 3) return ERR.value();
  const hasInit = node.args.length === 3 && node.args[0]!.type !== "omitted";
  const lambdaVal = asLambdaOrError(ops.evaluateNode(node.args[node.args.length - 1]!, state));
  if (isError(lambdaVal)) return lambdaVal;
  const matrix = toMatrix(ops.evaluateNode(node.args[node.args.length === 3 ? 1 : 0]!, state), ops);
  if (isError(matrix)) return matrix;
  const items = matrix.flat();
  if (items.length === 0) return hasInit ? ops.evaluateNode(node.args[0]!, state) : ERR.calc();
  let acc: EvalValue = hasInit ? ops.evaluateNode(node.args[0]!, state) : items[0]!;
  for (let i = hasInit ? 0 : 1; i < items.length; i += 1) {
    acc = invokeLambda(lambdaVal, [acc, items[i]!], state, ops);
  }
  return isLambda(acc) ? ERR.calc() : acc;
}

/** `SCAN([initial_value], array, lambda)` */
export function evaluateScan(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length !== 2 && node.args.length !== 3) return ERR.value();
  const hasInit = node.args.length === 3 && node.args[0]!.type !== "omitted";
  const lambdaVal = asLambdaOrError(ops.evaluateNode(node.args[node.args.length - 1]!, state));
  if (isError(lambdaVal)) return lambdaVal;
  const matrix = toMatrix(ops.evaluateNode(node.args[node.args.length === 3 ? 1 : 0]!, state), ops);
  if (isError(matrix)) return matrix;
  let acc: EvalValue = hasInit ? ops.evaluateNode(node.args[0]!, state) : "";
  let first = true;
  const out: CellMatrix = [];
  for (const row of matrix) {
    const line: Scalar[] = [];
    for (const item of row) {
      if (!hasInit && first) {
        acc = item;
        first = false;
      } else {
        acc = invokeLambda(lambdaVal, [acc, item], state, ops);
        first = false;
      }
      line.push(scalarResult(acc, ops));
    }
    out.push(line);
  }
  return out;
}

/** `BYROW(array, lambda)` */
export function evaluateByRow(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length !== 2) return ERR.value();
  const matrix = toMatrix(ops.evaluateNode(node.args[0]!, state), ops);
  if (isError(matrix)) return matrix;
  const lambdaVal = asLambdaOrError(ops.evaluateNode(node.args[1]!, state));
  if (isError(lambdaVal)) return lambdaVal;
  return matrix.map((row) => [scalarResult(invokeLambda(lambdaVal, [[row]], state, ops), ops)]);
}

/** `BYCOL(array, lambda)` */
export function evaluateByCol(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length !== 2) return ERR.value();
  const matrix = toMatrix(ops.evaluateNode(node.args[0]!, state), ops);
  if (isError(matrix)) return matrix;
  const lambdaVal = asLambdaOrError(ops.evaluateNode(node.args[1]!, state));
  if (isError(lambdaVal)) return lambdaVal;
  const colCount = Math.max(0, ...matrix.map((row) => row.length));
  const line: Scalar[] = [];
  for (let c = 0; c < colCount; c += 1) {
    const colVec: CellMatrix = matrix.map((row) => [row[c] ?? ""]);
    line.push(scalarResult(invokeLambda(lambdaVal, [colVec], state, ops), ops));
  }
  return [line];
}

/** `MAKEARRAY(rows, cols, lambda)` */
export function evaluateMakeArray(node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps): EvalValue {
  if (node.args.length !== 3) return ERR.value();
  const rawRows = toNumber(ops.asScalar(ops.evaluateNode(node.args[0]!, state)));
  const rawCols = toNumber(ops.asScalar(ops.evaluateNode(node.args[1]!, state)));
  if (isError(rawRows)) return rawRows;
  if (isError(rawCols)) return rawCols;
  const rows = Math.trunc(rawRows);
  const cols = Math.trunc(rawCols);
  if (rows < 1 || cols < 1) return ERR.value();
  if (rows * cols > MAX_ARRAY_CELLS) return ERR.num();
  const lambdaVal = asLambdaOrError(ops.evaluateNode(node.args[2]!, state));
  if (isError(lambdaVal)) return lambdaVal;
  const out: CellMatrix = [];
  for (let r = 1; r <= rows; r += 1) {
    const line: Scalar[] = [];
    for (let c = 1; c <= cols; c += 1) {
      line.push(scalarResult(invokeLambda(lambdaVal, [r, c], state, ops), ops));
    }
    out.push(line);
  }
  return out;
}

const SPECIAL_HANDLERS: Readonly<
  Record<string, (node: Extract<Node, { type: "call" }>, state: EvalState, ops: EvalOps) => EvalValue>
> = {
  LET: evaluateLet,
  LAMBDA: (node, state) => evaluateLambda(node, state),
  ISOMITTED: evaluateIsOmitted,
  MAP: evaluateMap,
  REDUCE: evaluateReduce,
  SCAN: evaluateScan,
  BYROW: evaluateByRow,
  BYCOL: evaluateByCol,
  MAKEARRAY: evaluateMakeArray,
};

export function dispatchSpecialCall(
  node: Extract<Node, { type: "call" }>,
  state: EvalState,
  ops: EvalOps,
): EvalValue | undefined {
  const handler = SPECIAL_HANDLERS[node.name];
  return handler ? handler(node, state, ops) : undefined;
}
