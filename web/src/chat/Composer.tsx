import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ClipboardEvent, type DragEvent } from 'react';
import { useFocusRequest } from '../lib/app';
import { dataUrl } from '../lib/format';
import { IconChevron, IconImage, IconSend, IconStop, IconX } from '../ui/icons';
import { toast } from '../ui/primitives';

const MAX_IMAGES = 4;
const MAX_IMAGE_BYTES = 12 * 1024 * 1024;

function readImage(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error(`Could not read ${file.name}.`));
    reader.onload = () => {
      // The API takes bare base64, without the `data:...;base64,` prefix.
      const text = String(reader.result);
      resolve(text.slice(text.indexOf(',') + 1));
    };
    reader.readAsDataURL(file);
  });
}

export function Composer(props: {
  conversationId: string;
  running: boolean;
  stopping: boolean;
  vision: boolean;
  disabledReason: string | null;
  onSend: (text: string, images: string[]) => void;
  onStop: () => void;
  /** The reader has scrolled up: offer a way back to the newest message. */
  showJump: boolean;
  onJump: () => void;
}) {
  const [text, setText] = useState('');
  const [images, setImages] = useState<string[]>([]);
  const [dragging, setDragging] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const file = useRef<HTMLInputElement>(null);

  // Each conversation keeps its own unsent text while the page is open.
  const drafts = useRef(new Map<string, { text: string; images: string[] }>());
  const previous = useRef(props.conversationId);
  useEffect(() => {
    if (previous.current !== props.conversationId) {
      drafts.current.set(previous.current, { text, images });
      const saved = drafts.current.get(props.conversationId);
      setText(saved?.text ?? '');
      setImages(saved?.images ?? []);
      previous.current = props.conversationId;
    }
    // Take the focus when nothing else has it (a fresh page), but never from the search box or
    // a menu that was just focused on purpose.
    const active = document.activeElement;
    if (!active || active === document.body) area.current?.focus();
    // Only the conversation switch matters here; text and images are read as they are then.
  }, [props.conversationId]);

  // The box grows with the text. It is measured again when its width changes (a rotated phone,
  // a new layout or scale), because the same text then wraps differently.
  const fit = useCallback(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${el.scrollHeight + 2}px`;
  }, []);
  useLayoutEffect(fit, [text, fit]);
  useEffect(() => {
    const el = area.current;
    if (!el) return;
    let width = el.clientWidth;
    const observer = new ResizeObserver(() => {
      if (el.clientWidth !== width) {
        width = el.clientWidth;
        fit();
      }
    });
    observer.observe(el);
    window.addEventListener('saraswati:layout', fit);
    return () => {
      observer.disconnect();
      window.removeEventListener('saraswati:layout', fit);
    };
  }, [fit]);

  useFocusRequest('composer', () => area.current?.focus());

  useEffect(() => {
    const fill = (event: Event) => {
      setText((event as CustomEvent<string>).detail);
      area.current?.focus();
    };
    window.addEventListener('saraswati:fill-composer', fill);
    return () => {
      window.removeEventListener('saraswati:fill-composer', fill);
    };
  }, []);

  useEffect(() => {
    if (!props.vision && images.length) setImages([]);
  }, [props.vision, images.length]);

  const addFiles = useCallback(
    async (files: File[]) => {
      const picked = files.filter((f) => f.type.startsWith('image/'));
      if (!picked.length) return;
      if (!props.vision) {
        toast('The chosen model cannot read images. Pick a model with vision to attach one.', 'bad');
        return;
      }
      const next: string[] = [];
      for (const item of picked) {
        if (item.size > MAX_IMAGE_BYTES) {
          toast(`${item.name} is larger than 12 MB and was not attached.`, 'bad');
          continue;
        }
        try {
          next.push(await readImage(item));
        } catch (error) {
          toast(error instanceof Error ? error.message : 'Could not read the image.', 'bad');
        }
      }
      setImages((current) => {
        const all = [...current, ...next];
        if (all.length > MAX_IMAGES) toast(`Only ${MAX_IMAGES} images can be attached to one message.`, 'bad');
        return all.slice(0, MAX_IMAGES);
      });
    },
    [props.vision],
  );

  const canSend = !props.running && !props.disabledReason && (text.trim().length > 0 || images.length > 0);

  const send = () => {
    if (!canSend) return;
    props.onSend(text.trim(), images);
    setText('');
    setImages([]);
    drafts.current.delete(props.conversationId);
  };

  const onPaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const files = Array.from(event.clipboardData.files);
    if (files.some((f) => f.type.startsWith('image/'))) {
      event.preventDefault();
      void addFiles(files);
    }
  };

  const onDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setDragging(false);
    void addFiles(Array.from(event.dataTransfer.files));
  };

  return (
    <div
      className={`composer${dragging ? ' composer-drag' : ''}`}
      onDragOver={(event) => {
        if (props.vision && event.dataTransfer.types.includes('Files')) {
          event.preventDefault();
          setDragging(true);
        }
      }}
      onDragLeave={() => setDragging(false)}
      onDrop={onDrop}
    >
      {images.length > 0 && (
        <div className="composer-images">
          {images.map((image, index) => (
            <div key={index} className="composer-image">
              <img src={dataUrl(image)} alt={`Attachment ${index + 1}`} />
              <button
                type="button"
                aria-label={`Remove attachment ${index + 1}`}
                onClick={() => setImages((current) => current.filter((_, i) => i !== index))}
              >
                <IconX small />
              </button>
            </div>
          ))}
        </div>
      )}
      <div className="composer-row">
        {props.vision && (
          <>
            <button
              type="button"
              className="btn btn-quiet btn-icon"
              aria-label="Attach an image"
              title="Attach an image (or paste one)"
              data-testid="attach-image"
              onClick={() => file.current?.click()}
            >
              <IconImage />
            </button>
            <input
              ref={file}
              type="file"
              accept="image/png,image/jpeg,image/webp,image/gif"
              multiple
              hidden
              data-testid="attach-input"
              onChange={(event) => {
                void addFiles(Array.from(event.target.files ?? []));
                event.target.value = '';
              }}
            />
          </>
        )}
        <textarea
          ref={area}
          className="composer-input"
          rows={1}
          value={text}
          placeholder={props.disabledReason ?? 'Message Saraswati'}
          aria-label="Message"
          data-testid="composer"
          onChange={(event) => setText(event.target.value)}
          onPaste={onPaste}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
              event.preventDefault();
              send();
            }
          }}
        />
        {props.showJump && (
          // Kept in the message box rather than floating over the conversation, so it never
          // covers a line of text, at any interface size.
          <button
            type="button"
            className="btn btn-quiet btn-icon composer-jump"
            aria-label="Jump to the latest message"
            title="Jump to the latest message"
            data-testid="jump-latest"
            onClick={props.onJump}
          >
            <IconChevron />
          </button>
        )}
        {props.running ? (
          <button
            type="button"
            className="btn composer-send composer-stop"
            onClick={props.onStop}
            disabled={props.stopping}
            data-testid="stop"
            title="Stop generating (Esc)"
          >
            <IconStop />
            <span className="composer-send-label">{props.stopping ? 'Stopping' : 'Stop'}</span>
          </button>
        ) : (
          <button
            type="button"
            className="btn btn-primary composer-send"
            onClick={send}
            disabled={!canSend}
            data-testid="send"
            title="Send (Enter)"
          >
            <IconSend />
            <span className="composer-send-label">Send</span>
          </button>
        )}
      </div>
      <div className="composer-hint">
        <span>
          <kbd>Enter</kbd> send
        </span>
        <span>
          <kbd>Shift</kbd> <kbd>Enter</kbd> new line
        </span>
        <span>
          <kbd>Esc</kbd> stop
        </span>
        <span>
          <kbd>Ctrl</kbd> <kbd>/</kbd> shortcuts
        </span>
      </div>
    </div>
  );
}
