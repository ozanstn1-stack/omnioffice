import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { latexToUnicode, renderLatexHtml } from "./latex-math";
import { WriterEquationBlock } from "./WriterEquationBlock";

describe("Writer 10.0 LaTeX math renderer", () => {
  it("converts LaTeX expressions to Unicode", () => {
    expect(latexToUnicode("E = mc^2")).toBe("E = mc²");
    expect(latexToUnicode("\\frac{a+b}{c}")).toBe("(a+b)/(c)");
    expect(latexToUnicode("\\sqrt{x_1} + \\alpha \\leq \\pi")).toBe("√(x₁) + α ≤ π");
  });

  it("escapes HTML tags to prevent XSS in renderLatexHtml", () => {
    const html = renderLatexHtml("<script>alert(1)</script> + x^2");
    expect(html).not.toContain("<script>");
    expect(html).toContain("&lt;script&gt;alert(1)&lt;/script&gt;");
    expect(html).toContain("<sup>2</sup>");
  });

  it("renders WriterEquationBlock and enters edit mode on click", () => {
    const onUpdate = vi.fn();
    render(
      <WriterEquationBlock
        block={{ type: "equation", latex: "E = mc^2", display: true, label: "1" }}
        onUpdate={onUpdate}
      />,
    );
    expect(screen.getByTestId("writer-equation")).toBeTruthy();
    fireEvent.click(screen.getByRole("button"));
    expect(screen.getByTestId("writer-equation-editor")).toBeTruthy();
    const input = screen.getByPlaceholderText("E = mc^2");
    fireEvent.change(input, { target: { value: "a^2 + b^2 = c^2" } });
    expect(onUpdate).toHaveBeenCalledWith(expect.objectContaining({ latex: "a^2 + b^2 = c^2" }));
  });
});
