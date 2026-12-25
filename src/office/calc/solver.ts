/** Deterministic box-bounded multi-variable Solver (Hooke-Jeeves / Coordinate Pattern Search). */

export type SolverGoal = "max" | "min" | "value";

export interface SolverVariable {
  address: string;
  initial: number;
  min?: number;
  max?: number;
}

export interface SolverConstraint {
  op: "<=" | ">=" | "=";
  rhs: number;
  evaluate: (values: number[]) => number;
}

export interface SolverRequest {
  goal: SolverGoal;
  targetValue?: number;
  variables: SolverVariable[];
  evaluateObjective: (values: number[]) => number;
  constraints?: SolverConstraint[];
  maxIterations?: number;
  tolerance?: number;
}

export interface SolverResult {
  converged: boolean;
  objective: number;
  values: Record<string, number>;
  iterations: number;
  constraintsSatisfied: boolean;
  maxViolation: number;
  error?: string;
}

function clamp(val: number, min?: number, max?: number): number {
  let out = val;
  if (min !== undefined && Number.isFinite(min)) out = Math.max(min, out);
  if (max !== undefined && Number.isFinite(max)) out = Math.min(max, out);
  return out;
}

function violationOf(constraints: SolverConstraint[], x: number[]): number {
  let maxV = 0;
  for (const c of constraints) {
    const v = c.evaluate(x);
    if (!Number.isFinite(v) || !Number.isFinite(c.rhs)) return Number.POSITIVE_INFINITY;
    let viol = 0;
    if (c.op === "<=") viol = Math.max(0, v - c.rhs);
    else if (c.op === ">=") viol = Math.max(0, c.rhs - v);
    else viol = Math.abs(v - c.rhs);
    if (viol > maxV) maxV = viol;
  }
  return maxV;
}

function penaltyOf(constraints: SolverConstraint[], x: number[]): number {
  let sum = 0;
  for (const c of constraints) {
    const v = c.evaluate(x);
    if (!Number.isFinite(v) || !Number.isFinite(c.rhs)) return Number.POSITIVE_INFINITY;
    let viol = 0;
    if (c.op === "<=") viol = Math.max(0, v - c.rhs);
    else if (c.op === ">=") viol = Math.max(0, c.rhs - v);
    else viol = Math.abs(v - c.rhs);
    sum += viol * viol;
  }
  return sum;
}

function valuesMap(variables: SolverVariable[], x: number[]): Record<string, number> {
  const out: Record<string, number> = {};
  variables.forEach((v, i) => {
    out[v.address.toUpperCase()] = x[i] ?? 0;
  });
  return out;
}

