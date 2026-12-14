// Conversations and running turns. This lives outside React so a reply keeps streaming while
// another screen is open, and so the chat screen can be torn down and rebuilt without losing it.

import { api, ApiError, describeError, stream } from '../lib/api';
import { createStore } from '../lib/store';
import type {
  AgentEvent,
  AuditEntry,
  Conversation,
  ConversationDetail,
  PendingApproval,
  ReplyStats,
  StoredMessage,
  Tier,
  ToolInfo,
  ToolsResponse,
} from '../lib/types';

export type ToolState = 'requested' | 'waiting' | 'running' | 'done' | 'denied';

export interface ToolView {
  id: string;
  name: string;
  arguments: unknown;
  state: ToolState;
  tier?: Tier | string;
  /** Why the permission layer put the call in its tier. */
  reason?: string;
  ok?: boolean;
  summary?: string;
  content?: string;
  /** `denied`, `refused`, `timeout`, `invalid`, `unknown`, `repeated` or `interrupted`. */
  decision?: string;
  decidedBy?: string;
  denyReason?: string;
  /** When an unanswered approval request counts as "deny" (ms since the epoch). */
  expiresAt?: number;
  /** An answer to the approval request is on its way to the server. */
  answering?: boolean;
  answerError?: string;
}

export interface ViewMessage {
  key: string;
  id?: string;
  seq?: number;
  role: 'user' | 'assistant';
  content: string;
  thinking: string;
  images: string[];
  model?: string | null;
  stats?: ReplyStats | null;
  tools: ToolView[];
  /** Still receiving text. */
  streaming?: boolean;
  /** Thinking has ended and the answer has started (used to fold the thinking block). */
  thinkingDone?: boolean;
}

export interface TrimNotice {
  dropped_messages: number;
  shortened_results: number;
  estimated_tokens: number;
  num_ctx: number;
}

export interface TurnRequest {
  text: string;
  images: string[];
  edit_seq?: number;
  regenerate?: boolean;
}

export interface TurnError {
  message: string;
  /** What "Try again" does. */
  retry: 'regenerate' | 'resend';
}

export interface ConvState {
  id: string;
  conversation: Conversation | null;
  messages: ViewMessage[];
  loaded: boolean;
  loading: boolean;
  loadError: string | null;
  /** A turn started from this page is streaming. */
  running: boolean;
  /** The server is generating, but this page has no stream for it (for example after a reload). */
  remoteRunning: boolean;
  stopping: boolean;
  startedAt: number | null;
  /** No thinking or content has arrived yet for the current step. */
  awaitingToken: boolean;
  liveModel: string | null;
  liveCtx: number | null;
  error: TurnError | null;
  trimmed: TrimNotice | null;
}

export interface Draft {
  model: string | null;
  system_prompt: string | null;
  tool_set: string | null;
}

export interface ChatState {
  list: Conversation[];
  listLoaded: boolean;
  listLoading: boolean;
  listError: string | null;
  search: string;
  convs: Record<string, ConvState>;
  draft: Draft;
  /** Per-conversation thinking preference: true, false, or absent for the model's default. */
  think: Record<string, boolean>;
  /** What the server says about each tool (tier, whether "always allow" is possible). */
  toolInfo: Record<string, ToolInfo>;
  /** Every approval request the server is waiting on, from any page or device. */
  pending: PendingApproval[];
}

const THINK_KEY = 'saraswati.think';
export const DRAFT_ID = 'new';

function loadThink(): Record<string, boolean> {
  try {
    return JSON.parse(localStorage.getItem(THINK_KEY) ?? '{}') as Record<string, boolean>;
  } catch {
    return {};
  }
}

export const chatStore = createStore<ChatState>({
  list: [],
  listLoaded: false,
  listLoading: false,
  listError: null,
  search: '',
  convs: {},
  draft: { model: null, system_prompt: null, tool_set: null },
  think: loadThink(),
  toolInfo: {},
  pending: [],
});

