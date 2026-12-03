import {
  Braces,
  Code2,
  Container,
  Database,
  File,
  FileCode2,
  FileJson,
  FileText,
  FileType,
  Folder,
  FolderCode,
  FolderOpen,
  GitBranch,
  Globe,
  Palette,
  Settings,
  Terminal,
  type LucideIcon,
} from "lucide-react";

export type FileIconTone =
  | "neutral"
  | "indigo"
  | "amber"
  | "emerald"
  | "sky"
  | "rose"
  | "teal";

export interface FileIconDescriptor {
  Icon: LucideIcon;
  tone: FileIconTone;
  label: string;
}

const SPECIAL_FILENAME_ICONS: Record<string, FileIconDescriptor> = {
  dockerfile: { Icon: Container, tone: "sky", label: "Dockerfile" },
  containerfile: { Icon: Container, tone: "sky", label: "Containerfile" },
  "cargo.toml": { Icon: Settings, tone: "amber", label: "Cargo Manifest" },
  "cargo.lock": { Icon: Settings, tone: "neutral", label: "Cargo Lockfile" },
  "package.json": { Icon: FileJson, tone: "emerald", label: "Package JSON" },
  "tsconfig.json": { Icon: Settings, tone: "indigo", label: "TypeScript Config" },
  ".gitignore": { Icon: GitBranch, tone: "rose", label: "Git Ignore" },
  "readme.md": { Icon: FileText, tone: "sky", label: "Markdown" },
  license: { Icon: FileText, tone: "neutral", label: "License" },
};

const LANGUAGE_ICON_MAP: Record<string, FileIconDescriptor> = {
  typescript: { Icon: FileCode2, tone: "sky", label: "TypeScript" },
  tsx: { Icon: FileCode2, tone: "sky", label: "TypeScript React" },
  javascript: { Icon: FileCode2, tone: "amber", label: "JavaScript" },
  jsx: { Icon: FileCode2, tone: "amber", label: "JavaScript React" },
  python: { Icon: FileCode2, tone: "indigo", label: "Python" },
  java: { Icon: FileCode2, tone: "rose", label: "Java" },
  rust: { Icon: Code2, tone: "amber", label: "Rust" },
  c: { Icon: FileCode2, tone: "sky", label: "C" },
  cpp: { Icon: FileCode2, tone: "sky", label: "C++" },
  csharp: { Icon: FileCode2, tone: "indigo", label: "C#" },
  go: { Icon: FileCode2, tone: "teal", label: "Go" },
  php: { Icon: FileCode2, tone: "indigo", label: "PHP" },
  html: { Icon: Globe, tone: "rose", label: "HTML" },
  css: { Icon: Palette, tone: "sky", label: "CSS" },
  scss: { Icon: Palette, tone: "rose", label: "SCSS" },
  json: { Icon: Braces, tone: "amber", label: "JSON" },
  jsonc: { Icon: Braces, tone: "amber", label: "JSONC" },
  markdown: { Icon: FileText, tone: "neutral", label: "Markdown" },
  sql: { Icon: Database, tone: "teal", label: "SQL" },
  xml: { Icon: Code2, tone: "amber", label: "XML" },
  yaml: { Icon: Settings, tone: "rose", label: "YAML" },
  toml: { Icon: Settings, tone: "amber", label: "TOML" },
  shell: { Icon: Terminal, tone: "emerald", label: "Shell" },
  powershell: { Icon: Terminal, tone: "sky", label: "PowerShell" },
  dockerfile: { Icon: Container, tone: "sky", label: "Dockerfile" },
  plaintext: { Icon: FileType, tone: "neutral", label: "Plain Text" },
};

