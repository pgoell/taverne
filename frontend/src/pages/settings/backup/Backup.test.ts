/** @vitest-environment jsdom */
import { HtmlScene } from "@effect/ui/html/testing";
import { Locator } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import {
  BackupMessage,
  BackupNoDeps,
  formatBytes,
  ImportWorkspace,
  importSummary,
} from "./Backup.ts";

describe("backup formatting helpers", () => {
  it("formats byte sizes cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(2 * 1024 * 1024)).toBe("2.0 MB");
  });

  it("summarizes imported and skipped counts with singular and plural forms", () => {
    expect(importSummary({ imported: 1, skipped: 0, bytes: 420 })).toBe(
      "Imported 1 file (420 B), 0 skipped.",
    );
    expect(importSummary({ imported: 12, skipped: 1, bytes: 2048 })).toBe(
      "Imported 12 files (2.0 KB), 1 skipped.",
    );
    expect(importSummary({ imported: 3, skipped: 4, bytes: 1_572_864 })).toBe(
      "Imported 3 files (1.5 MB), 4 skipped.",
    );
  });
});

describe("Backup settings panel", () => {
  it("renders a direct download link to /api/workspace/export", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(BackupNoDeps, {});
      s.expect(Locator.text("Export Workspace (.zip)")).toHaveAttributes({
        href: "/api/workspace/export",
        download: "",
      });
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("imports a chosen .zip file and displays the imported and skipped counts", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(BackupNoDeps, {});
      const archive = new File([new Uint8Array([80, 75, 5, 6])], "backup.zip", {
        type: "application/zip",
      });

      s.change(Locator.attr("type", "file"), { files: [archive] })
        .expectHas(ImportWorkspace.make({ file: archive }))
        .expect(Locator.attr("role", "status"))
        .toHaveText(/Importing workspace archive/);

      s.resolve(
        ImportWorkspace,
        BackupMessage.SucceededImport({
          report: { imported: 5, skipped: 2, bytes: 4096 },
        }),
      )
        .expect(Locator.attr("role", "status"))
        .toHaveText("Imported 5 files (4.0 KB), 2 skipped.");
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("shows server errors when workspace import fails", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(BackupNoDeps, {});
      const archive = new File([new Uint8Array([1, 2, 3])], "broken.zip", {
        type: "application/zip",
      });

      s.change(Locator.attr("type", "file"), { files: [archive] })
        .expectHas(ImportWorkspace.make({ file: archive }))
        .resolve(
          ImportWorkspace,
          BackupMessage.FailedImport({
            reason: "the upload is not a readable zip archive",
          }),
        )
        .expect(Locator.attr("role", "alert"))
        .toHaveText("the upload is not a readable zip archive");
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
