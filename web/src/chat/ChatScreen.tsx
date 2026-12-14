import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { appStore, findModel, focusWanted, navigate, refreshModels, requestFocus, useLive, type Layout } from '../lib/app';
import { describeError } from '../lib/api';
import { tokens } from '../lib/format';
import { useStore } from '../lib/store';
import { IconMenu, IconModels, IconPlus, IconSettings, LotusMark, Strings } from '../ui/icons';
import { Banner, Dialog, ErrorBanner, FitBadge, ModelLabel, Skeleton, toast } from '../ui/primitives';
import { Composer } from './Composer';
import { ConversationList } from './ConversationList';
import { AssistantMessage, UserMessage } from './Message';
import { ModelMenu, ModelPicker, PresetMenu, PresetPicker, ToolSetMenu, ToolSetPicker, useToolSets } from './Pickers';
import {
  DRAFT_ID,
  changeConversation,
  chatStore,
  dismissError,
  dismissTrim,
  editAndResend,
  loadConversation,
  regenerate,
  retryTurn,
  sendMessage,
  setThink,
  stopTurn,
  type ConvState,
  type ConversationChange,
} from './chatStore';

const EXAMPLES: { title: string; prompt: string }[] = [
  {
    title: 'Look around the workspace',
    prompt: 'List the files in my workspace folder and say in one line what each of them is.',
  },
  {
    title: 'Check the machine',
    prompt: 'How much GPU memory is free right now, and which models are loaded?',
  },
  {
    title: 'Write a small script',
    prompt: 'Write a PowerShell one-liner that lists the ten largest files under a folder, with sizes in MB.',
  },
  {
    title: 'Explain something',
    prompt: 'Explain what a KV cache is in a language model and why a longer context needs more memory.',
  },
];

/** Offered in place of the script example when the conversation may start applications. */
const APP_EXAMPLE = {
  title: 'Open an app',
  prompt: 'Open Firefox at example.org.',
};

