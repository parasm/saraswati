import { memo, useEffect, useRef, useState } from 'react';
import { dataUrl, ms, rate, tokens } from '../lib/format';
import type { InstalledModel, ReplyStats } from '../lib/types';
import { IconBrain, IconChevronRight, IconEdit, IconRefresh } from '../ui/icons';
import { CopyButton, ModelLabel } from '../ui/primitives';
import { Markdown } from './Markdown';
import { ToolCard } from './ToolCard';
import type { ViewMessage } from './chatStore';

// --- user ---------------------------------------------------------------------------------------

export const UserMessage = memo(function UserMessage(props: {
  message: ViewMessage;
  canEdit: boolean;
  onEdit: (seq: number, text: string, images: string[]) => void;
}) {
  const { message } = props;
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(message.content);
  const area = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (editing && area.current) {
      const el = area.current;
      el.focus();
      el.setSelectionRange(el.value.length, el.value.length);
    }
  }, [editing]);

  const save = () => {
    const text = draft.trim();
    if (!text || message.seq == null) return;
    setEditing(false);
    props.onEdit(message.seq, text, message.images);
  };

  return (
    <div className="msg msg-user" data-testid="user-message">
      <div className="msg-user-bubble">
        {message.images.length > 0 && (
          <div className="msg-images">
            {message.images.map((image, index) => (
              <img key={index} src={dataUrl(image)} alt={`Attached image ${index + 1}`} />
            ))}
          </div>
        )}
        {editing ? (
          <div className="msg-edit">
            <textarea
              ref={area}
              className="textarea"
              value={draft}
              rows={Math.min(10, Math.max(2, draft.split('\n').length))}
              aria-label="Edit message"
              data-testid="edit-input"
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
                  event.preventDefault();
                  save();
                } else if (event.key === 'Escape') {
                  event.preventDefault();
                  event.stopPropagation();
                  setEditing(false);
                  setDraft(message.content);
                }
              }}
            />
            <div className="row">
              <span className="hint grow">Everything after this message is replaced.</span>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => {
                  setEditing(false);
                  setDraft(message.content);
                }}
              >
                Cancel
              </button>
              <button type="button" className="btn btn-sm btn-primary" disabled={!draft.trim()} onClick={save} data-testid="edit-send">
                Send
              </button>
            </div>
          </div>
        ) : (
          <div className="msg-user-text">{message.content}</div>
        )}
      </div>
      {!editing && (
        <div className="msg-actions">
          <CopyButton text={message.content} />
          {props.canEdit && message.seq != null && (
            <button
              type="button"
              className="btn btn-sm btn-quiet"
              data-testid="edit-message"
              onClick={() => {
                setDraft(message.content);
                setEditing(true);
              }}
            >
              <IconEdit small />
              Edit
            </button>
          )}
        </div>
      )}
    </div>
  );
});

// --- thinking -------------------------------------------------------------------------------------

function Thinking({ text, active }: { text: string; active: boolean }) {
  // Open while the model is thinking; folds itself when the answer starts, unless the reader
  // opened or closed it by hand.
  const [choice, setChoice] = useState<boolean | null>(null);
  const open = choice ?? active;
  const body = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (active && open && body.current) body.current.scrollTop = body.current.scrollHeight;
  }, [text, active, open]);

  const words = text.trim() ? text.trim().split(/\s+/).length : 0;
  return (
    <div className={`thinking${active ? ' thinking-active' : ''}`} data-testid="thinking">
      <button type="button" className="thinking-head" aria-expanded={open} onClick={() => setChoice(!open)}>
        <IconBrain small />
        <span>{active ? 'Thinking' : 'Thought'}</span>
        {active ? (
          <span className="ellipsis" aria-hidden="true">
            <i />
            <i />
            <i />
          </span>
        ) : (
          <span className="muted">{words.toLocaleString('en-US')} words</span>
        )}
        <IconChevronRight small className={`toolcard-chevron${open ? ' open' : ''}`} />
      </button>
      {open && (
        <div className="thinking-body" ref={body}>
          {text}
        </div>
      )}
    </div>
  );
}

// --- stats ----------------------------------------------------------------------------------------

export function StatsLine({ stats, model, info }: { stats: ReplyStats; model?: string | null; info: InstalledModel | null }) {
  const used = stats.context_used ?? null;
  const limit = stats.context_limit ?? null;
  const share = used != null && limit ? Math.min(100, (used / limit) * 100) : null;
  return (
    <div className="stats num" data-testid="reply-stats">
      {model && (
        <span className="stats-model" data-testid="reply-model" title={info?.title ?? undefined}>
          {model}
          <ModelLabel label={info?.label} />
        </span>
      )}
      {stats.cancelled ? (
        <span data-testid="reply-stopped">Stopped before it finished</span>
      ) : (
        <>
          {stats.ttft_ms != null && (
            <span title="Time to first token">
              first token <b>{ms(stats.ttft_ms)}</b>
            </span>
          )}
          {stats.tokens_per_sec != null && (
            <span title="Generation speed">
              <b>{rate(stats.tokens_per_sec)}</b> tokens/s
            </span>
          )}
          {used != null && limit != null && (
            <span className="stats-context" title="Context used by this reply's prompt and answer">
              context <b>{tokens(used)}</b> of {tokens(limit)}
              <span className="stats-meter" aria-hidden="true">
                <span
                  className={share != null && share > 85 ? 'bad' : share != null && share > 65 ? 'warn' : ''}
                  style={{ width: `${Math.max(share ?? 0, 2)}%` }}
                />
              </span>
            </span>
          )}
          {stats.done_reason === 'length' && <span className="stats-warn">cut off at the length limit</span>}
        </>
      )}
    </div>
  );
}

// --- assistant ------------------------------------------------------------------------------------

export const AssistantMessage = memo(function AssistantMessage(props: {
  message: ViewMessage;
  conversationId: string;
  info: InstalledModel | null;
  /** The last reply of the conversation: it can be regenerated. */
  last: boolean;
  /** Another reply follows in the same turn (this one only called tools). */
  intermediate: boolean;
  busy: boolean;
  onRegenerate: () => void;
}) {
  const { message } = props;
  const thinkingActive = Boolean(message.streaming) && !message.thinkingDone;
  const showStats = message.stats && !message.streaming && !(props.intermediate && !message.content.trim());
  return (
    <div className="msg msg-assistant" data-testid="assistant-message" data-streaming={message.streaming ? 'true' : 'false'}>
      {message.thinking && <Thinking text={message.thinking} active={thinkingActive} />}
      {message.content && (
        <div data-testid="assistant-text">
          <Markdown source={message.content} streaming={message.streaming} />
        </div>
      )}
      {!message.streaming && !message.content.trim() && message.tools.length === 0 && message.stats && !message.stats.cancelled && (
        <p className="msg-empty" data-testid="empty-answer">
          The model finished without writing an answer. Regenerate, or ask it to say what it did.
        </p>
      )}
      {message.tools.map((tool) => (
        <ToolCard key={tool.id} tool={tool} conversationId={props.conversationId} />
      ))}
      {showStats && message.stats && (
        <div className="msg-foot">
          <StatsLine stats={message.stats} model={message.model} info={props.info} />
          <div className="msg-actions msg-actions-inline">
            {message.content && <CopyButton text={message.content} />}
            {props.last && !props.busy && (
              <button type="button" className="btn btn-sm btn-quiet" onClick={props.onRegenerate} data-testid="regenerate">
                <IconRefresh small />
                Regenerate
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  );
});
