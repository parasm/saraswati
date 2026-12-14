import { memo, useMemo, type MouseEvent } from 'react';
import { renderMarkdown } from '../lib/markdown';
import { copyText, toast } from '../ui/primitives';

/** Rendered markdown. The HTML comes from markdown-it with raw HTML switched off (see lib/markdown). */
export const Markdown = memo(function Markdown({ source, streaming }: { source: string; streaming?: boolean }) {
  const html = useMemo(() => renderMarkdown(source), [source]);

  // One click handler for every copy button in the rendered text.
  const onClick = async (event: MouseEvent<HTMLDivElement>) => {
    const button = (event.target as HTMLElement).closest<HTMLButtonElement>('[data-copy]');
    if (!button) return;
    const code = button.closest('.codeblock')?.querySelector('code')?.textContent ?? '';
    if (await copyText(code)) {
      button.textContent = 'Copied';
      window.setTimeout(() => {
        button.textContent = 'Copy';
      }, 1500);
    } else {
      toast('Copying was blocked by the browser. Select the code and copy it by hand.', 'bad');
    }
  };

  return (
    <div
      className={`md${streaming ? ' md-streaming' : ''}`}
      onClick={onClick}
      // Safe: markdown-it escapes any HTML in the source; only its own tags reach the page.
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
});
