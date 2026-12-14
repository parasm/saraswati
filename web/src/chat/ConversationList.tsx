import { useEffect, useMemo, useRef, useState } from 'react';
import { describeError } from '../lib/api';
import { relativeDay } from '../lib/format';
import { useStore } from '../lib/store';
import type { Conversation } from '../lib/types';
import { IconEdit, IconPlus, IconSearch, IconTrash, IconX } from '../ui/icons';
import { ConfirmDialog, ErrorBanner, Skeleton, toast } from '../ui/primitives';
import { chatStore, deleteConversation, refreshList, renameConversation } from './chatStore';

export function ConversationList(props: {
  activeId: string | null;
  onOpen: (id: string) => void;
  onNew: () => void;
  onDeleted: (id: string) => void;
}) {
  const list = useStore(chatStore, (s) => s.list);
  const loaded = useStore(chatStore, (s) => s.listLoaded);
  const error = useStore(chatStore, (s) => s.listError);
  const convs = useStore(chatStore, (s) => s.convs);
  const [query, setQuery] = useState(chatStore.get().search);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [deleting, setDeleting] = useState<Conversation | null>(null);
  const search = useRef<HTMLInputElement>(null);
  const first = useRef(true);

  useEffect(() => {
    // The first load is immediate; typing waits a moment before asking the server.
    const timer = window.setTimeout(() => void refreshList(query), first.current ? 0 : 220);
    first.current = false;
    return () => window.clearTimeout(timer);
  }, [query]);

  useEffect(() => {
    const focus = () => {
      search.current?.focus();
      search.current?.select();
    };
    window.addEventListener('saraswati:focus-search', focus);
    return () => window.removeEventListener('saraswati:focus-search', focus);
  }, []);

  const groups = useMemo(() => {
    const out: { label: string; items: Conversation[] }[] = [];
    for (const item of list) {
      const label = relativeDay(item.updated_at);
      const last = out[out.length - 1];
      if (last && last.label === label) last.items.push(item);
      else out.push({ label, items: [item] });
    }
    return out;
  }, [list]);

  return (
    <aside className="convlist" aria-label="Conversations">
      <div className="convlist-top">
        <button type="button" className="btn convlist-new" onClick={props.onNew} data-testid="new-chat">
          <IconPlus small />
          New chat
          <kbd>Ctrl N</kbd>
        </button>
        <div className="searchbox">
          <IconSearch small />
          <input
            ref={search}
            type="search"
            className="input"
            placeholder="Search conversations"
            aria-label="Search conversations"
            data-testid="conversation-search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Escape' && query) {
                event.preventDefault();
                event.stopPropagation();
                setQuery('');
              }
            }}
          />
          {query ? (
            <button type="button" className="searchbox-clear" aria-label="Clear search" onClick={() => setQuery('')}>
              <IconX small />
            </button>
          ) : (
            <kbd>Ctrl K</kbd>
          )}
        </div>
      </div>

      <div className="convlist-scroll">
        {error && (
          <div style={{ padding: '0.5rem' }}>
            <ErrorBanner message={error} onRetry={() => void refreshList()} />
          </div>
        )}
        {!loaded && !error && (
          <div className="stack" style={{ padding: '0.75rem' }} aria-busy="true">
            {['70%', '88%', '54%', '80%', '62%'].map((w) => (
              <Skeleton key={w} width={w} height="1.125rem" />
            ))}
          </div>
        )}
        {loaded && !error && list.length === 0 && (
          <div className="convlist-empty">
            {query.trim() ? (
              <>
                <strong>Nothing matches "{query.trim()}"</strong>
                <span>Search looks at titles and at the text of messages.</span>
              </>
            ) : (
              <>
                <strong>No conversations yet</strong>
                <span>They are kept on this computer and listed here, newest first.</span>
              </>
            )}
          </div>
        )}
        {groups.map((group) => (
          <div key={group.label} className="convlist-group">
            <div className="convlist-label">{group.label}</div>
            {group.items.map((item) => (
              <ConversationRow
                key={item.id}
                item={item}
                active={item.id === props.activeId}
                busy={Boolean(convs[item.id]?.running || convs[item.id]?.remoteRunning)}
                waiting={Boolean(convs[item.id]?.messages.some((m) => m.tools.some((t) => t.state === 'waiting')))}
                renaming={renaming === item.id}
                onOpen={() => props.onOpen(item.id)}
                onRename={() => setRenaming(item.id)}
                onRenameDone={() => setRenaming(null)}
                onDelete={() => setDeleting(item)}
              />
            ))}
          </div>
        ))}
      </div>

      {deleting && (
        <ConfirmDialog
          title="Delete this conversation?"
          confirm="Delete"
          danger
          onClose={() => setDeleting(null)}
          onConfirm={async () => {
            await deleteConversation(deleting.id);
            props.onDeleted(deleting.id);
          }}
        >
          <p>
            "{deleting.title}" and all of its messages are removed from this computer. This cannot be undone.
          </p>
        </ConfirmDialog>
      )}
    </aside>
  );
}