function emptyConv(id: string): ConvState {
  return {
    id,
    conversation: null,
    messages: [],
    loaded: false,
    loading: false,
    loadError: null,
    running: false,
    remoteRunning: false,
    stopping: false,
    startedAt: null,
    awaitingToken: false,
    liveModel: null,
    liveCtx: null,
    error: null,
    trimmed: null,
  };
}

function updateConv(id: string, change: (conv: ConvState) => ConvState): void {
  chatStore.set((state) => {
    const current = state.convs[id] ?? emptyConv(id);
    const next = change(current);
    if (next === current && state.convs[id]) return state;
    return { ...state, convs: { ...state.convs, [id]: next } };
  });
}

function conv(id: string): ConvState {
  return chatStore.get().convs[id] ?? emptyConv(id);
}

// --- view building ------------------------------------------------------------------------------

/** Keeps React keys stable when a streamed message is replaced by its stored copy. */
const keyAlias = new Map<string, string>();
/** What this page saw happen to a tool call; richer than what the history stores. */
const toolMemo = new Map<string, ToolView>();
const controllers = new Map<string, AbortController>();
const lastRequest = new Map<string, TurnRequest>();
let keyCounter = 0;
const nextKey = () => `live-${++keyCounter}`;

let toolsCache: ToolInfo[] | null = null;
async function loadTools(): Promise<ToolInfo[]> {
  if (!toolsCache) {
    try {
      const tools = (await api<ToolsResponse>('/tools')).tools;
      toolsCache = tools;
      chatStore.set((s) => ({ ...s, toolInfo: Object.fromEntries(tools.map((t) => [t.name, t])) }));
    } catch {
      return [];
    }
  }
  return toolsCache;
}
export function forgetToolsCache(): void {
  toolsCache = null;
}

const RESULT_HEADER = /^\[Result of [^\]]*\]\n?/;

function toolFromHistory(
  call: { id: string; name: string; arguments: unknown },
  result: StoredMessage | undefined,
  audit: AuditEntry | undefined,
  pendingState: ToolState | null,
): ToolView {
  const memo = toolMemo.get(call.id);
  if (memo && (memo.state === 'done' || memo.state === 'denied')) {
    return { ...memo, arguments: memo.arguments ?? call.arguments };
  }
  const base: ToolView = { id: call.id, name: call.name, arguments: call.arguments, state: 'done' };
  const text = result?.content ?? '';
  if (audit) {
    base.tier = audit.tier;
    base.decidedBy = audit.decided_by;
    if (audit.decision === 'allowed') {
      if (!result && pendingState) return { ...base, state: 'running' };
      const summary = audit.result_summary ?? undefined;
      return {
        ...base,
        state: 'done',
        summary,
        ok: !(summary ?? '').startsWith('error:'),
        content: text.replace(RESULT_HEADER, ''),
      };
    }
    return {
      ...base,
      state: 'denied',
      decision: audit.result_summary === 'cancelled' ? 'cancelled' : audit.decision,
      denyReason:
        audit.result_summary === 'cancelled'
          ? 'The turn was stopped.'
          : (audit.result_summary ?? (audit.decision === 'denied' ? 'You denied this action.' : text)),
    };
  }
  if (!result) {
    if (pendingState) return { ...base, state: pendingState };
    return { ...base, state: 'denied', decision: 'interrupted', denyReason: 'The turn ended before this call finished.' };
  }
  if (RESULT_HEADER.test(text)) {
    const content = text.replace(RESULT_HEADER, '');
    return { ...base, state: 'done', ok: !content.startsWith('Error:'), content };
  }
  const decision = text.startsWith('Refused') ? 'refused' : text.startsWith('Cancelled') ? 'cancelled' : 'denied';
  return { ...base, state: 'denied', decision, denyReason: text };
}