const EXTENSION_ICON_MAP: Record<string, FileIconDescriptor> = {
  ts: LANGUAGE_ICON_MAP.typescript!,
  mts: LANGUAGE_ICON_MAP.typescript!,
  cts: LANGUAGE_ICON_MAP.typescript!,
  tsx: LANGUAGE_ICON_MAP.tsx!,
  js: LANGUAGE_ICON_MAP.javascript!,
  mjs: LANGUAGE_ICON_MAP.javascript!,
  cjs: LANGUAGE_ICON_MAP.javascript!,
  jsx: LANGUAGE_ICON_MAP.jsx!,
  py: LANGUAGE_ICON_MAP.python!,
  java: LANGUAGE_ICON_MAP.java!,
  rs: LANGUAGE_ICON_MAP.rust!,
  c: LANGUAGE_ICON_MAP.c!,
  h: LANGUAGE_ICON_MAP.c!,
  cpp: LANGUAGE_ICON_MAP.cpp!,
  hpp: LANGUAGE_ICON_MAP.cpp!,
  cc: LANGUAGE_ICON_MAP.cpp!,
  cs: LANGUAGE_ICON_MAP.csharp!,
  go: LANGUAGE_ICON_MAP.go!,
  php: LANGUAGE_ICON_MAP.php!,
  html: LANGUAGE_ICON_MAP.html!,
  htm: LANGUAGE_ICON_MAP.html!,
  css: LANGUAGE_ICON_MAP.css!,
  scss: LANGUAGE_ICON_MAP.scss!,
  json: LANGUAGE_ICON_MAP.json!,
  jsonc: LANGUAGE_ICON_MAP.jsonc!,
  md: LANGUAGE_ICON_MAP.markdown!,
  sql: LANGUAGE_ICON_MAP.sql!,
  xml: LANGUAGE_ICON_MAP.xml!,
  yaml: LANGUAGE_ICON_MAP.yaml!,
  yml: LANGUAGE_ICON_MAP.yaml!,
  toml: LANGUAGE_ICON_MAP.toml!,
  sh: LANGUAGE_ICON_MAP.shell!,
  bash: LANGUAGE_ICON_MAP.shell!,
  ps1: LANGUAGE_ICON_MAP.powershell!,
  txt: LANGUAGE_ICON_MAP.plaintext!,
};

const DEFAULT_FILE_ICON: FileIconDescriptor = {
  Icon: File,
  tone: "neutral",
  label: "File",
};

function extractBasename(filenameOrPath: string): string {
  const normalized = filenameOrPath.replace(/\\/g, "/");
  const idx = normalized.lastIndexOf("/");
  return idx >= 0 ? normalized.slice(idx + 1) : normalized;
}

/**
 * Resolves a Lucide-compatible file icon descriptor using special filenames,
 * file extensions, language identifiers, and a clean default fallback.
 */
export function resolveFileIcon(
  filenameOrPath: string | null | undefined,
  languageId?: string,
): FileIconDescriptor {
  if (filenameOrPath) {
    const basename = extractBasename(filenameOrPath.trim()).toLowerCase();
    const special = SPECIAL_FILENAME_ICONS[basename];
    if (special) {
      return special;
    }
    if (basename.startsWith("dockerfile.")) {
      return SPECIAL_FILENAME_ICONS.dockerfile!;
    }

    const dotIdx = basename.lastIndexOf(".");
    if (dotIdx > 0 && dotIdx < basename.length - 1) {
      const ext = basename.slice(dotIdx + 1);
      const extMatch = EXTENSION_ICON_MAP[ext];
      if (extMatch) {
        return extMatch;
      }
    }
  }

  if (languageId && LANGUAGE_ICON_MAP[languageId]) {
    return LANGUAGE_ICON_MAP[languageId]!;
  }

  return DEFAULT_FILE_ICON;
}

/**
 * Resolves folder icons for upcoming workspace tree integration (Milestone 3).
 */
export function resolveFolderIcon(
  folderName: string,
  isOpen: boolean,
): FileIconDescriptor {
  if (isOpen) {
    return { Icon: FolderOpen, tone: "amber", label: "Open Folder" };
  }
  const normalized = folderName.trim().toLowerCase();
  if (normalized === "src" || normalized === "app") {
    return { Icon: FolderCode, tone: "sky", label: "Source Folder" };
  }
  return { Icon: Folder, tone: "neutral", label: "Folder" };
}

interface FileIconProps {
  filename: string | null | undefined;
  languageId?: string;
  size?: number;
  className?: string;
}

export function FileTypeIcon({
  filename,
  languageId,
  size = 14,
  className,
}: FileIconProps) {
  const { Icon, tone } = resolveFileIcon(filename, languageId);
  const classes = ["sutra-file-icon", `sutra-file-icon--${tone}`, className]
    .filter(Boolean)
    .join(" ");

  return <Icon size={size} strokeWidth={1.75} className={classes} aria-hidden="true" />;
}