function ConversationRow(props: {
  item: Conversation;
  active: boolean;
  busy: boolean;
  waiting: boolean;
  renaming: boolean;
  onOpen: () => void;
  onRename: () => void;
  onRenameDone: () => void;
  onDelete: () => void;
}) {
  const { item } = props;
  const [title, setTitle] = useState(item.title);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (props.renaming) {
      setTitle(item.title);
      input.current?.focus();
      input.current?.select();
    }
  }, [props.renaming, item.title]);

  const commit = async () => {
    const next = title.trim();
    props.onRenameDone();
    if (!next || next === item.title) return;
    try {
      await renameConversation(item.id, next);
    } catch (error) {
      toast(`Could not rename the conversation. ${describeError(error)}`, 'bad');
    }
  };

  if (props.renaming) {
    return (
      <div className="convrow convrow-editing">
        <input
          ref={input}
          className="input"
          value={title}
          maxLength={200}
          aria-label="Conversation title"
          data-testid="rename-input"
          onChange={(event) => setTitle(event.target.value)}
          onBlur={() => void commit()}
          onKeyDown={(event) => {
            if (event.key === 'Enter') {
              event.preventDefault();
              void commit();
            } else if (event.key === 'Escape') {
              event.preventDefault();
              event.stopPropagation();
              props.onRenameDone();
            }
          }}
        />
      </div>
    );
  }

  return (
    <div className={`convrow${props.active ? ' convrow-active' : ''}`} data-testid="conversation-row">
      <button
        type="button"
        className="convrow-main"
        aria-current={props.active ? 'page' : undefined}
        onClick={props.onOpen}
        onDoubleClick={props.onRename}
        onKeyDown={(event) => {
          if (event.key === 'F2') {
            event.preventDefault();
            props.onRename();
          } else if (event.key === 'Delete') {
            event.preventDefault();
            props.onDelete();
          }
        }}
        title={item.title}
      >
        {props.waiting ? (
          <span className="dot dot-accent" title="Waiting for your approval" />
        ) : props.busy ? (
          <span className="spinner" title="Generating" />
        ) : null}
        <span className="truncate">{item.title}</span>
      </button>
      <span className="convrow-actions">
        <button type="button" className="btn btn-sm btn-quiet btn-icon" aria-label={`Rename ${item.title}`} title="Rename (F2)" onClick={props.onRename} data-testid="rename-conversation">
          <IconEdit small />
        </button>
        <button type="button" className="btn btn-sm btn-quiet btn-icon" aria-label={`Delete ${item.title}`} title="Delete (Del)" onClick={props.onDelete} data-testid="delete-conversation">
          <IconTrash small />
        </button>
      </span>
    </div>
  );
}
