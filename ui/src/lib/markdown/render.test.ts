import { describe, expect, it } from 'vitest';
import { renderMarkdown } from './render';

describe('renderMarkdown', () => {
  it('renders basic Markdown', () => {
    const html = renderMarkdown('# Title\n\nSome **bold** text and `code`.\n\n- one\n- two');
    expect(html).toContain('<h1>Title</h1>');
    expect(html).toContain('<strong>bold</strong>');
    expect(html).toContain('<code>code</code>');
    expect(html).toContain('<li>two</li>');
  });

  it('removes scripts, event handlers and styles', () => {
    const html = renderMarkdown(
      '<script>alert(1)</script><p onclick="x()" style="color:red">hi</p><style>p{}</style>'
    );
    expect(html).not.toMatch(/script|onclick|style/i);
    expect(html).toContain('hi');
  });

  it('drops images so no third-party host is contacted', () => {
    expect(renderMarkdown('![logo](https://example.com/x.png)')).not.toContain('<img');
    expect(renderMarkdown('<img src="https://example.com/x.png">')).not.toContain('<img');
    expect(renderMarkdown('<svg onload="x()"></svg>')).not.toContain('svg');
  });

  it('keeps https links and drops other schemes', () => {
    const ok = renderMarkdown('[hf](https://huggingface.co/x)');
    expect(ok).toContain('href="https://huggingface.co/x"');
    expect(renderMarkdown('[bad](javascript:alert(1))')).not.toContain('javascript');
    expect(renderMarkdown('[file](file:///etc/passwd)')).not.toContain('file:');
    expect(renderMarkdown('[http](http://example.com)')).not.toContain('href');
  });

  it('removes form controls and iframes', () => {
    const html = renderMarkdown('<iframe src="https://x"></iframe><form><input></form>');
    expect(html).not.toMatch(/iframe|<form|<input/);
  });
});