/** Runs box-bounded coordinate pattern search with increasing quadratic constraint penalty. */
export function runSolver(request: SolverRequest): SolverResult {
  const { variables, goal, targetValue = 0, evaluateObjective, constraints = [] } = request;
  const maxIter = request.maxIterations ?? 250;
  const tol = request.tolerance ?? 1e-6;
  if (variables.length === 0) {
    return {
      converged: false,
      objective: NaN,
      values: {},
      iterations: 0,
      constraintsSatisfied: false,
      maxViolation: Infinity,
      error: "no_variables",
    };
  }
  if (variables.length > 12) {
    return {
      converged: false,
      objective: NaN,
      values: {},
      iterations: 0,
      constraintsSatisfied: false,
      maxViolation: Infinity,
      error: "too_many_variables",
    };
  }

  let current = variables.map((v) => clamp(Number.isFinite(v.initial) ? v.initial : 0, v.min, v.max));
  const initialObj = evaluateObjective(current);
  if (!Number.isFinite(initialObj)) {
    return {
      converged: false,
      objective: initialObj,
      values: valuesMap(variables, current),
      iterations: 0,
      constraintsSatisfied: false,
      maxViolation: Infinity,
      error: "non_finite_objective",
    };
  }

  const lossAt = (x: number[], penaltyWeight: number): number => {
    const obj = evaluateObjective(x);
    if (!Number.isFinite(obj)) return Number.POSITIVE_INFINITY;
    const base = goal === "max" ? -obj : goal === "min" ? obj : (obj - targetValue) * (obj - targetValue);
    if (constraints.length === 0) return base;
    const pen = penaltyOf(constraints, x);
    if (!Number.isFinite(pen)) return Number.POSITIVE_INFINITY;
    return base + penaltyWeight * pen;
  };

  let step = variables.map((v) => {
    if (v.min !== undefined && v.max !== undefined && v.max > v.min) return Math.max(tol, (v.max - v.min) * 0.2);
    return Math.max(0.5, Math.abs(v.initial) * 0.25);
  });

  let penaltyWeight = 100;
  let iterations = 0;

  const explore = (base: number[]): number[] => {
    const trial = [...base];
    let best = lossAt(trial, penaltyWeight);
    for (let i = 0; i < variables.length; i += 1) {
      const v = variables[i]!;
      const orig = trial[i]!;
      const plus = clamp(orig + step[i]!, v.min, v.max);
      trial[i] = plus;
      const lossPlus = lossAt(trial, penaltyWeight);
      if (lossPlus < best) {
        best = lossPlus;
        continue;
      }
      const minus = clamp(orig - step[i]!, v.min, v.max);
      trial[i] = minus;
      const lossMinus = lossAt(trial, penaltyWeight);
      if (lossMinus < best) {
        best = lossMinus;
        continue;
      }
      trial[i] = orig;
    }
    if (constraints.length > 0 && variables.length >= 2) {
      for (let i = 0; i < variables.length; i += 1) {
        const vi = variables[i]!;
        for (let j = i + 1; j < variables.length; j += 1) {
          const vj = variables[j]!;
          const oi = trial[i]!;
          const oj = trial[j]!;
          for (const [si, sj] of [
            [1, -1],
            [-1, 1],
            [1, 1],
            [-1, -1],
          ] as const) {
            trial[i] = clamp(oi + si * step[i]!, vi.min, vi.max);
            trial[j] = clamp(oj + sj * step[j]!, vj.min, vj.max);
            const cand = lossAt(trial, penaltyWeight);
            if (cand < best) {
              best = cand;
              break;
            }
            trial[i] = oi;
            trial[j] = oj;
          }
        }
      }
    }
    return trial;
  };

  while (iterations < maxIter) {
    iterations += 1;
    const baseLoss = lossAt(current, penaltyWeight);
    const next = explore(current);
    const nextLoss = lossAt(next, penaltyWeight);

    if (nextLoss < baseLoss - 1e-12) {
      // Pattern extrapolation move
      const extrapolated = next.map((val, i) =>
        clamp(val + (val - current[i]!), variables[i]!.min, variables[i]!.max),
      );
      const extrapLoss = lossAt(extrapolated, penaltyWeight);
      current = extrapLoss < nextLoss ? extrapolated : next;
      if (constraints.length > 0 && violationOf(constraints, current) > 1e-4 && penaltyWeight < 1e7) {
        penaltyWeight *= 4;
      }
    } else {
      let maxStep = 0;
      for (let i = 0; i < step.length; i += 1) {
        step[i] = step[i]! * 0.5;
        if (step[i]! > maxStep) maxStep = step[i]!;
      }
      if (maxStep < tol) {
        const viol = violationOf(constraints, current);
        if (constraints.length > 0 && viol > 1e-3 && penaltyWeight < 1e7) {
          penaltyWeight *= 10;
          step = step.map((s) => Math.max(s * 8, 1e-3));
          continue;
        }
        break;
      }
    }
  }

  const finalObj = evaluateObjective(current);
  const maxViolation = constraints.length > 0 ? violationOf(constraints, current) : 0;
  const constraintsSatisfied = maxViolation <= 1e-3;
  const targetHit = goal !== "value" || Math.abs(finalObj - targetValue) <= Math.max(1e-3, Math.abs(targetValue) * 1e-3);
  return {
    converged: Number.isFinite(finalObj) && constraintsSatisfied && targetHit,
    objective: finalObj,
    values: valuesMap(variables, current),
    iterations,
    constraintsSatisfied,
    maxViolation,
  };
}