function buildView(detail: ConversationDetail, audit: AuditEntry[], tools: ToolInfo[]): ViewMessage[] {
  const results = new Map<string, StoredMessage>();
  for (const message of detail.messages) {
    if (message.role === 'tool' && message.tool_call_id) results.set(message.tool_call_id, message);
  }
  const audits = new Map<string, AuditEntry>();
  // Newest first from the API: keep the newest row for each call.
  for (const entry of audit) {
    if (entry.call_id && !audits.has(entry.call_id)) audits.set(entry.call_id, entry);
  }
  const view: ViewMessage[] = [];
  for (const message of detail.messages) {
    if (message.role !== 'user' && message.role !== 'assistant') continue;
    const calls = Array.isArray(message.tool_calls) ? message.tool_calls : [];
    view.push({
      key: keyAlias.get(message.id) ?? message.id,
      id: message.id,
      seq: message.seq,
      role: message.role,
      content: message.content,
      thinking: message.thinking ?? '',
      thinkingDone: true,
      images: Array.isArray(message.images) ? message.images : [],
      model: message.model,
      stats: message.stats,
      tools: calls.map((call) => {
        let pending: ToolState | null = null;
        const asked = detail.pending_approvals?.find((p) => p.call_id === call.id);
        if (detail.running) {
          if (detail.pending_approvals) {
            // The server says which calls are waiting for an answer.
            pending = asked ? 'waiting' : 'running';
          } else {
            // An older server: work it out from the tool's tier.
            const info = tools.find((t) => t.name === call.name);
            pending = info && info.tier === 'ask' && !info.always_allow ? 'waiting' : 'running';
          }
        }
        const view = toolFromHistory(call, results.get(call.id), audits.get(call.id), pending);
        return asked && view.state === 'waiting'
          ? { ...view, reason: asked.reason, tier: view.tier ?? 'ask', expiresAt: asked.expires_at }
          : view;
      }),
    });
  }
  return view;
}

// --- conversation list --------------------------------------------------------------------------

let listRequest = 0;

export async function refreshList(search?: string): Promise<void> {
  const term = search ?? chatStore.get().search;
  const request = ++listRequest;
  chatStore.set((s) => ({ ...s, search: term, listLoading: true }));
  try {
    const query = term.trim() ? `?search=${encodeURIComponent(term.trim())}` : '';
    const { conversations } = await api<{ conversations: Conversation[] }>(`/conversations${query}`);
    if (request !== listRequest) return;
    chatStore.set((s) => ({ ...s, list: conversations, listLoaded: true, listLoading: false, listError: null }));
  } catch (error) {
    if (request !== listRequest) return;
    chatStore.set((s) => ({ ...s, listLoading: false, listLoaded: true, listError: describeError(error) }));
  }
}

export async function renameConversation(id: string, title: string): Promise<void> {
  const updated = await api<Conversation>(`/conversations/${id}`, { method: 'PATCH', body: { title } });
  applyConversation(updated);
}

export async function deleteConversation(id: string): Promise<void> {
  await api(`/conversations/${id}`, { method: 'DELETE' });
  controllers.get(id)?.abort();
  controllers.delete(id);
  chatStore.set((s) => {
    const convs = { ...s.convs };
    delete convs[id];
    return { ...s, convs, list: s.list.filter((c) => c.id !== id) };
  });
}

function applyConversation(updated: Conversation): void {
  chatStore.set((s) => ({
    ...s,
    list: s.list.some((c) => c.id === updated.id)
      ? s.list.map((c) => (c.id === updated.id ? updated : c))
      : [updated, ...s.list],
    convs: s.convs[updated.id]
      ? { ...s.convs, [updated.id]: { ...s.convs[updated.id]!, conversation: updated } }
      : s.convs,
  }));
}

export type ConversationChange = Partial<Pick<Conversation, 'model' | 'system_prompt' | 'tool_set'>>;

