// Helper for acceptance check 7: runs one turn through the HTTP API and answers the approval
// request the way a person would on the approval card.
//
//   node scripts/accept-approve.mjs <port> <token> <allow|deny> <prompt>
//
// Prints one JSON object: whether an approval was requested, the id that was answered, the
// tool events seen, and the final text. Exit status 0 when the turn finished.
const [port, token, decision, prompt] = process.argv.slice(2);
const base = `http://127.0.0.1:${port}/api`;
const headers = { Authorization: `Bearer ${token}`, "Content-Type": "application/json" };

const post = async (path, body) => {
  const response = await fetch(base + path, { method: "POST", headers, body: JSON.stringify(body) });
  if (!response.ok) throw new Error(`${path}: HTTP ${response.status} ${await response.text()}`);
  return response;
};

const conversation = await (await post("/conversations", { tool_set: "files" })).json();
const response = await post(`/conversations/${conversation.id}/turn`, { text: prompt, think: false });

const result = { conversation: conversation.id, requested: false, answered: null, wrote_before_answer: null, events: [], text: "" };
const decoder = new TextDecoder();
let buffer = "";
for await (const chunk of response.body) {
  buffer += decoder.decode(chunk, { stream: true });
  let end;
  while ((end = buffer.indexOf("\n\n")) >= 0) {
    const block = buffer.slice(0, end);
    buffer = buffer.slice(end + 2);
    const line = block.split("\n").find(l => l.startsWith("data:"));
    if (!line) continue;
    const event = JSON.parse(line.slice(5));
    if (event.type === "content") result.text += event.text;
    if (["tool_request", "tool_running", "tool_result", "tool_denied", "error"].includes(event.type)) {
      result.events.push({ type: event.type, tool: event.tool, decision: event.decision, decided_by: event.decided_by, needs_approval: event.needs_approval, ok: event.ok });
    }
    if (event.type === "tool_request" && event.needs_approval && !result.answered) {
      result.requested = true;
      // The request is now waiting. Nothing may have happened yet: the caller checks the file
      // system at this moment through the marker below, then the answer is sent.
      if (process.env.ACCEPT_WAIT_FILE) {
        const { existsSync } = await import("node:fs");
        result.wrote_before_answer = existsSync(process.env.ACCEPT_WAIT_FILE);
      }
      await post(`/approvals/${event.call_id}`, { allow: decision === "allow", always: false });
      result.answered = event.call_id;
    }
  }
}
console.log(JSON.stringify(result));
