import type {
  ExtensionActivationContext,
  ExtensionPanelMetric,
  SutraExtensionModule,
} from "@sutra/plugin-api";

async function tryReadManifestName(
  ctx: ExtensionActivationContext,
): Promise<string | null> {
  for (const candidate of ["package.json", "Cargo.toml", "pyproject.toml"]) {
    try {
      const content = await ctx.workspace.readFile(candidate);
      if (candidate === "package.json") {
        const parsed = JSON.parse(content) as { name?: string };
        if (parsed.name) return `${parsed.name} (npm)`;
      } else {
        const match = content.match(/^name\s*=\s*["']([^"']+)["']/m);
        if (match?.[1]) return `${match[1]} (${candidate})`;
      }
    } catch {
      // File missing or workspace:read revoked — continue cleanly
    }
  }
  return null;
}

const workspaceStatsExtension: SutraExtensionModule = {
  async activate(ctx: ExtensionActivationContext) {
    const refreshSummary = async (notify: boolean) => {
      const wsRoot = ctx.workspace.getWorkspaceRoot();
      const activeDoc = ctx.editor.getActiveDocument();
      const metrics: ExtensionPanelMetric[] = [
        {
          label: "Workspace",
          value: wsRoot ? wsRoot.replace(/\\/g, "/").split("/").pop() || wsRoot : "None",
        },
        {
          label: "Active File",
          value: activeDoc ? `${activeDoc.name} (${activeDoc.language})` : "None",
        },
        {
          label: "Lines",
          value: activeDoc ? String(activeDoc.lineCount) : "0",
        },
      ];

      if (wsRoot && ctx.grantedPermissions.includes("workspace:read")) {
        const manifestName = await tryReadManifestName(ctx);
        if (manifestName) {
          metrics.push({ label: "Project Manifest", value: manifestName });
        }
      }

      if (ctx.grantedPermissions.includes("panels:contribute")) {
        ctx.panels.setPanelContent("sutra.stats.panel", {
          heading: "Workspace Summary",
          summary: wsRoot
            ? "Collected safely through capability-gated @sutra/plugin-api."
            : "Open a workspace folder to inspect project manifest metadata.",
          metrics,
        });
      }

      if (ctx.grantedPermissions.includes("output:log")) {
        ctx.output.appendLine(
          `[sutra.workspace-stats] Summary refreshed (${metrics.map((m) => `${m.label}=${m.value}`).join(", ")})`,
        );
      }

      if (notify && ctx.grantedPermissions.includes("notifications:show")) {
        ctx.notifications.showInfo(
          `Workspace Summary updated (${activeDoc ? activeDoc.name : "no active file"}).`,
        );
      }
    };

    if (ctx.grantedPermissions.includes("commands:register")) {
      const sub = ctx.commands.registerCommand("sutra.stats.summarize", async () => {
        await refreshSummary(true);
      });
      ctx.subscriptions.push(sub);
    }

    await refreshSummary(false);
  },

  deactivate() {
    // Disposables cleaned up by SUTRA ExtensionHost automatically
  },
};

export default workspaceStatsExtension;
