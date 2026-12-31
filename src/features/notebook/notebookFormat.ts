import type { NotebookCellOutput } from "@/services/notebook/notebookTypes";

export type NotebookCellType = "code" | "markdown" | "raw";

export interface RawNotebookCell {
  id?: string;
  cell_type: NotebookCellType;
  metadata: Record<string, unknown>;
  source: string | string[];
  execution_count?: number | null;
  outputs?: NotebookCellOutput[];
  attachments?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface NotebookCellModel {
  localId: string;
  cellId?: string;
  cellType: NotebookCellType;
  source: string;
  metadata: Record<string, unknown>;
  executionCount: number | null;
  outputs: NotebookCellOutput[];
  rawExtras: Record<string, unknown>;
}

export interface NotebookDocumentModel {
  nbformat: number;
  nbformatMinor: number;
  metadata: Record<string, unknown>;
  cells: NotebookCellModel[];
  rawExtras: Record<string, unknown>;
  parseError: string | null;
}

function generateCellId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID().slice(0, 8);
  }
  return `cell-${Math.random().toString(36).slice(2, 10)}`;
}

export function normalizeSourceToString(source: unknown): string {
  if (typeof source === "string") return source;
  if (Array.isArray(source)) {
    return source.map((line) => (typeof line === "string" ? line : "")).join("");
  }
  return "";
}

export function splitSourceToLines(source: string): string[] {
  if (source.length === 0) return [];
  const parts = source.split("\n");
  const lines: string[] = [];
  for (let i = 0; i < parts.length; i++) {
    const isLast = i === parts.length - 1;
    if (isLast) {
      if (parts[i] !== "") {
        lines.push(parts[i]!);
      }
    } else {
      lines.push(`${parts[i]!}\n`);
    }
  }
  return lines;
}

export function isNotebookFilename(nameOrPath: string | null | undefined): boolean {
  if (!nameOrPath) return false;
  return nameOrPath.trim().toLowerCase().endsWith(".ipynb");
}

export function createEmptyNotebook(): NotebookDocumentModel {
  return {
    nbformat: 4,
    nbformatMinor: 5,
    metadata: {
      kernelspec: {
        display_name: "Python 3",
        language: "python",
        name: "python3",
      },
      language_info: {
        name: "python",
      },
    },
    cells: [createNewCell("code")],
    rawExtras: {},
    parseError: null,
  };
}

export function createNewCell(
  cellType: NotebookCellType,
  source = "",
): NotebookCellModel {
  return {
    localId: generateCellId(),
    cellId: generateCellId(),
    cellType,
    source,
    metadata: {},
    executionCount: null,
    outputs: [],
    rawExtras: {},
  };
}

export function parseNotebookJson(rawContent: string): NotebookDocumentModel {
  if (!rawContent.trim()) {
    return createEmptyNotebook();
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(rawContent);
  } catch (err) {
    return {
      ...createEmptyNotebook(),
      cells: [],
      parseError:
        err instanceof Error ? err.message : "Invalid Jupyter Notebook JSON.",
    };
  }

  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    return {
      ...createEmptyNotebook(),
      cells: [],
      parseError: "Notebook root JSON must be an object.",
    };
  }

  const obj = parsed as Record<string, unknown>;
  const nbformat = typeof obj.nbformat === "number" ? obj.nbformat : 4;
  const nbformatMinor =
    typeof obj.nbformat_minor === "number" ? obj.nbformat_minor : 5;
  const metadata =
    obj.metadata && typeof obj.metadata === "object" && !Array.isArray(obj.metadata)
      ? (obj.metadata as Record<string, unknown>)
      : {};

  const rawExtras: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(obj)) {
    if (
      k !== "nbformat" &&
      k !== "nbformat_minor" &&
      k !== "metadata" &&
      k !== "cells"
    ) {
      rawExtras[k] = v;
    }
  }

  const rawCells = Array.isArray(obj.cells) ? obj.cells : [];
  const cells: NotebookCellModel[] = rawCells.map((item, idx) => {
    const c =
      item && typeof item === "object" && !Array.isArray(item)
        ? (item as Record<string, unknown>)
        : {};
    const rawType = c.cell_type;
    const cellType: NotebookCellType =
      rawType === "code" || rawType === "markdown" || rawType === "raw"
        ? rawType
        : "raw";
    const cellMeta =
      c.metadata && typeof c.metadata === "object" && !Array.isArray(c.metadata)
        ? (c.metadata as Record<string, unknown>)
        : {};
    const rawCellExtras: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(c)) {
      if (
        k !== "id" &&
        k !== "cell_type" &&
        k !== "metadata" &&
        k !== "source" &&
        k !== "execution_count" &&
        k !== "outputs"
      ) {
        rawCellExtras[k] = v;
      }
    }

    const cellId = typeof c.id === "string" && c.id.length > 0 ? c.id : undefined;

    return {
      localId: cellId ?? `cell-${idx}-${generateCellId()}`,
      cellId,
      cellType,
      source: normalizeSourceToString(c.source),
      metadata: cellMeta,
      executionCount:
        typeof c.execution_count === "number" ? c.execution_count : null,
      outputs: Array.isArray(c.outputs)
        ? (c.outputs as NotebookCellOutput[])
        : [],
      rawExtras: rawCellExtras,
    };
  });

  return {
    nbformat,
    nbformatMinor,
    metadata,
    cells,
    rawExtras,
    parseError: null,
  };
}

export function serializeNotebookJson(model: NotebookDocumentModel): string {
  const serializedCells = model.cells.map((cell) => {
    const base: Record<string, unknown> = {
      ...cell.rawExtras,
      cell_type: cell.cellType,
      metadata: cell.metadata,
      source: splitSourceToLines(cell.source),
    };

    if (cell.cellId) {
      base.id = cell.cellId;
    }

    if (cell.cellType === "code") {
      base.execution_count = cell.executionCount ?? null;
      base.outputs = cell.outputs ?? [];
    }

    return base;
  });

  const payload: Record<string, unknown> = {
    ...model.rawExtras,
    cells: serializedCells,
    metadata: model.metadata,
    nbformat: model.nbformat,
    nbformat_minor: model.nbformatMinor,
  };

  return `${JSON.stringify(payload, null, 1)}\n`;
}

export function extractNotebookLanguage(model: NotebookDocumentModel): string {
  const langInfo = model.metadata.language_info as
    | Record<string, unknown>
    | undefined;
  if (langInfo && typeof langInfo.name === "string" && langInfo.name) {
    return langInfo.name;
  }
  const kernelspec = model.metadata.kernelspec as
    | Record<string, unknown>
    | undefined;
  if (kernelspec && typeof kernelspec.language === "string" && kernelspec.language) {
    return kernelspec.language;
  }
  return "python";
}

export function duplicateCell(cell: NotebookCellModel): NotebookCellModel {
  return {
    ...cell,
    localId: generateCellId(),
    cellId: generateCellId(),
    metadata: structuredCloneSafe(cell.metadata),
    outputs: structuredCloneSafe(cell.outputs),
    rawExtras: structuredCloneSafe(cell.rawExtras),
  };
}

function structuredCloneSafe<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}