/** Changes the model, system prompt or tool sets of a conversation (or of the unsent draft). */
export async function changeConversation(id: string, change: ConversationChange): Promise<void> {
  if (id === DRAFT_ID) {
    chatStore.set((s) => ({ ...s, draft: { ...s.draft, ...change } }));
    return;
  }
  // Show the choice at once; the server copy replaces it when the request returns.
  const before = conv(id).conversation;
  if (before) applyConversation({ ...before, ...change });
  try {
    const body: Record<string, unknown> = { ...change };
    if ('system_prompt' in change) body['system_prompt'] = change.system_prompt ?? null;
    applyConversation(await api<Conversation>(`/conversations/${id}`, { method: 'PATCH', body }));
  } catch (error) {
    if (before) applyConversation(before);
    throw error;
  }
}

export function setThink(id: string, value: boolean | null): void {
  chatStore.set((s) => {
    const think = { ...s.think };
    if (value === null) delete think[id];
    else think[id] = value;
    try {
      localStorage.setItem(THINK_KEY, JSON.stringify(think));
    } catch {
      // not persisted; still applies to this page
    }
    return { ...s, think };
  });
}

// --- loading ------------------------------------------------------------------------------------

const pollers = new Map<string, number>();

export async function loadConversation(id: string, quiet = false): Promise<void> {
  if (id === DRAFT_ID) return;
  if (!quiet) updateConv(id, (c) => ({ ...c, loading: true, loadError: null }));
  try {
    const [detail, audit, tools] = await Promise.all([
      api<ConversationDetail>(`/conversations/${id}`),
      api<{ entries: AuditEntry[] }>(`/audit?conversation=${encodeURIComponent(id)}&limit=2000`).catch(() => ({
        entries: [] as AuditEntry[],
      })),
      loadTools(),
    ]);
    // A turn that started from this page owns the view until it ends.
    if (conv(id).running) {
      updateConv(id, (c) => ({ ...c, conversation: detail.conversation, loading: false }));
      return;
    }
    updateConv(id, (c) => ({
      ...c,
      conversation: detail.conversation,
      messages: buildView(detail, audit.entries, tools),
      loaded: true,
      loading: false,
      loadError: null,
      remoteRunning: detail.running,
      stopping: detail.running ? c.stopping : false,
    }));
    if (detail.running) watchRemote(id);
  } catch (error) {
    updateConv(id, (c) => ({ ...c, loading: false, loadError: describeError(error) }));
    if (error instanceof ApiError && error.status === 404) {
      chatStore.set((s) => ({ ...s, list: s.list.filter((item) => item.id !== id) }));
    }
  }
}

/** The API has no way to rejoin a running turn's stream, so a turn found running is polled. */
function watchRemote(id: string): void {
  if (pollers.has(id)) return;
  const timer = window.setInterval(async () => {
    const current = conv(id);
    if (!current.remoteRunning || current.running) {
      window.clearInterval(timer);
      pollers.delete(id);
      if (!current.running) void refreshList();
      return;
    }
    await loadConversation(id, true);
  }, 1500);
  pollers.set(id, timer);
}

// --- turns --------------------------------------------------------------------------------------

function withStats(stats: ReplyStats, numCtx: number | null): ReplyStats {
  const out: ReplyStats = { ...stats };
  if (out.tokens_per_sec == null && out.completion_tokens && out.eval_ms && out.eval_ms > 0) {
    out.tokens_per_sec = out.completion_tokens / (out.eval_ms / 1000);
  }
  if (out.context_used == null) out.context_used = (out.prompt_tokens ?? 0) + (out.completion_tokens ?? 0);
  if (out.context_limit == null && numCtx) out.context_limit = numCtx;
  return out;
}

function mapLastAssistant(messages: ViewMessage[], change: (m: ViewMessage) => ViewMessage): ViewMessage[] {
  for (let i = messages.length - 1; i >= 0; i--) {
    const message = messages[i]!;
    if (message.role === 'assistant') {
      const next = messages.slice();
      next[i] = change(message);
      return next;
    }
  }
  return messages;
}

