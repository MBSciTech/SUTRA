import { StreamLanguage } from "@codemirror/language";
import type { Extension } from "@codemirror/state";

export interface LanguageDefinition {
  id: string;
  label: string;
  extensions: readonly string[];
  filenames?: readonly string[];
  load: () => Promise<Extension>;
}

const extensionCache = new Map<string, Promise<Extension>>();
const registry = new Map<string, LanguageDefinition>();

function addBuiltinLanguages(defs: LanguageDefinition[]): void {
  for (const def of defs) {
    registry.set(def.id, def);
  }
}

addBuiltinLanguages([
  {
    id: "plaintext",
    label: "Plain Text",
    extensions: ["txt", "text", "log"],
    load: async () => [],
  },
  {
    id: "javascript",
    label: "JavaScript",
    extensions: ["js", "mjs", "cjs"],
    load: async () => {
      const { javascript } = await import("@codemirror/lang-javascript");
      return javascript();
    },
  },
  {
    id: "jsx",
    label: "JavaScript React",
    extensions: ["jsx"],
    load: async () => {
      const { javascript } = await import("@codemirror/lang-javascript");
      return javascript({ jsx: true });
    },
  },
  {
    id: "typescript",
    label: "TypeScript",
    extensions: ["ts", "mts", "cts"],
    load: async () => {
      const { javascript } = await import("@codemirror/lang-javascript");
      return javascript({ typescript: true });
    },
  },
  {
    id: "tsx",
    label: "TypeScript React",
    extensions: ["tsx"],
    load: async () => {
      const { javascript } = await import("@codemirror/lang-javascript");
      return javascript({ jsx: true, typescript: true });
    },
  },
  {
    id: "python",
    label: "Python",
    extensions: ["py", "pyw", "pyi"],
    load: async () => {
      const { python } = await import("@codemirror/lang-python");
      return python();
    },
  },
  {
    id: "java",
    label: "Java",
    extensions: ["java"],
    load: async () => {
      const { java } = await import("@codemirror/lang-java");
      return java();
    },
  },
  {
    id: "html",
    label: "HTML",
    extensions: ["html", "htm"],
    load: async () => {
      const { html } = await import("@codemirror/lang-html");
      return html();
    },
  },
  {
    id: "css",
    label: "CSS",
    extensions: ["css"],
    load: async () => {
      const { css } = await import("@codemirror/lang-css");
      return css();
    },
  },
  {
    id: "scss",
    label: "SCSS",
    extensions: ["scss"],
    load: async () => {
      const { sass } = await import("@codemirror/lang-sass");
      return sass({ indented: false });
    },
  },
  {
    id: "json",
    label: "JSON",
    extensions: ["json"],
    load: async () => {
      const { json } = await import("@codemirror/lang-json");
      return json();
    },
  },
  {
    id: "jsonc",
    label: "JSON with Comments",
    extensions: ["jsonc"],
    filenames: ["tsconfig.json", "tsconfig.node.json"],
    load: async () => {
      const { javascript } = await import("@codemirror/lang-javascript");
      return javascript();
    },
  },
  {
    id: "markdown",
    label: "Markdown",
    extensions: ["md", "markdown", "mdx"],
    load: async () => {
      const { markdown } = await import("@codemirror/lang-markdown");
      return markdown();
    },
  },
  {
    id: "rust",
    label: "Rust",
    extensions: ["rs"],
    load: async () => {
      const { rust } = await import("@codemirror/lang-rust");
      return rust();
    },
  },
  {
    id: "c",
    label: "C",
    extensions: ["c", "h"],
    load: async () => {
      const { cpp } = await import("@codemirror/lang-cpp");
      return cpp();
    },
  },
  {
    id: "cpp",
    label: "C++",
    extensions: ["cpp", "hpp", "cc", "cxx", "hh"],
    load: async () => {
      const { cpp } = await import("@codemirror/lang-cpp");
      return cpp();
    },
  },
  {
    id: "csharp",
    label: "C#",
    extensions: ["cs"],
    load: async () => {
      const { csharp } = await import("@codemirror/legacy-modes/mode/clike");
      return StreamLanguage.define(csharp);
    },
  },
  {
    id: "go",
    label: "Go",
    extensions: ["go"],
    load: async () => {
      const { go } = await import("@codemirror/lang-go");
      return go();
    },
  },
  {
    id: "php",
    label: "PHP",
    extensions: ["php"],
    load: async () => {
      const { php } = await import("@codemirror/lang-php");
      return php();
    },
  },
  {
    id: "sql",
    label: "SQL",
    extensions: ["sql"],
    load: async () => {
      const { sql } = await import("@codemirror/lang-sql");
      return sql();
    },
  },
  {
    id: "xml",
    label: "XML",
    extensions: ["xml", "svg", "plist", "csproj"],
    load: async () => {
      const { xml } = await import("@codemirror/lang-xml");
      return xml();
    },
  },
  {
    id: "yaml",
    label: "YAML",
    extensions: ["yaml", "yml"],
    load: async () => {
      const { yaml } = await import("@codemirror/lang-yaml");
      return yaml();
    },
  },
  {
    id: "toml",
    label: "TOML",
    extensions: ["toml"],
    filenames: ["Cargo.toml", "Cargo.lock"],
    load: async () => {
      const { toml } = await import("@codemirror/legacy-modes/mode/toml");
      return StreamLanguage.define(toml);
    },
  },
  {
    id: "shell",
    label: "Shell",
    extensions: ["sh", "bash", "zsh"],
    filenames: [".bashrc", ".zshrc", ".bash_profile", ".profile"],
    load: async () => {
      const { shell } = await import("@codemirror/legacy-modes/mode/shell");
      return StreamLanguage.define(shell);
    },
  },
  {
    id: "powershell",
    label: "PowerShell",
    extensions: ["ps1", "psm1", "psd1"],
    load: async () => {
      const { powerShell } = await import(
        "@codemirror/legacy-modes/mode/powershell"
      );
      return StreamLanguage.define(powerShell);
    },
  },
  {
    id: "dockerfile",
    label: "Dockerfile",
    extensions: ["dockerfile"],
    filenames: ["Dockerfile", "dockerfile", "Containerfile"],
    load: async () => {
      const { dockerFile } = await import(
        "@codemirror/legacy-modes/mode/dockerfile"
      );
      return StreamLanguage.define(dockerFile);
    },
  },
]);

