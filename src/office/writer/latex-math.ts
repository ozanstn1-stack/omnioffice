/**
 * Lightweight, XSS-safe LaTeX math to Unicode and HTML renderer.
 * Supports Greek letters, core operators, fractions, roots, superscripts,
 * subscripts, and `\text{...}` / `\mathrm{...}` wrappers.
 */

const SYMBOLS: Record<string, string> = {
  alpha: "α",
  beta: "β",
  gamma: "γ",
  delta: "δ",
  epsilon: "ε",
  varepsilon: "ε",
  zeta: "ζ",
  eta: "η",
  theta: "θ",
  iota: "ι",
  kappa: "κ",
  lambda: "λ",
  mu: "μ",
  nu: "ν",
  xi: "ξ",
  pi: "π",
  rho: "ρ",
  sigma: "σ",
  tau: "τ",
  upsilon: "υ",
  phi: "φ",
  varphi: "φ",
  chi: "χ",
  psi: "ψ",
  omega: "ω",
  Gamma: "Γ",
  Delta: "Δ",
  Theta: "Θ",
  Lambda: "Λ",
  Xi: "Ξ",
  Pi: "Π",
  Sigma: "Σ",
  Phi: "Φ",
  Psi: "Ψ",
  Omega: "Ω",
  pm: "±",
  mp: "∓",
  times: "×",
  cdot: "·",
  div: "÷",
  leq: "≤",
  le: "≤",
  geq: "≥",
  ge: "≥",
  neq: "≠",
  ne: "≠",
  approx: "≈",
  equiv: "≡",
  infty: "∞",
  sum: "∑",
  prod: "∏",
  int: "∫",
  partial: "∂",
  nabla: "∇",
  to: "→",
  rightarrow: "→",
  leftarrow: "←",
  Rightarrow: "⇒",
  Leftrightarrow: "⇔",
  forall: "∀",
  exists: "∃",
  in: "∈",
  notin: "∉",
  subset: "⊂",
  subseteq: "⊆",
  cup: "∪",
  cap: "∩",
  emptyset: "∅",
  dots: "…",
  ldots: "…",
  cdots: "⋯",
  quad: "  ",
  qquad: "    ",
};

const SUPER: Record<string, string> = {
  "0": "⁰",
  "1": "¹",
  "2": "²",
  "3": "³",
  "4": "⁴",
  "5": "⁵",
  "6": "⁶",
  "7": "⁷",
  "8": "⁸",
  "9": "⁹",
  "+": "⁺",
  "-": "⁻",
  "=": "⁼",
  "(": "⁽",
  ")": "⁾",
  n: "ⁿ",
  i: "ⁱ",
};

const SUB: Record<string, string> = {
  "0": "₀",
  "1": "₁",
  "2": "₂",
  "3": "₃",
  "4": "₄",
  "5": "₅",
  "6": "₆",
  "7": "₇",
  "8": "₈",
  "9": "₉",
  "+": "₊",
  "-": "₋",
  "=": "₌",
  "(": "₍",
  ")": "₎",
};

function readGroup(src: string, start: number): [string, number] {
  let i = start;
  while (i < src.length && src[i] === " ") i += 1;
  if (i >= src.length) return ["", i];
  if (src[i] !== "{") return [src[i]!, i + 1];
  let depth = 0;
  const contentStart = i + 1;
  for (; i < src.length; i += 1) {
    if (src[i] === "{") depth += 1;
    else if (src[i] === "}") {
      depth -= 1;
      if (depth === 0) return [src.slice(contentStart, i), i + 1];
    }
  }
  return [src.slice(contentStart), src.length];
}

