import { describe, expect, it } from "vitest";
import {
  editorReducer,
  getActiveDocument,
  getTabDisplayInfo,
  initialEditorState,
} from "@/features/editor/state/editorReducer";

describe("editorReducer", () => {
  it("creates sequential untitled documents and tracks dirty state", () => {
    let state = editorReducer(initialEditorState, { type: "CREATE_UNTITLED" });
    expect(state.documents).toHaveLength(1);
    expect(state.documents[0]?.name).toBe("Untitled-1");
    expect(state.documents[0]?.isDirty).toBe(false);

    const docId = state.documents[0]!.id;
    state = editorReducer(state, {
      type: "UPDATE_CONTENT",
      payload: { id: docId, content: "const x = 1;" },
    });
    expect(getActiveDocument(state)?.isDirty).toBe(true);

    // Reverting to savedContent clears dirty state.
    state = editorReducer(state, {
      type: "UPDATE_CONTENT",
      payload: { id: docId, content: "" },
    });
    expect(getActiveDocument(state)?.isDirty).toBe(false);

    state = editorReducer(state, { type: "CREATE_UNTITLED" });
    expect(state.documents[1]?.name).toBe("Untitled-2");
    expect(state.activeDocumentId).toBe(state.documents[1]?.id);
  });

  it("opens documents, deduplicates paths across slashes/case, and marks saved", () => {
    let state = editorReducer(initialEditorState, {
      type: "OPEN_DOCUMENT",
      payload: {
        id: "doc-1",
        path: "C:\\Projects\\SUTRA\\src\\main.ts",
        name: "main.ts",
        content: "console.log('hi');",
        lineEnding: "CRLF",
      },
    });
    expect(state.documents).toHaveLength(1);
    expect(state.documents[0]?.language).toBe("typescript");
    expect(state.documents[0]?.lineEnding).toBe("CRLF");

    // Reopening same file with forward slashes activates instead of duplicating.
    state = editorReducer(state, {
      type: "CREATE_UNTITLED",
      payload: { id: "doc-2" },
    });
    expect(state.activeDocumentId).toBe("doc-2");

    state = editorReducer(state, {
      type: "OPEN_DOCUMENT",
      payload: {
        path: "c:/projects/sutra/src/main.ts",
        name: "main.ts",
        content: "console.log('hi');",
      },
    });
    expect(state.documents).toHaveLength(2);
    expect(state.activeDocumentId).toBe("doc-1");

    state = editorReducer(state, {
      type: "UPDATE_CONTENT",
      payload: { id: "doc-1", content: "console.log('updated');" },
    });
    expect(state.documents[0]?.isDirty).toBe(true);

    state = editorReducer(state, {
      type: "MARK_SAVED",
      payload: {
        id: "doc-1",
        path: "C:\\Projects\\SUTRA\\src\\main.ts",
        name: "main.ts",
        savedContent: "console.log('updated');",
        lineEnding: "LF",
      },
    });
    expect(state.documents[0]?.isDirty).toBe(false);
    expect(state.documents[0]?.lineEnding).toBe("LF");
  });

  it("supports close, close others, close saved, close all, and tab cycling", () => {
    let state = editorReducer(initialEditorState, {
      type: "OPEN_DOCUMENT",
      payload: { id: "a", path: "/a.py", name: "a.py", content: "pass" },
    });
    state = editorReducer(state, {
      type: "OPEN_DOCUMENT",
      payload: { id: "b", path: "/b.rs", name: "b.rs", content: "fn main() {}" },
    });
    state = editorReducer(state, {
      type: "OPEN_DOCUMENT",
      payload: { id: "c", path: "/c.go", name: "c.go", content: "package main" },
    });

    state = editorReducer(state, {
      type: "UPDATE_CONTENT",
      payload: { id: "b", content: "fn main() { println!(\"edited\"); }" },
    });

    // Cycle active tab forward wraps around.
    state = editorReducer(state, {
      type: "CYCLE_ACTIVE_DOCUMENT",
      payload: { direction: 1 },
    });
    expect(state.activeDocumentId).toBe("a");

    // Close saved keeps only dirty document 'b'.
    state = editorReducer(state, { type: "CLOSE_SAVED_DOCUMENTS" });
    expect(state.documents.map((d) => d.id)).toEqual(["b"]);
    expect(state.activeDocumentId).toBe("b");

    // Re-add clean tab and test CLOSE_OTHER_DOCUMENTS and CLOSE_ALL_DOCUMENTS.
    state = editorReducer(state, {
      type: "OPEN_DOCUMENT",
      payload: { id: "d", path: "/d.json", name: "d.json", content: "{}" },
    });
    state = editorReducer(state, {
      type: "CLOSE_OTHER_DOCUMENTS",
      payload: { id: "d" },
    });
    expect(state.documents.map((d) => d.id)).toEqual(["d"]);

    state = editorReducer(state, { type: "CLOSE_ALL_DOCUMENTS" });
    expect(state.documents).toHaveLength(0);
    expect(state.activeDocumentId).toBeNull();
  });

  it("disambiguates duplicate filenames from different directories", () => {
    let state = editorReducer(initialEditorState, {
      type: "OPEN_DOCUMENT",
      payload: {
        id: "1",
        path: "/repo/src/app/index.ts",
        name: "index.ts",
        content: "",
      },
    });
    state = editorReducer(state, {
      type: "OPEN_DOCUMENT",
      payload: {
        id: "2",
        path: "/repo/src/services/index.ts",
        name: "index.ts",
        content: "",
      },
    });

    const first = getTabDisplayInfo(state.documents[0]!, state.documents);
    const second = getTabDisplayInfo(state.documents[1]!, state.documents);
    expect(first.disambiguation).toBe("app");
    expect(second.disambiguation).toBe("services");
  });

  it("manages preview tab replacement, double-click promotion, and dirty-edit promotion", () => {
    let state = editorReducer(initialEditorState, {
      type: "OPEN_DOCUMENT",
      payload: {
        id: "p1",
        path: "/repo/a.ts",
        name: "a.ts",
        content: "a",
        isPreview: true,
      },
    });
    expect(state.documents).toHaveLength(1);
    expect(state.documents[0]?.isPreview).toBe(true);

    // Single-clicking another file replaces the clean preview tab.
    state = editorReducer(state, {
      type: "OPEN_DOCUMENT",
      payload: {
        id: "p2",
        path: "/repo/b.ts",
        name: "b.ts",
        content: "b",
        isPreview: true,
      },
    });
    expect(state.documents).toHaveLength(1);
    expect(state.documents[0]?.name).toBe("b.ts");
    expect(state.documents[0]?.isPreview).toBe(true);

    // Editing automatically promotes preview tab to permanent.
    state = editorReducer(state, {
      type: "UPDATE_CONTENT",
      payload: { id: "p2", content: "b edited" },
    });
    expect(state.documents[0]?.isPreview).toBe(false);
    expect(state.documents[0]?.isDirty).toBe(true);

    // Opening another preview tab keeps permanent dirty tab and adds new preview tab.
    state = editorReducer(state, {
      type: "OPEN_DOCUMENT",
      payload: {
        id: "p3",
        path: "/repo/c.ts",
        name: "c.ts",
        content: "c",
        isPreview: true,
      },
    });
    expect(state.documents).toHaveLength(2);
    expect(state.documents[1]?.isPreview).toBe(true);

    // Double-click / permanent open promotes existing preview tab instead of duplicating.
    state = editorReducer(state, {
      type: "OPEN_DOCUMENT",
      payload: {
        path: "/repo/c.ts",
        name: "c.ts",
        content: "c",
        isPreview: false,
      },
    });
    expect(state.documents).toHaveLength(2);
    expect(state.documents[1]?.isPreview).toBe(false);
  });

  it("handles external modification, reload, deletion, rename reconciliation, and session restore", () => {
    let state = editorReducer(initialEditorState, {
      type: "RESTORE_SESSION_DOCUMENTS",
      payload: {
        activeDocumentPath: "/ws/src/main.rs",
        documents: [
          {
            path: "/ws/README.md",
            name: "README.md",
            content: "# Hello",
            isPreview: true,
          },
          {
            path: "/ws/src/main.rs",
            name: "main.rs",
            content: "fn main() {}",
            isPreview: false,
            cursorPosition: { line: 1, column: 4 },
          },
        ],
      },
    });

    expect(state.documents).toHaveLength(2);
    expect(getActiveDocument(state)?.name).toBe("main.rs");
    expect(getActiveDocument(state)?.cursorPosition).toEqual({
      line: 1,
      column: 4,
    });

    // External modification & reload
    state = editorReducer(state, {
      type: "MARK_EXTERNAL_MODIFIED",
      payload: { path: "/ws/src/main.rs" },
    });
    expect(getActiveDocument(state)?.externalStatus).toBe("modified");

    state = editorReducer(state, {
      type: "RELOAD_FROM_DISK",
      payload: {
        id: getActiveDocument(state)!.id,
        content: "fn main() { println!(\"new\"); }",
        lineEnding: "LF",
        encoding: "UTF-8",
      },
    });
    expect(getActiveDocument(state)?.externalStatus).toBe("ok");
    expect(getActiveDocument(state)?.externalRevision).toBe(1);

    // External rename reconciles path without duplicating
    state = editorReducer(state, {
      type: "RECONCILE_EXTERNAL_RENAME",
      payload: {
        fromPath: "/ws/src/main.rs",
        toPath: "/ws/src/lib.rs",
        newName: "lib.rs",
      },
    });
    expect(getActiveDocument(state)?.path).toBe("/ws/src/lib.rs");
    expect(getActiveDocument(state)?.name).toBe("lib.rs");

    // External deletion marks deleted while preserving content
    state = editorReducer(state, {
      type: "MARK_EXTERNAL_DELETED",
      payload: { path: "/ws/src/lib.rs" },
    });
    expect(getActiveDocument(state)?.externalStatus).toBe("deleted");
    expect(getActiveDocument(state)?.content).toContain("println!");
  });
});