function extractBasename(filenameOrPath: string): string {
  const normalized = filenameOrPath.replace(/\\/g, "/");
  const idx = normalized.lastIndexOf("/");
  return idx >= 0 ? normalized.slice(idx + 1) : normalized;
}

/**
 * Registers an additional language definition or overrides an existing one.
 * Enables future extensions or language packs to register support without modifying the editor.
 */
export function registerLanguage(definition: LanguageDefinition): void {
  registry.set(definition.id, definition);
  extensionCache.delete(definition.id);
}

export function getLanguageById(id: string): LanguageDefinition {
  return registry.get(id) ?? registry.get("plaintext")!;
}

export function getAllLanguages(): readonly LanguageDefinition[] {
  return Array.from(registry.values());
}

/**
 * Detects a language from a filename or path using special filenames first,
 * followed by lowercase file extensions, falling back cleanly to Plain Text.
 */
export function detectLanguage(
  filenameOrPath: string | null | undefined,
): LanguageDefinition {
  const fallback = registry.get("plaintext")!;
  if (!filenameOrPath) {
    return fallback;
  }

  const basename = extractBasename(filenameOrPath.trim());
  if (!basename) {
    return fallback;
  }

  const lowerBasename = basename.toLowerCase();

  for (const def of registry.values()) {
    if (
      def.filenames?.some((special) => special.toLowerCase() === lowerBasename)
    ) {
      return def;
    }
  }

  if (lowerBasename.startsWith("dockerfile.")) {
    return registry.get("dockerfile") ?? fallback;
  }

  const dotIdx = lowerBasename.lastIndexOf(".");
  if (dotIdx > 0 && dotIdx < lowerBasename.length - 1) {
    const ext = lowerBasename.slice(dotIdx + 1);
    for (const def of registry.values()) {
      if (def.extensions.includes(ext)) {
        return def;
      }
    }
  }

  return fallback;
}

/**
 * Lazily loads and caches the CodeMirror language extension for a language ID.
 */
export function loadLanguageExtension(id: string): Promise<Extension> {
  const def = getLanguageById(id);
  const cached = extensionCache.get(def.id);
  if (cached) {
    return cached;
  }

  const promise = def.load().catch(() => []);
  extensionCache.set(def.id, promise);
  return promise;
}
