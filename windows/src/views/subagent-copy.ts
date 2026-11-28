import { subagentName, type Subagent } from "../core/state.ts";
import { tIsland } from "../core/i18n.ts";

/** A subagent's request, using a separate copy when its type is unknown. */
export function subagentRequestWords(agent: Subagent, question: boolean, what: string): string {
  const key = agent.type
    ? question ? "island.status.subagentAsks" : "island.status.subagentNeedsPermission"
    : question ? "island.status.subagentAsksUntyped" : "island.status.subagentNeedsPermissionUntyped";
  return tIsland(key, {
    name: subagentName(agent),
    ...(agent.type ? { kind: tIsland("island.status.subagentKind", { kind: agent.type }) } : {}),
    what,
  });
}