function mapTool(messages: ViewMessage[], callId: string, change: (t: ToolView) => ToolView): ViewMessage[] {
  for (let i = messages.length - 1; i >= 0; i--) {
    const message = messages[i]!;
    const index = message.tools.findIndex((t) => t.id === callId);
    if (index !== -1) {
      const tools = message.tools.slice();
      tools[index] = change(tools[index]!);
      toolMemo.set(callId, tools[index]!);
      const next = messages.slice();
      next[i] = { ...message, tools };
      return next;
    }
  }
  return messages;
}

function appendDelta(c: ConvState, thinking: string, content: string): ConvState {
  if (!thinking && !content) return c;
  const last = c.messages[c.messages.length - 1];
  if (last && last.role === 'assistant' && last.streaming) {
    const messages = c.messages.slice();
    messages[messages.length - 1] = {
      ...last,
      thinking: last.thinking + thinking,
      content: last.content + content,
      thinkingDone: last.thinkingDone || content.length > 0,
    };
    return { ...c, messages, awaitingToken: false };
  }
  const message: ViewMessage = {
    key: nextKey(),
    role: 'assistant',
    content,
    thinking,
    thinkingDone: content.length > 0,
    images: [],
    tools: [],
    model: c.liveModel,
    streaming: true,
  };
  return { ...c, messages: [...c.messages, message], awaitingToken: false };
}

function applyEvent(c: ConvState, event: AgentEvent): ConvState {
  switch (event.type) {
    case 'start':
      return { ...c, liveModel: event.model, liveCtx: event.num_ctx };
    case 'context_trimmed':
      return { ...c, trimmed: event };
    case 'thinking':
      return appendDelta(c, event.text, '');
    case 'content':
      return appendDelta(c, '', event.text);
    case 'reply': {
      const stats = withStats(
        {
          ...event.stats,
          tokens_per_sec: event.tokens_per_sec ?? event.stats.tokens_per_sec,
          context_used: event.context_used ?? event.stats.context_used,
          context_limit: event.context_limit ?? event.stats.context_limit,
        },
        c.liveCtx,
      );
      const last = c.messages[c.messages.length - 1];
      if (last && last.role === 'assistant' && last.streaming) {
        keyAlias.set(event.message_id, last.key);
        const messages = c.messages.slice();
        messages[messages.length - 1] = { ...last, id: event.message_id, stats, streaming: false, thinkingDone: true };
        return { ...c, messages, awaitingToken: true };
      }
      // A reply that was only tool calls: no text arrived before it.
      const key = nextKey();
      keyAlias.set(event.message_id, key);
      const message: ViewMessage = {
        key,
        id: event.message_id,
        role: 'assistant',
        content: '',
        thinking: '',
        thinkingDone: true,
        images: [],
        tools: [],
        model: c.liveModel,
        stats,
      };
      return { ...c, messages: [...c.messages, message], awaitingToken: true };
    }
    case 'tool_request': {
      const tool: ToolView = {
        id: event.call_id,
        name: event.tool,
        arguments: event.arguments,
        tier: event.tier,
        reason: event.reason,
        state: event.needs_approval ? 'waiting' : 'requested',
      };
      toolMemo.set(tool.id, tool);
      return {
        ...c,
        messages: mapLastAssistant(c.messages, (m) => ({
          ...m,
          tools: m.tools.some((t) => t.id === tool.id)
            ? m.tools.map((t) => (t.id === tool.id ? tool : t))
            : [...m.tools, tool],
        })),
      };
    }
    case 'tool_running':
      return { ...c, messages: mapTool(c.messages, event.call_id, (t) => ({ ...t, state: 'running', answering: false })) };
    case 'tool_result':
      return {
        ...c,
        messages: mapTool(c.messages, event.call_id, (t) => ({
          ...t,
          state: 'done',
          ok: event.ok,
          summary: event.summary,
          content: event.content,
          answering: false,
        })),
      };
    case 'tool_denied': {
      const known = c.messages.some((m) => m.tools.some((t) => t.id === event.call_id));
      const denial = {
        state: 'denied' as const,
        decision: event.decision,
        decidedBy: event.decided_by,
        denyReason: event.reason,
        answering: false,
      };
      if (known) return { ...c, messages: mapTool(c.messages, event.call_id, (t) => ({ ...t, ...denial })) };
      // Unknown, invalid and repeated calls are turned away before any request event.
      const tool: ToolView = { id: event.call_id, name: event.tool, arguments: undefined, ...denial };
      toolMemo.set(tool.id, tool);
      return { ...c, messages: mapLastAssistant(c.messages, (m) => ({ ...m, tools: [...m.tools, tool] })) };
    }
    case 'error':
      return { ...c, error: { message: event.message, retry: 'regenerate' } };
    case 'done':
      return c;
  }
}

