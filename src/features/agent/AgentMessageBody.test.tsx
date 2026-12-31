import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { AgentMessageBody } from "../../components/agent/AgentMessageBody";

describe("AgentMessageBody formatting and math rendering", () => {
  it("renders distinct heading levels h1 through h4", () => {
    const md = [
      "# Main Overview",
      "## Architecture",
      "### Submodule",
      "#### Minor Detail",
    ].join("\n");

    const { container } = render(<AgentMessageBody content={md} />);

    expect(container.querySelector("h1.sutra-agent-h1")?.textContent).toBe("Main Overview");
    expect(container.querySelector("h2.sutra-agent-h2")?.textContent).toBe("Architecture");
    expect(container.querySelector("h3.sutra-agent-h3")?.textContent).toBe("Submodule");
    expect(container.querySelector("h4.sutra-agent-h4")?.textContent).toBe("Minor Detail");
  });

  it("renders lists, blockquotes, tables, horizontal rules, and safe links", () => {
    const md = [
      "1. First step with **bold** and *italic* text",
      "2. Second step with ~~deprecated~~ and `snake_case_var`",
      "",
      "- Bullet one with [Docs](https://example.com/docs)",
      "- Bullet two with [Blocked](javascript:alert(1))",
      "",
      "> Architectural note with snake_case_identifier preserved.",
      "",
      "---",
      "",
      "| Metric | Value |",
      "| :--- | ---: |",
      "| Latency | 12 ms |",
    ].join("\n");

    const { container } = render(<AgentMessageBody content={md} />);

    expect(container.querySelectorAll("ol.sutra-agent-ol li").length).toBe(2);
    expect(container.querySelectorAll("ul.sutra-agent-ul li").length).toBe(2);
    expect(container.querySelector("strong.sutra-agent-strong")?.textContent).toBe("bold");
    expect(container.querySelector("del.sutra-agent-del")?.textContent).toBe("deprecated");
    expect(container.querySelector("code.sutra-agent-inline-code")?.textContent).toBe("snake_case_var");

    const links = container.querySelectorAll("a.sutra-agent-link");
    expect(links.length).toBe(1);
    expect(links[0]?.getAttribute("href")).toBe("https://example.com/docs");

    const quote = container.querySelector("blockquote.sutra-agent-blockquote");
    expect(quote?.textContent).toContain("snake_case_identifier");
    expect(quote?.querySelector("em")).toBeNull();

    expect(container.querySelector("hr.sutra-agent-hr")).not.toBeNull();
    expect(container.querySelector("table.sutra-agent-table th")?.textContent).toBe("Metric");
    expect(container.querySelectorAll("table.sutra-agent-table tbody tr").length).toBe(1);
  });

  it("renders inline and display mathematical formulas with real symbols and fractions", () => {
    const md = [
      "Inline Euler identity $e^{i\\pi} + 1 = 0$ and \\( \\alpha \\le \\beta \\).",
      "",
      "$$",
      "x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}",
      "$$",
      "",
      "\\[",
      "\\sum_{i=1}^{n} i^2 = \\frac{n(n+1)(2n+1)}{6}",
      "\\]",
      "",
      "$$",
      "f(x) = \\begin{cases} x^2 & x \\ge 0 \\\\ -x & x < 0 \\end{cases}",
      "$$",
    ].join("\n");

    const { container } = render(<AgentMessageBody content={md} />);

    const inlines = container.querySelectorAll(".sutra-math-inline");
    expect(inlines.length).toBe(2);
    expect(inlines[0]?.textContent).toContain("\u03C0");
    expect(inlines[1]?.textContent).toContain("\u03B1");
    expect(inlines[1]?.textContent).toContain("\u2264");
    expect(inlines[1]?.textContent).toContain("\u03B2");

    const blocks = container.querySelectorAll(".sutra-math-block");
    expect(blocks.length).toBe(3);

    expect(blocks[0]?.querySelector(".sutra-math-frac")).not.toBeNull();
    expect(blocks[0]?.querySelector(".sutra-math-sqrt")).not.toBeNull();
    expect(blocks[0]?.textContent).toContain("\u00B1");

    expect(blocks[1]?.querySelector(".sutra-math-bigop-stack")).not.toBeNull();
    expect(blocks[1]?.textContent).toContain("\u2211");

    expect(blocks[2]?.querySelector(".sutra-math-cases")).not.toBeNull();
    expect(blocks[2]?.textContent).toContain("\u2265");
  });

  it("does not misinterpret currency values as inline math", () => {
    const md = "Costs $100 and saves $200, range $50-$75, plus \\$25 discount.";
    const { container } = render(<AgentMessageBody content={md} />);

    expect(container.querySelectorAll(".sutra-math-inline").length).toBe(0);
    expect(container.textContent).toContain("$100");
    expect(container.textContent).toContain("$200");
    expect(container.textContent).toContain("$50-$75");
    expect(container.textContent).toContain("$25");
  });
});
