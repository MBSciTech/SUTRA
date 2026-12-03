import { describe, expect, it } from "vitest";
import {
  resolveFileIcon,
  resolveFolderIcon,
} from "@/features/editor/icons/fileIconRegistry";

describe("fileIconRegistry", () => {
  it("resolves special filenames, extensions, language IDs, and fallbacks", () => {
    expect(resolveFileIcon("Dockerfile").label).toBe("Dockerfile");
    expect(resolveFileIcon("package.json").label).toBe("Package JSON");
    expect(resolveFileIcon("src/main.rs").label).toBe("Rust");
    expect(resolveFileIcon("unknown.custom", "python").label).toBe("Python");
    expect(resolveFileIcon("unknown.custom").label).toBe("File");
  });

  it("resolves folder icons for upcoming workspace integration", () => {
    expect(resolveFolderIcon("src", false).label).toBe("Source Folder");
    expect(resolveFolderIcon("docs", false).label).toBe("Folder");
    expect(resolveFolderIcon("docs", true).label).toBe("Open Folder");
  });
});
