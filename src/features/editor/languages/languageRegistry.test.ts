import { describe, expect, it } from "vitest";
import {
  detectLanguage,
  loadLanguageExtension,
  registerLanguage,
} from "@/features/editor/languages/languageRegistry";

describe("languageRegistry", () => {
  it("detects all prioritized languages by extension and special filenames", () => {
    const cases: Array<[string, string]> = [
      ["index.js", "javascript"],
      ["module.mjs", "javascript"],
      ["common.cjs", "javascript"],
      ["app.ts", "typescript"],
      ["Button.tsx", "tsx"],
      ["Card.jsx", "jsx"],
      ["script.py", "python"],
      ["Main.java", "java"],
      ["index.html", "html"],
      ["page.htm", "html"],
      ["styles.css", "css"],
      ["theme.scss", "scss"],
      ["package.json", "json"],
      ["tsconfig.jsonc", "jsonc"],
      ["README.md", "markdown"],
      ["lib.rs", "rust"],
      ["main.c", "c"],
      ["header.h", "c"],
      ["engine.cpp", "cpp"],
      ["engine.hpp", "cpp"],
      ["engine.cc", "cpp"],
      ["Program.cs", "csharp"],
      ["server.go", "go"],
      ["index.php", "php"],
      ["schema.sql", "sql"],
      ["manifest.xml", "xml"],
      ["ci.yaml", "yaml"],
      ["compose.yml", "yaml"],
      ["Cargo.toml", "toml"],
      ["deploy.sh", "shell"],
      ["init.bash", "shell"],
      ["build.ps1", "powershell"],
      ["Dockerfile", "dockerfile"],
      ["Dockerfile.prod", "dockerfile"],
      ["unknown.xyz", "plaintext"],
    ];

    for (const [filename, expectedId] of cases) {
      expect(detectLanguage(filename).id).toBe(expectedId);
    }
  });

  it("lazily loads CodeMirror language extensions for core languages", async () => {
    const ids = [
      "python",
      "java",
      "typescript",
      "tsx",
      "html",
      "css",
      "scss",
      "json",
      "rust",
      "cpp",
      "csharp",
      "go",
      "php",
      "sql",
      "xml",
      "yaml",
      "toml",
      "shell",
      "powershell",
      "dockerfile",
    ];

    const loaded = await Promise.all(ids.map((id) => loadLanguageExtension(id)));
    for (const ext of loaded) {
      expect(ext).toBeDefined();
    }
  });

  it("allows registering new languages without modifying editor internals", () => {
    registerLanguage({
      id: "zig",
      label: "Zig",
      extensions: ["zig"],
      load: async () => [],
    });
    expect(detectLanguage("build.zig").id).toBe("zig");
  });
});
