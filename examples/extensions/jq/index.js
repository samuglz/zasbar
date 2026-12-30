import { list, copy, action, memory, run, t } from "zasbar";

// Type JSON to see it formatted. "Keep" remembers it for a few minutes.
export async function format(query) {
  const text = query.trim() || memory.get("last");
  if (!text) return list([{ title: t("Type or paste some JSON") }]);

  const { code, stdout, stderr } = await run("jq", ["."], { input: text });
  if (code !== 0) return list([{ title: t("Not valid JSON"), detail: stderr.trim() }]);

  return list(stdout.trimEnd().split(/\r?\n/).map(line => ({
    title: line,
    actions: [
      copy(stdout),
      action(t("Keep for 5 minutes"), () => { memory.set("last", text, { minutes: 5 }); }),
    ],
  })));
}
