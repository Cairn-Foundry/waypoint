// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Markdown as it is read: GitHub flavoured, links opened in the browser, no raw HTML.

import { openUrl } from '@tauri-apps/plugin-opener';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';

import { isDesktop } from '@/lib/shell';

function safeHref(href: string | undefined) {
  return href && /^(https?:|mailto:)/i.test(href) ? href : undefined;
}

export function Markdown({ text }: { text: string }) {
  return (
    <div className="markdown text-[13px] leading-relaxed">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        skipHtml
        components={{
          a: ({ href, children }) => {
            const target = safeHref(href);
            return (
              <a
                href={target}
                rel="noreferrer noopener"
                target="_blank"
                onClick={(event) => {
                  if (target && isDesktop()) {
                    event.preventDefault();
                    void openUrl(target);
                  }
                }}
              >
                {children}
              </a>
            );
          },
          img: ({ alt }) => <span className="text-muted-foreground">[{alt}]</span>,
        }}
      >
        {text}
      </ReactMarkdown>
    </div>
  );
}
