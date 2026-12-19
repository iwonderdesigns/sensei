import type { Metadata } from "next";
import { Keys, Shell, Shot, Term } from "../components";

export const metadata: Metadata = {
  title: "Agent memory",
  description: "Connect agents to Sensei over MCP, choose which agents get recall instructions, and test memory across sessions.",
};

const agents = [
  ["claude", "~/.claude/CLAUDE.md"],
  ["codex", "~/.codex/AGENTS.md"],
  ["gemini", "~/.gemini/GEMINI.md"],
  ["droid", "~/.factory/AGENTS.md"],
  ["copilot", "~/.copilot/copilot-instructions.md"],
  ["opencode", "~/.config/opencode/AGENTS.md"],
];

export default function MemoryPage() {
  return (
    <Shell current="memory" title="Agent memory">
      <p>
        Tell one agent how you like to work and let another find that preference in a later
        session. Sensei stores memories in your encrypted local catalog and searches by meaning.
        Agents can use different wording to find the same decision.
      </p>

      <h2>1. Connect each agent</h2>
      <p>
        Add a local stdio server to each agent’s Model Context Protocol (MCP) settings.
        Set the command to <code>sensei</code> and pass <code>mcp</code> as its only argument.
        For clients that use <code>mcpServers</code>, merge this entry into the existing configuration.
      </p>
      <pre className="term">{JSON.stringify({
        mcpServers: { "sensei-memory": { command: "sensei", args: ["mcp"] } },
      }, null, 2)}</pre>
      <p>
        Run <code>sensei mcp init</code> in a project to write this configuration for the
        installed agents you choose. It supports Claude Code, Codex, Factory Droid, Kiro,
        Antigravity and OpenCode, and asks whether to configure this project or all
        projects globally. Use <code>--agent</code> to skip the agent picker and{" "}
        <code>--scope project</code> or <code>--scope global</code> to skip the scope prompt.
        It checks both scopes for commands containing <code>sensei</code>, preserves
        correct entries, and repairs incorrect entries in place instead of adding duplicates.
      </p>
      <Term lines={["sensei mcp init", "sensei mcp init --agent codex,claude --scope project"]} />
      <p>
        Restart the client and check that it lists <code>memory_search</code>. If it cannot
        find Sensei, use the full path to the executable. The setup command below edits
        agent instructions only. Each client needs its own MCP connection.
      </p>

      <h2>2. Choose who should look things up</h2>
      <p>
        Preview the instructions, then run setup again to apply them. Each run opens a fresh
        picker of supported agents on your <code>PATH</code>. Check the file beside each name.
        Only checked files change. Unchecking an agent leaves any existing instructions in place.
      </p>
      <Term lines={["sensei memory setup --dry-run", "sensei memory setup"]} />
      <Keys rows={[
        ["↑ ↓", "Move between agents."],
        ["Space", "Check or uncheck the current agent. Clicking a row also toggles it."],
        ["Type", "Filter the list. Hidden selections stay checked."],
        ["Ctrl+U", "Clear the filter to review all selections."],
        ["Enter", "Confirm one or more checked agents."],
        ["Esc", "Cancel without changing files."],
      ]} />
      <p>
        Start a new session. The guidance asks the agent to look up relevant preferences and
        past decisions before asking you to repeat yourself. The agent decides when to search.
      </p>

      <h2>3. Try it across sessions</h2>
      <p>Ask your agent to save a global preference.</p>
      <blockquote>Remember in Sensei that I prefer a one-sentence summary at the top of a pull request.</blockquote>
      <p>
        Start a fresh session and ask “How do I like PR descriptions to begin?” Check the
        tool activity for <code>memory_search</code>. If the agent skips the lookup, ask it
        to search Sensei directly. The first search or save downloads the embedding model
        from Hugging Face, so it needs an internet connection.
      </p>
      <p>
        For project decisions, give the agent a project name and reuse it when searching.
        A search with a project scope includes global memories and that project’s memories.
        Omitting the scope searches only global memories. Results are ranked by similarity.
        Even the closest match can be unrelated.
      </p>

      <h2>Browse saved memories</h2>
      <p>
        Open the <strong>Memory</strong> tab in the workspace to see the 10 most recently updated
        memories, with the selected memory&apos;s scope and update time on the right.
      </p>
      <Shot
        src="/memory/list.png"
        alt="The Memory tab listing five saved memories, with a global preference selected"
        caption="Recently updated memories. Global memories have no project scope."
      />
      <Keys rows={[
        ["/", "Filter all saved memories by text or project scope. Every word must match, ignoring case."],
        ["↑ ↓", "Browse the list, also while filtering."],
        ["Enter", "Keep the filter and return to the list."],
        ["Esc", "Clear the filter."],
        ["PgUp PgDn", "Scroll a long memory."],
        ["r", "Refresh the list."],
      ]} />
      <p>The CLI uses the same filter and shows the newest first.</p>
      <Term lines={["sensei memory search", "sensei memory search sensei shortcuts"]} />

      <h2>Configure specific agents</h2>
      <p>
        For scripts or agents missing from the picker, name the agents directly or specify
        one Markdown file. Both options bypass detection.
      </p>
      <Term lines={[
        "sensei memory setup --agent codex,claude",
        "sensei memory setup --file ./AGENTS.md --dry-run",
      ]} />
      <table>
        <thead><tr><th>agent</th><th>default instructions file</th></tr></thead>
        <tbody>
          {agents.map(([name, path]) => (
            <tr key={name}><td><code>{name}</code></td><td><code>{path}</code></td></tr>
          ))}
        </tbody>
      </table>

      <h2>Control what gets saved</h2>
      <p>
        By default, agents can remember durable preferences, recurring workflows and
        project decisions without a separate request. Clear corrections and repeated
        choices can guide saves and updates. Agents should skip sensitive details and
        one-off requests, and delete memories only when asked.
      </p>
      <Term lines={[
        { c: "Require explicit requests for all memory changes" },
        "sensei memory setup --agent codex --no-auto-save",
        { c: "Restore proactive saving and updates" },
        "sensei memory setup --agent codex",
      ]} />
      <p>
        Setup replaces the section between <code>&lt;!-- sensei-memory:start --&gt;</code> and{" "}
        <code>&lt;!-- sensei-memory:end --&gt;</code>. Delete that section including both markers to remove the
        guidance. This leaves saved memories and the MCP connection intact.
      </p>
      <p>
        These instructions guide agent behavior. Any connected client with tool access can
        read and change memories. Project scopes filter searches and provide no access control.
        Sensei computes embeddings locally, but matching text goes to the requesting client
        and may reach its model provider. Keep credentials out of memories.
      </p>
    </Shell>
  );
}