export function ChatScreen({ id, layout, phone }: { id: string | null; layout: Layout; phone: boolean }) {
  const activeId = id ?? DRAFT_ID;
  const conv = useStore(chatStore, (s) => s.convs[activeId]) as ConvState | undefined;
  const draft = useStore(chatStore, (s) => s.draft);
  const think = useStore(chatStore, (s) => s.think[activeId]);
  const models = useStore(appStore, (s) => s.models);
  const modelsError = useStore(appStore, (s) => s.modelsError);
  const [drawer, setDrawer] = useState(false);
  const [options, setOptions] = useState(false);
  const [away, setAway] = useState(false);
  const jump = useRef<(() => void) | null>(null);
  const compact = layout === 'compact';
  useLive(6000);

  useEffect(() => {
    if (activeId === DRAFT_ID) return;
    const current = chatStore.get().convs[activeId];
    if (!current?.loaded && !current?.loading) void loadConversation(activeId);
  }, [activeId]);

  useEffect(() => {
    setDrawer(false);
  }, [activeId, compact]);

  useEffect(() => {
    if (!compact) return;
    // The search box lives in the drawer here: open it so the box can take the focus.
    const open = (event: Event) => {
      if ((event as CustomEvent<string>).detail === 'search') setDrawer(true);
    };
    if (focusWanted('search')) setDrawer(true);
    window.addEventListener('saraswati:focus', open);
    return () => window.removeEventListener('saraswati:focus', open);
  }, [compact]);

  const settings = activeId === DRAFT_ID ? draft : (conv?.conversation ?? null);
  const modelName = settings?.model ?? models?.default_model ?? null;
  const model = findModel(models, modelName);
  const running = Boolean(conv?.running);
  const appsOn = useToolSets(settings?.tool_set ?? null, false).isOn('apps');
  const busy = running || Boolean(conv?.remoteRunning);

  const change = useCallback(
    (update: ConversationChange) => {
      changeConversation(activeId, update).catch((error: unknown) =>
        toast(`Could not save the change. ${describeError(error)}`, 'bad'),
      );
    },
    [activeId],
  );

  // Esc stops the reply, unless a menu or dialog has already used the key.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      const current = chatStore.get().convs[activeId];
      if (drawer) {
        event.preventDefault();
        setDrawer(false);
      } else if (current && (current.running || current.remoteRunning) && !current.stopping) {
        event.preventDefault();
        void stopTurn(activeId);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [activeId, drawer]);

  const send = useCallback(
    (text: string, images: string[]) => {
      sendMessage(activeId, text, images)
        .then((target) => {
          if (target !== activeId) navigate('chat', target);
        })
        .catch((error: unknown) => {
          toast(`The message was not sent. ${describeError(error)}`, 'bad');
          window.dispatchEvent(new CustomEvent('saraswati:fill-composer', { detail: text }));
        });
    },
    [activeId],
  );

  const onEdit = useCallback(
    (seq: number, text: string, images: string[]) => editAndResend(activeId, seq, text, images),
    [activeId],
  );
  const onRegenerate = useCallback(() => regenerate(activeId), [activeId]);

  const disabledReason =
    models && models.installed.length === 0
      ? 'No model is installed yet. Pull one on the Models screen.'
      : conv?.remoteRunning
        ? 'A reply is being generated'
        : null;

  const list = (
    <ConversationList
      activeId={id}
      onOpen={(next) => {
        navigate('chat', next);
        // Also when it is the conversation already open: the panel has done its job.
        setDrawer(false);
        requestFocus('composer');
      }}
      onNew={() => {
        navigate('chat', null);
        setDrawer(false);
        requestFocus('composer');
      }}
      onDeleted={(deleted) => {
        if (deleted === id) navigate('chat', null);
      }}
    />
  );

  const title = activeId === DRAFT_ID ? 'New chat' : (conv?.conversation?.title ?? '');

  return (
    <div className="chat" data-testid="chat-screen">
      {!compact && list}
      {compact && drawer && (
        <div className="drawer-scrim" onPointerDown={(event) => event.target === event.currentTarget && setDrawer(false)}>
          <div className="drawer">{list}</div>
        </div>
      )}

      <section className="thread" aria-label="Conversation">
        <header className="thread-head">
          {compact && (
            <button
              type="button"
              className="btn btn-quiet btn-icon"
              aria-label="Show conversations"
              data-testid="open-list"
              onClick={() => setDrawer(true)}
            >
              <IconMenu />
            </button>
          )}
          {!compact && (
            <h1 className="thread-title truncate" data-testid="thread-title" title={title}>
              {title || <Skeleton width="12rem" />}
            </h1>
          )}
          {phone && (
            <button
              type="button"
              className="btn pickbtn options-button"
              aria-haspopup="dialog"
              aria-expanded={options}
              disabled={busy}
              data-testid="options-button"
              title="Model, system prompt and tools for this conversation"
              onClick={() => setOptions(true)}
            >
              <IconModels small />
              <span className="truncate" data-testid="model-current">
                {modelName ?? (models ? 'No model' : 'Loading models')}
              </span>
              <ModelLabel label={model?.label} />
              <IconSettings small />
            </button>
          )}
          <div className="thread-controls">
            {!phone && (
              <>
            <ModelPicker
              value={modelName}
              onChange={(name) => change({ model: name })}
              think={think}
              onThink={(value) => setThink(activeId, value)}
              disabled={busy}
              compact={layout !== 'wide'}
            />
            <PresetPicker
              value={settings?.system_prompt ?? null}
              onChange={(prompt) => change({ system_prompt: prompt })}
              disabled={busy}
              compact={layout !== 'wide'}
            />
            <ToolSetPicker
              value={settings?.tool_set ?? null}
              onChange={(sets) => change({ tool_set: sets })}
              disabled={busy}
              modelHasTools={model ? model.tools : true}
              compact={layout !== 'wide'}
            />
              </>
            )}
            {compact && (
              <button
                type="button"
                className="btn btn-quiet btn-icon"
                aria-label="New chat"
                data-testid="new-chat-compact"
                onClick={() => {
                  navigate('chat', null);
                  requestFocus('composer');
                }}
              >
                <IconPlus />
              </button>
            )}
          </div>
        </header>

        {phone && options && (
          <Dialog
            title="Conversation options"
            sheet
            testId="options-sheet"
            onClose={() => setOptions(false)}
            actions={
              <button type="button" className="btn btn-primary" onClick={() => setOptions(false)} data-testid="options-done">
                Done
              </button>
            }
          >
            <div className="options-sheet">
              <section aria-label="Model">
                <ModelMenu
                  value={modelName}
                  onChange={(name) => change({ model: name })}
                  think={think}
                  onThink={(value) => setThink(activeId, value)}
                  onDone={() => undefined}
                />
              </section>
              <section aria-label="System prompt">
                <PresetMenu
                  value={settings?.system_prompt ?? null}
                  onChange={(prompt) => change({ system_prompt: prompt })}
                  onDone={() => undefined}
                />
              </section>
              <section aria-label="Tools">
                <ToolSetMenu
                  value={settings?.tool_set ?? null}
                  onChange={(sets) => change({ tool_set: sets })}
                  modelHasTools={model ? model.tools : true}
                />
              </section>
            </div>
          </Dialog>
        )}

        <ThreadBody
          key={activeId}
          conversationId={activeId}
          conv={conv}
          onEdit={onEdit}
          onRegenerate={onRegenerate}
          onAway={setAway}
          jump={jump}
          emptyState={
            <EmptyState
              modelName={modelName}
              appsOn={appsOn}
              modelsError={modelsError}
              noModels={Boolean(models && models.installed.length === 0)}
              runtimeDown={Boolean(models && !models.runtime_reachable)}
            />
          }
        />

        <footer className="thread-foot">
          <div className="thread-column">
            {conv?.trimmed && (
              <Banner
                kind="warn"
                testId="context-trimmed"
                actions={
                  <button type="button" className="btn btn-sm btn-quiet" onClick={() => dismissTrim(activeId)}>
                    Dismiss
                  </button>
                }
              >
                <strong>Older messages were left out to fit the context window.</strong>{' '}
                {conv.trimmed.dropped_messages > 0 &&
                  `${conv.trimmed.dropped_messages} earlier ${conv.trimmed.dropped_messages === 1 ? 'message was' : 'messages were'} not sent to the model. `}
                {conv.trimmed.shortened_results > 0 &&
                  `${conv.trimmed.shortened_results} tool ${conv.trimmed.shortened_results === 1 ? 'result was' : 'results were'} shortened. `}
                The prompt is now about {tokens(conv.trimmed.estimated_tokens)} of {tokens(conv.trimmed.num_ctx)} tokens.
                Nothing was deleted; a larger context can be set on the Models screen.
              </Banner>
            )}
            {conv?.error && (
              <Banner
                kind="bad"
                testId="turn-error"
                actions={
                  <>
                    <button type="button" className="btn btn-sm" onClick={() => retryTurn(activeId)} data-testid="retry">
                      Try again
                    </button>
                    <button type="button" className="btn btn-sm btn-quiet" onClick={() => dismissError(activeId)}>
                      Dismiss
                    </button>
                  </>
                }
              >
                <strong>The reply did not finish.</strong> {conv.error.message}
              </Banner>
            )}
            {conv?.remoteRunning && !running && (
              <Banner
                kind="info"
                actions={
                  <button type="button" className="btn btn-sm" disabled={conv.stopping} onClick={() => void stopTurn(activeId)}>
                    {conv.stopping ? 'Stopping' : 'Stop'}
                  </button>
                }
              >
                A reply is still being generated from before this page was opened. It shows up here as each part is
                stored.
              </Banner>
            )}
            <Composer
              conversationId={activeId}
              running={running}
              stopping={Boolean(conv?.stopping)}
              vision={Boolean(model?.vision)}
              disabledReason={disabledReason}
              onSend={send}
              showJump={away}
              onJump={() => jump.current?.()}
              onStop={() => void stopTurn(activeId)}
            />
          </div>
        </footer>
      </section>
    </div>
  );
}

