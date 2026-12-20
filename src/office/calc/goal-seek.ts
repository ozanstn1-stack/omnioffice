export interface GoalSeekInput {
  initialValue: number;
  targetValue: number;
  evaluate: (candidate: number) => number;
  maxIterations?: number;
  tolerance?: number;
}

export interface GoalSeekResult {
  converged: boolean;
  value: number;
  achieved: number;
  iterations: number;
  error?: string;
}

/**
 * Pure numeric Goal Seek solver using secant iteration with an automatic
 * bracketed-bisection fallback when the derivative flattens or diverges.
 */
export function solveGoalSeek({
  initialValue,
  targetValue,
  evaluate,
  maxIterations = 100,
  tolerance = 1e-6,
}: GoalSeekInput): GoalSeekResult {
  if (!Number.isFinite(initialValue) || !Number.isFinite(targetValue)) {
    return { converged: false, value: initialValue, achieved: NaN, iterations: 0, error: "non_numeric_input" };
  }

  const evalErr = (x: number): number => evaluate(x) - targetValue;
  let x0 = initialValue;
  let f0 = evalErr(x0);
  if (!Number.isFinite(f0)) {
    return { converged: false, value: x0, achieved: NaN, iterations: 1, error: "formula_error" };
  }
  if (Math.abs(f0) <= tolerance) {
    return { converged: true, value: x0, achieved: f0 + targetValue, iterations: 1 };
  }

  const step = Math.max(Math.abs(initialValue) * 0.05, 1e-4);
  let x1 = x0 + step;
  let f1 = evalErr(x1);
  if (!Number.isFinite(f1)) {
    x1 = x0 - step;
    f1 = evalErr(x1);
  }
  if (!Number.isFinite(f1)) {
    return { converged: false, value: x0, achieved: f0 + targetValue, iterations: 2, error: "formula_error" };
  }

  // Track a sign-change bracket if we discover one.
  let lo = f0 < 0 ? x0 : f1 < 0 ? x1 : NaN;
  let hi = f0 > 0 ? x0 : f1 > 0 ? x1 : NaN;
  let hasBracket = Number.isFinite(lo) && Number.isFinite(hi);
  let bestX = Math.abs(f1) < Math.abs(f0) ? x1 : x0;
  let bestF = Math.abs(f1) < Math.abs(f0) ? f1 : f0;
  let constantCount = Math.abs(f1 - f0) < 1e-12 ? 1 : 0;

  for (let i = 2; i <= maxIterations; i++) {
    if (Math.abs(f1) <= tolerance) {
      return { converged: true, value: x1, achieved: f1 + targetValue, iterations: i };
    }
    const df = f1 - f0;
    let next: number;
    if (Math.abs(df) > 1e-12 && Number.isFinite(df)) {
      next = x1 - (f1 * (x1 - x0)) / df;
      constantCount = 0;
    } else if (hasBracket) {
      next = (lo + hi) / 2;
      constantCount = 0;
    } else {
      constantCount += 1;
      if (constantCount >= 5) {
        return {
          converged: false,
          value: bestX,
          achieved: bestF + targetValue,
          iterations: i,
          error: "flat_derivative",
        };
      }
      next = x1 + step * Math.pow(2, constantCount);
    }

    if (!Number.isFinite(next) || Math.abs(next - x1) > 1e12) {
      if (hasBracket) {
        next = (lo + hi) / 2;
      } else {
        return { converged: false, value: bestX, achieved: bestF + targetValue, iterations: i, error: "diverged" };
      }
    }

    const fn = evalErr(next);
    if (!Number.isFinite(fn)) {
      if (hasBracket) {
        next = (lo + hi) / 2;
        const midF = evalErr(next);
        if (!Number.isFinite(midF)) {
          return {
            converged: false,
            value: bestX,
            achieved: bestF + targetValue,
            iterations: i,
            error: "formula_error",
          };
        }
        if (midF < 0) lo = next;
        else hi = next;
        x0 = x1;
        f0 = f1;
        x1 = next;
        f1 = midF;
      } else {
        return { converged: false, value: bestX, achieved: bestF + targetValue, iterations: i, error: "formula_error" };
      }
    } else {
      if (fn < 0) {
        lo = next;
        if (Number.isFinite(hi)) hasBracket = true;
      } else if (fn > 0) {
        hi = next;
        if (Number.isFinite(lo)) hasBracket = true;
      }
      x0 = x1;
      f0 = f1;
      x1 = next;
      f1 = fn;
    }

    if (Math.abs(f1) < Math.abs(bestF)) {
      bestX = x1;
      bestF = f1;
    }
  }

  return {
    converged: Math.abs(bestF) <= tolerance,
    value: bestX,
    achieved: bestF + targetValue,
    iterations: maxIterations,
    error: Math.abs(bestF) <= tolerance ? undefined : "max_iterations",
  };
}
