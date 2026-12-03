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
});