async function runTurn(id: string, request: TurnRequest): Promise<void> {
  lastRequest.set(id, request);
  const controller = new AbortController();
  controllers.set(id, controller);
  const think = chatStore.get().think[id];
  const current = conv(id).conversation;

  // How many of this conversation's messages from the user the server already holds (for an
  // edit: those before the edited one). If that has not grown after a failure, the new message
  // never arrived and "Try again" must send it again.
  const usersBefore = conv(id).messages.filter(
    (m) => m.role === 'user' && m.id && (request.edit_seq == null || (m.seq ?? 0) < request.edit_seq),
  ).length;

  // Deltas arrive faster than the screen needs repainting: collect them and apply about 25 times a second.
  let pendingThinking = '';
  let pendingContent = '';
  let frame = 0;
  const flush = () => {
    frame = 0;
    if (!pendingThinking && !pendingContent) return;
    const thinking = pendingThinking;
    const content = pendingContent;
    pendingThinking = '';
    pendingContent = '';
    updateConv(id, (c) => appendDelta(c, thinking, content));
  };
  const schedule = () => {
    if (frame) return;
    frame = window.setTimeout(flush, document.hidden ? 250 : 40);
  };

  let finished = false;
  let sawStart = false;
  try {
    const body: Record<string, unknown> = { text: request.text, images: request.images };
    if (request.regenerate) body['regenerate'] = true;
    if (request.edit_seq != null) body['edit_seq'] = request.edit_seq;
    if (think !== undefined) body['think'] = think;
    if (current?.model) body['model'] = current.model;
    await stream<AgentEvent>(
      `/conversations/${id}/turn`,
      body,
      (event) => {
        if (event.type === 'start') {
          sawStart = true;
          // The server has named the conversation by now: show the title while the reply streams.
          void refreshTitle(id);
        }
        if (event.type === 'thinking') {
          pendingThinking += event.text;
          schedule();
          return;
        }
        if (event.type === 'content') {
          pendingContent += event.text;
          schedule();
          return;
        }
        window.clearTimeout(frame);
        flush();
        if (event.type === 'done') finished = true;
        updateConv(id, (c) => applyEvent(c, event));
        if (event.type === 'tool_request' && event.needs_approval) void refreshPending();
      },
      controller.signal,
    );
    window.clearTimeout(frame);
    flush();
    if (!finished && !conv(id).error) {
      updateConv(id, (c) => ({
        ...c,
        error: { message: 'The reply stream ended early. What arrived so far is kept.', retry: 'regenerate' },
      }));
    }
  } catch (error) {
    window.clearTimeout(frame);
    flush();
    const aborted = error instanceof DOMException && error.name === 'AbortError';
    if (!aborted) {
      updateConv(id, (c) => ({
        ...c,
        error: { message: describeError(error), retry: sawStart ? 'regenerate' : 'resend' },
      }));
    }
  } finally {
    controllers.delete(id);
    // Deleted while it was running: there is nothing left to tidy up.
    if (!chatStore.get().convs[id]) return;
    const failed = conv(id).error;
    updateConv(id, (c) => ({ ...c, running: false, stopping: false, awaitingToken: false, startedAt: null }));
    // Replace the streamed view with the stored one (sequence numbers, final statistics).
    await loadConversation(id, true);
    if (failed && !request.regenerate) {
      const stored = conv(id).messages;
      const users = stored.filter((m) => m.role === 'user' && m.id);
      const arrived = users.length > usersBefore && users[users.length - 1]?.content === request.text;
      if (!arrived) {
        const editIndex = request.edit_seq == null ? -1 : stored.findIndex((m) => m.seq === request.edit_seq);
        const resend: TurnRequest = { text: request.text, images: request.images };
        if (editIndex !== -1) resend.edit_seq = request.edit_seq;
        lastRequest.set(id, resend);
        updateConv(id, (c) => ({
          ...c,
          error: c.error ? { ...c.error, retry: 'resend' } : c.error,
          // Keep showing the unsent message so it is not lost from view.
          messages: withOptimisticUser(editIndex === -1 ? c.messages : c.messages.slice(0, editIndex), resend),
        }));
      }
    }
    void refreshList();
  }
}