// --- thread body ----------------------------------------------------------------------------------

function ThreadBody(props: {
  conversationId: string;
  conv: ConvState | undefined;
  onEdit: (seq: number, text: string, images: string[]) => void;
  onRegenerate: () => void;
  emptyState: ReactNode;
  /** Told when the reader has scrolled well away from the newest message. */
  onAway: (away: boolean) => void;
  jump: RefObject<(() => void) | null>;
}) {
  const { conv, conversationId } = props;
  const models = useStore(appStore, (s) => s.models);
  const scroller = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const { onAway, jump } = props;

  // The composer holds the "jump to latest" button; this is what it calls.
  useEffect(() => {
    jump.current = () => {
      const el = scroller.current;
      if (!el) return;
      stick.current = true;
      el.scrollTo({ top: el.scrollHeight, behavior: 'smooth' });
    };
    return () => {
      jump.current = null;
      onAway(false);
    };
  }, [jump, onAway]);

  const messages = conv?.messages ?? [];
  const last = messages[messages.length - 1];
  const tail = `${messages.length}:${last?.content.length ?? 0}:${last?.thinking.length ?? 0}:${last?.tools.map((t) => t.state).join()}:${conv?.awaitingToken}`;

  // Follow the reply while the reader is at the bottom; leave them alone once they scroll up.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [tail]);

  const onScroll = () => {
    const el = scroller.current;
    if (!el) return;
    const distance = el.scrollHeight - el.scrollTop - el.clientHeight;
    stick.current = distance < 48;
    onAway(distance > 240);
  };

  const isDraft = conversationId === DRAFT_ID;
  const loading = !isDraft && (!conv || (!conv.loaded && !conv.loadError));
  const busy = Boolean(conv?.running || conv?.remoteRunning);

  return (
    <div className="thread-scroll" ref={scroller} onScroll={onScroll} data-testid="thread">
      <div className="thread-column">
        {loading && (
          <div className="thread-skeleton" aria-busy="true" aria-label="Loading conversation">
            <div className="msg msg-user">
              <Skeleton width="16rem" height="2.25rem" />
            </div>
            <div className="stack">
              <Skeleton width="92%" />
              <Skeleton width="78%" />
              <Skeleton width="85%" />
              <Skeleton width="40%" />
            </div>
          </div>
        )}
        {conv?.loadError && (
          <ErrorBanner
            message={`This conversation could not be opened. ${conv.loadError}`}
            onRetry={() => void loadConversation(conversationId)}
          />
        )}
        {!loading && !conv?.loadError && messages.length === 0 && !busy && props.emptyState}

        {messages.map((message, index) => {
          if (message.role === 'user') {
            return <UserMessage key={message.key} message={message} canEdit={!busy} onEdit={props.onEdit} />;
          }
          const next = messages[index + 1];
          return (
            <AssistantMessage
              key={message.key}
              message={message}
              conversationId={conversationId}
              info={findModel(models, message.model)}
              last={index === messages.length - 1}
              intermediate={Boolean(next && next.role === 'assistant') || (busy && index === messages.length - 1 && message.tools.length > 0)}
              busy={busy}
              onRegenerate={props.onRegenerate}
            />
          );
        })}

        {conv?.running && conv.awaitingToken && !messages.some((m) => m.tools.some((t) => t.state === 'waiting')) && (
          <Waiting model={conv.liveModel} since={conv.startedAt} firstStep={!last || last.role === 'user'} />
        )}
      </div>
    </div>
  );
}

