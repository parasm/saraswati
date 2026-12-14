// Markdown to HTML for model replies.
//
// Safety: markdown-it runs with `html: false`, so any HTML the model writes is escaped and shown
// as text, and its link validator drops javascript:, vbscript:, file: and non-image data: URLs.
// Images are not loaded from the network (the page's Content-Security-Policy would refuse them
// anyway): a remote image becomes a plain link.

import MarkdownIt from 'markdown-it';
import hljs from 'highlight.js/lib/core';
import bash from 'highlight.js/lib/languages/bash';
import c from 'highlight.js/lib/languages/c';
import cpp from 'highlight.js/lib/languages/cpp';
import csharp from 'highlight.js/lib/languages/csharp';
import css from 'highlight.js/lib/languages/css';
import diff from 'highlight.js/lib/languages/diff';
import go from 'highlight.js/lib/languages/go';
import ini from 'highlight.js/lib/languages/ini';
import java from 'highlight.js/lib/languages/java';
import javascript from 'highlight.js/lib/languages/javascript';
import json from 'highlight.js/lib/languages/json';
import kotlin from 'highlight.js/lib/languages/kotlin';
import markdown from 'highlight.js/lib/languages/markdown';
import powershell from 'highlight.js/lib/languages/powershell';
import python from 'highlight.js/lib/languages/python';
import rust from 'highlight.js/lib/languages/rust';
import sql from 'highlight.js/lib/languages/sql';
import typescript from 'highlight.js/lib/languages/typescript';
import xml from 'highlight.js/lib/languages/xml';
import yaml from 'highlight.js/lib/languages/yaml';

const languages = {
  bash, c, cpp, csharp, css, diff, go, ini, java, javascript, json, kotlin, markdown, powershell,
  python, rust, sql, typescript, xml, yaml,
};
for (const [name, definition] of Object.entries(languages)) hljs.registerLanguage(name, definition);
hljs.registerAliases(['sh', 'shell', 'zsh', 'console'], { languageName: 'bash' });
hljs.registerAliases(['js', 'jsx', 'mjs'], { languageName: 'javascript' });
hljs.registerAliases(['ts', 'tsx'], { languageName: 'typescript' });
hljs.registerAliases(['py'], { languageName: 'python' });
hljs.registerAliases(['rs'], { languageName: 'rust' });
hljs.registerAliases(['html', 'svg'], { languageName: 'xml' });
hljs.registerAliases(['yml'], { languageName: 'yaml' });
hljs.registerAliases(['toml'], { languageName: 'ini' });
hljs.registerAliases(['ps1', 'pwsh'], { languageName: 'powershell' });
hljs.registerAliases(['cs'], { languageName: 'csharp' });
hljs.registerAliases(['md'], { languageName: 'markdown' });

const md = new MarkdownIt({ html: false, linkify: true, breaks: false, typographer: false });

function escapeHtml(text: string): string {
  return md.utils.escapeHtml(text);
}

/** Highlights `code`; unknown languages come back escaped and unstyled. */
export function highlight(code: string, language: string): string {
  const name = language.trim().toLowerCase();
  if (name && hljs.getLanguage(name)) {
    try {
      return hljs.highlight(code, { language: name, ignoreIllegals: true }).value;
    } catch {
      // fall through to plain text
    }
  }
  return escapeHtml(code);
}

// Code blocks get a header with the language and a copy button. The button is found by the
// click handler in Markdown.tsx through `data-copy`; there is no inline script.
md.renderer.rules.fence = (tokens, index) => {
  const token = tokens[index];
  if (!token) return '';
  const info = token.info.trim().split(/\s+/)[0] ?? '';
  const label = info ? escapeHtml(info) : 'text';
  return (
    `<div class="codeblock"><div class="codeblock-head"><span class="codeblock-lang">${label}</span>` +
    `<button type="button" class="codeblock-copy" data-copy>Copy</button></div>` +
    `<pre><code class="hljs">${highlight(token.content, info)}</code></pre></div>`
  );
};
md.renderer.rules.code_block = (tokens, index) => {
  const token = tokens[index];
  if (!token) return '';
  return (
    `<div class="codeblock"><div class="codeblock-head"><span class="codeblock-lang">text</span>` +
    `<button type="button" class="codeblock-copy" data-copy>Copy</button></div>` +
    `<pre><code class="hljs">${escapeHtml(token.content)}</code></pre></div>`
  );
};

// Tables scroll sideways inside their own box instead of widening the page.
md.renderer.rules.table_open = () => '<div class="table-wrap"><table>';
md.renderer.rules.table_close = () => '</table></div>';

// Links open in a new tab and never hand the opener or the referrer to the target.
md.renderer.rules.link_open = (tokens, index, options, _env, self) => {
  const token = tokens[index];
  if (token) {
    token.attrSet('target', '_blank');
    token.attrSet('rel', 'noopener noreferrer nofollow');
  }
  return self.renderToken(tokens, index, options);
};

// Only inline (data:) images are shown; anything else becomes a link to its address.
md.renderer.rules.image = (tokens, index) => {
  const token = tokens[index];
  if (!token) return '';
  const src = String(token.attrGet('src') ?? '');
  const alt = escapeHtml(token.content || 'image');
  if (/^data:image\/(png|jpeg|gif|webp);base64,/i.test(src)) {
    return `<img src="${escapeHtml(src)}" alt="${alt}" />`;
  }
  return `<a href="${escapeHtml(src)}" target="_blank" rel="noopener noreferrer nofollow">${alt}</a>`;
};

export function renderMarkdown(source: string): string {
  return md.render(source);
}