async function refreshTitle(id: string): Promise<void> {
  try {
    const detail = await api<ConversationDetail>(`/conversations/${id}`);
    applyConversation(detail.conversation);
  } catch {
    // The title simply appears when the turn ends instead.
  }
}

function withOptimisticUser(messages: ViewMessage[], request: TurnRequest): ViewMessage[] {
  return [
    ...messages,
    { key: nextKey(), role: 'user', content: request.text, thinking: '', images: request.images, tools: [] },
  ];
}

function beginTurn(id: string, change: (messages: ViewMessage[]) => ViewMessage[]): void {
  // Approval cards need to know which tools may be "always allowed".
  void loadTools();
  updateConv(id, (c) => ({
    ...c,
    messages: change(c.messages),
    running: true,
    stopping: false,
    error: null,
    trimmed: null,
    startedAt: Date.now(),
    awaitingToken: true,
    liveModel: c.conversation?.model ?? null,
  }));
}

/** Sends a message. For the draft, the conversation is created first; its id is returned. */
export async function sendMessage(id: string, text: string, images: string[]): Promise<string> {
  let target = id;
  if (id === DRAFT_ID) {
    const draft = chatStore.get().draft;
    const body: Record<string, unknown> = {};
    if (draft.model) body['model'] = draft.model;
    if (draft.system_prompt) body['system_prompt'] = draft.system_prompt;
    if (draft.tool_set != null) body['tool_set'] = draft.tool_set;
    const created = await api<Conversation>('/conversations', { method: 'POST', body });
    target = created.id;
    const think = chatStore.get().think[DRAFT_ID];
    chatStore.set((s) => ({
      ...s,
      draft: { model: null, system_prompt: null, tool_set: null },
      list: [created, ...s.list],
      convs: { ...s.convs, [created.id]: { ...emptyConv(created.id), conversation: created, loaded: true } },
    }));
    if (think !== undefined) {
      setThink(created.id, think);
      setThink(DRAFT_ID, null);
    }
  }
  const request: TurnRequest = { text, images };
  beginTurn(target, (messages) => withOptimisticUser(messages, request));
  void runTurn(target, request);
  return target;
}

export function regenerate(id: string): void {
  if (conv(id).running) return;
  beginTurn(id, (messages) => {
    let lastUser = -1;
    messages.forEach((m, i) => {
      if (m.role === 'user') lastUser = i;
    });
    return lastUser === -1 ? messages : messages.slice(0, lastUser + 1);
  });
  void runTurn(id, { text: '', images: [], regenerate: true });
}

export function editAndResend(id: string, seq: number, text: string, images: string[]): void {
  if (conv(id).running) return;
  const request: TurnRequest = { text, images, edit_seq: seq };
  beginTurn(id, (messages) => {
    const index = messages.findIndex((m) => m.seq === seq);
    return withOptimisticUser(index === -1 ? messages : messages.slice(0, index), request);
  });
  void runTurn(id, request);
}