function escapeHtml(value: string): string {
  return value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function mapScript(value: string, map: Record<string, string>, prefix: string): string {
  let out = "";
  for (const ch of value) {
    const mapped = map[ch];
    if (!mapped) return `${prefix}(${value})`;
    out += mapped;
  }
  return out;
}

/** Converts a LaTeX math expression to readable plain Unicode text. */
export function latexToUnicode(latex: string): string {
  let out = "";
  let i = 0;
  while (i < latex.length) {
    const ch = latex[i]!;
    if (ch === "\\") {
      let end = i + 1;
      while (end < latex.length && /[A-Za-z]/.test(latex[end]!)) end += 1;
      const cmd = latex.slice(i + 1, end);
      if (!cmd) {
        if (i + 1 < latex.length) out += latex[i + 1];
        i += 2;
        continue;
      }
      if (cmd === "left" || cmd === "right") {
        i = end;
        continue;
      }
      if (cmd === "frac" || cmd === "dfrac") {
        const [num, afterNum] = readGroup(latex, end);
        const [den, afterDen] = readGroup(latex, afterNum);
        out += `(${latexToUnicode(num)})/(${latexToUnicode(den)})`;
        i = afterDen;
        continue;
      }
      if (cmd === "sqrt") {
        const [arg, after] = readGroup(latex, end);
        out += `√(${latexToUnicode(arg)})`;
        i = after;
        continue;
      }
      if (cmd === "text" || cmd === "mathrm" || cmd === "mathbf") {
        const [arg, after] = readGroup(latex, end);
        out += arg;
        i = after;
        continue;
      }
      out += SYMBOLS[cmd] ?? cmd;
      i = end;
      continue;
    }
    if (ch === "^" || ch === "_") {
      const [arg, after] = readGroup(latex, i + 1);
      const inner = latexToUnicode(arg);
      out += ch === "^" ? mapScript(inner, SUPER, "^") : mapScript(inner, SUB, "_");
      i = after;
      continue;
    }
    if (ch === "{" || ch === "}") {
      i += 1;
      continue;
    }
    out += ch;
    i += 1;
  }
  return out.replace(/\s+/g, " ").trim();
}

/** Renders LaTeX math to escaped, XSS-safe inline HTML markup. */
export function renderLatexHtml(latex: string): string {
  let out = "";
  let i = 0;
  while (i < latex.length) {
    const ch = latex[i]!;
    if (ch === "\\") {
      let end = i + 1;
      while (end < latex.length && /[A-Za-z]/.test(latex[end]!)) end += 1;
      const cmd = latex.slice(i + 1, end);
      if (!cmd) {
        if (i + 1 < latex.length) out += escapeHtml(latex[i + 1]!);
        i += 2;
        continue;
      }
      if (cmd === "left" || cmd === "right") {
        i = end;
        continue;
      }
      if (cmd === "frac" || cmd === "dfrac") {
        const [num, afterNum] = readGroup(latex, end);
        const [den, afterDen] = readGroup(latex, afterNum);
        out += `<span class="math-frac" style="display:inline-flex;flex-direction:column;vertical-align:middle;align-items:center;font-size:0.88em;line-height:1.1;margin:0 2px"><span style="border-bottom:1px solid currentColor;padding:0 3px">${renderLatexHtml(num)}</span><span style="padding:0 3px">${renderLatexHtml(den)}</span></span>`;
        i = afterDen;
        continue;
      }
      if (cmd === "sqrt") {
        const [arg, after] = readGroup(latex, end);
        out += `<span class="math-sqrt">√<span style="border-top:1px solid currentColor;padding:0 2px">${renderLatexHtml(arg)}</span></span>`;
        i = after;
        continue;
      }
      if (cmd === "text" || cmd === "mathrm" || cmd === "mathbf") {
        const [arg, after] = readGroup(latex, end);
        const tag = cmd === "mathbf" ? "strong" : "span";
        out += `<${tag} style="font-style:normal">${escapeHtml(arg)}</${tag}>`;
        i = after;
        continue;
      }
      out += escapeHtml(SYMBOLS[cmd] ?? cmd);
      i = end;
      continue;
    }
    if (ch === "^") {
      const [arg, after] = readGroup(latex, i + 1);
      out += `<sup>${renderLatexHtml(arg)}</sup>`;
      i = after;
      continue;
    }
    if (ch === "_") {
      const [arg, after] = readGroup(latex, i + 1);
      out += `<sub>${renderLatexHtml(arg)}</sub>`;
      i = after;
      continue;
    }
    if (ch === "{" || ch === "}") {
      i += 1;
      continue;
    }
    out += escapeHtml(ch);
    i += 1;
  }
  return out;
}