function Waiting({ model, since, firstStep }: { model: string | null; since: number | null; firstStep: boolean }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, []);
  const seconds = since ? Math.max(0, Math.floor((now - since) / 1000)) : 0;
  return (
    <div className="waiting" role="status" data-testid="waiting">
      <span className="ripple" aria-hidden="true" />
      <span>
        {firstStep ? `Waiting for ${model ?? 'the model'}` : 'Reading the result'}
        {seconds >= 3 && firstStep ? '. A model that is not loaded yet takes a few seconds to start' : ''}
      </span>
      <span className="muted num">{seconds} s</span>
    </div>
  );
}

// --- empty state ----------------------------------------------------------------------------------

function EmptyState(props: {
  modelName: string | null;
  /** The "apps" tool set is on for this conversation, so an example may ask to open one. */
  appsOn: boolean;
  modelsError: string | null;
  noModels: boolean;
  runtimeDown: boolean;
}) {
  const models = useStore(appStore, (s) => s.models);
  const model = findModel(models, props.modelName);
  return (
    <div className="empty" data-testid="empty-chat">
      <LotusMark className="empty-mark" />
      <h2 className="empty-title">Ask, and learn.</h2>
      <Strings className="empty-strings" />
      {props.modelsError && !models ? (
        <ErrorBanner message={`The model list could not be loaded. ${props.modelsError}`} onRetry={() => void refreshModels()} />
      ) : props.runtimeDown ? (
        <Banner kind="warn">
          Ollama is not answering, so no model can reply. Start it with <code>saraswati runtime start</code>, then reload
          this page.
        </Banner>
      ) : props.noModels ? (
        <Banner
          kind="info"
          actions={
            <button type="button" className="btn btn-sm" onClick={() => navigate('models')}>
              Open Models
            </button>
          }
        >
          No model is installed yet. The Models screen lists the ones that fit this machine.
        </Banner>
      ) : (
        <p className="empty-sub">
          {model ? (
            <>
              Replies come from <span className="mono">{model.name}</span> <ModelLabel label={model.label} />{' '}
              <FitBadge fit={model.fit} /> running on this computer. Nothing leaves it.
            </>
          ) : models ? (
            'Choose a model above to begin.'
          ) : (
            <Skeleton width="20rem" />
          )}
        </p>
      )}
      <div className="examples">
        {(props.appsOn ? [...EXAMPLES.slice(0, 2), APP_EXAMPLE, ...EXAMPLES.slice(3)] : EXAMPLES).map((example) => (
          <button
            key={example.title}
            type="button"
            className="example"
            data-testid="example-prompt"
            onClick={() => window.dispatchEvent(new CustomEvent('saraswati:fill-composer', { detail: example.prompt }))}
          >
            <strong>{example.title}</strong>
            <span>{example.prompt}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