export function retryTurn(id: string): void {
  const current = conv(id);
  if (current.running || !current.error) return;
  const request = lastRequest.get(id);
  if (current.error.retry === 'resend' && request && !request.regenerate) {
    beginTurn(id, (messages) => {
      // Drop the unsent copy that was kept on screen; it is added again as the new message.
      let kept = messages.filter((m) => m.id);
      if (request.edit_seq != null) {
        const index = kept.findIndex((m) => m.seq === request.edit_seq);
        if (index !== -1) kept = kept.slice(0, index);
      }
      return withOptimisticUser(kept, request);
    });
    void runTurn(id, request);
    return;
  }
  regenerate(id);
}

export function dismissError(id: string): void {
  updateConv(id, (c) => ({ ...c, error: null }));
}

export function dismissTrim(id: string): void {
  updateConv(id, (c) => ({ ...c, trimmed: null }));
}

export async function stopTurn(id: string): Promise<void> {
  const current = conv(id);
  if (!current.running && !current.remoteRunning) return;
  updateConv(id, (c) => ({ ...c, stopping: true }));
  try {
    await api(`/conversations/${id}/stop`, { method: 'POST', body: {} });
  } catch (error) {
    updateConv(id, (c) => ({
      ...c,
      stopping: false,
      error: { message: `Could not stop the reply. ${describeError(error)}`, retry: 'regenerate' },
    }));
  }
}

export async function answerApproval(id: string, callId: string, allow: boolean, always: boolean): Promise<void> {
  updateConv(id, (c) => ({
    ...c,
    messages: mapTool(c.messages, callId, (t) => ({ ...t, answering: true, answerError: undefined })),
  }));
  try {
    await api(`/approvals/${callId}`, { method: 'POST', body: { allow, always } });
    if (always) forgetToolsCache();
    if (conv(id).remoteRunning) await loadConversation(id, true);
  } catch (error) {
    updateConv(id, (c) => ({
      ...c,
      messages: mapTool(c.messages, callId, (t) => ({ ...t, answering: false, answerError: describeError(error) })),
    }));
  }
}

/**
 * Asks the server which approval requests are waiting. This is what makes a request started on
 * another page or device show up here: the navigation badge counts it, and an open conversation
 * that has one is reloaded so its card appears.
 */
export async function refreshPending(): Promise<void> {
  let pending: PendingApproval[];
  try {
    pending = (await api<{ pending: PendingApproval[] }>('/approvals')).pending;
  } catch {
    return; // an older server, or a hiccup: the cards on this page still work
  }
  const before = chatStore.get().pending;
  const same = before.length === pending.length && before.every((p, i) => p.call_id === pending[i]?.call_id);
  if (!same) chatStore.set((state) => ({ ...state, pending }));
  for (const request of pending) {
    const current = chatStore.get().convs[request.conversation_id];
    if (!current?.loaded) continue;
    const shown = current.messages.some((m) => m.tools.some((t) => t.id === request.call_id));
    if (shown) {
      // The card is on screen: give it the time it expires.
      updateConv(request.conversation_id, (c) => ({
        ...c,
        messages: c.messages.some((m) => m.tools.some((t) => t.id === request.call_id && t.expiresAt == null))
          ? mapTool(c.messages, request.call_id, (t) => ({ ...t, expiresAt: request.expires_at }))
          : c.messages,
      }));
    } else if (!current.running && !current.loading) {
      // Asked for from somewhere else: load the conversation again so the card shows.
      void loadConversation(request.conversation_id, true);
    }
  }
}

/** Tool calls waiting for an answer, on this page or anywhere else (for the navigation badge). */
export function waitingCount(state: ChatState): number {
  const ids = new Set(state.pending.map((p) => p.call_id));
  for (const c of Object.values(state.convs)) {
    for (const m of c.messages) for (const t of m.tools) if (t.state === 'waiting') ids.add(t.id);
  }
  return ids.size;
}

export function conversationWaiting(state: ChatState, id: string): boolean {
  if (state.pending.some((p) => p.conversation_id === id)) return true;
  return Boolean(state.convs[id]?.messages.some((m) => m.tools.some((t) => t.state === 'waiting')));
}
