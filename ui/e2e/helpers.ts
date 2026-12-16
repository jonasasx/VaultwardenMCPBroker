import { expect, type APIRequestContext, type Page } from '@playwright/test';

export const PASSWORD = 'correct-horse';
export const CODE = '123456';

/** Resets the mock daemon to a scenario (the fields are those of defaults() in mock/server.mjs). */
export async function scenario(request: APIRequestContext, scn: Record<string, unknown> = {}) {
  const r = await request.post('/__mock/reset', { data: scn });
  expect(r.ok()).toBeTruthy();
}

export async function mockState(request: APIRequestContext) {
  return (await request.get('/__mock/state')).json() as Promise<{
    calls: { method: string; path: string; body: Record<string, unknown> }[];
    emailSent: number;
    approvals: number;
    locked: boolean;
    settings: Record<string, unknown>;
    decisions: { id: string }[];
  }>;
}

export async function addApproval(request: APIRequestContext, a: Record<string, unknown> = {}) {
  const r = await request.post('/__mock/approval', { data: a });
  expect(r.ok()).toBeTruthy();
}

/** Opens the window the way `vaultwarden-mcp-broker open` does: the token is in the address fragment. */
export async function openWindow(page: Page, view = '', path = '/') {
  await page.goto(`${path}#token=good-token${view ? `&view=${view}` : ''}`);
}

/** CSP violations and console errors are collected into an array. */
export function watchConsole(page: Page): string[] {
  const bad: string[] = [];
  page.on('console', (m) => {
    if (/failed to load resource/i.test(m.text())) return; // expected 4xx answers of the API
    if (m.type() === 'error' || /content security policy/i.test(m.text())) bad.push(m.text());
  });
  page.on('pageerror', (e) => bad.push(String(e)));
  return bad;
}

export async function noHorizontalScroll(page: Page) {
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
}

/** The window session of the mock: what the mock returns in the body of POST /api/session. */
export const MOCK_SESSION = 'a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90';
export const CONFIRM_CODE = '482917';

/**
 * The page text without the "For advanced users" block (`[data-expert]`): the single glossary (U-40) is checked against it.
 * It takes all the text in the markup, hidden text included (the table on a narrow screen, labels for screen readers): stricter than what is visible.
 */
export async function visibleText(page: Page): Promise<string> {
  return page.evaluate(() => {
    const out: string[] = [];
    const walk = (node: Node) => {
      if (node.nodeType === Node.TEXT_NODE) {
        out.push(node.textContent ?? '');
        return;
      }
      if (node.nodeType !== Node.ELEMENT_NODE) return;
      const el = node as HTMLElement;
      if (el.hasAttribute('data-expert') || ['SCRIPT', 'STYLE', 'NOSCRIPT'].includes(el.tagName)) return;
      el.childNodes.forEach(walk);
    };
    walk(document.body);
    return out.join(' ').replace(/\s+/g, ' ');
  });
}

/**
 * Words that are forbidden outside the "For advanced users" block (docs/ui-glossary.md): master password, MCP, Playwright, KDF,
 * terminal, the command name, and the words the glossary replaces (client, bot, secret, placeholder, token).
 * "key" is allowed only in one retention-period label (U-14, verbatim from the review): see KEY_SENTENCE.
 */
export const FORBIDDEN = /master password|\bMCP\b|Playwright|\bKDF\b|terminal|vaultwarden-mcp-broker|\bclients?\b|\bbots?\b|\bsecrets?\b|\bplaceholders?\b|\btoken\b/i;
export const PRODUCT_NAME = 'Vaultwarden MCP Broker';
export const KEY_SENTENCE =
  'The broker does not store the password. It remembers an encrypted access key in the protected storage of Windows. While the key is valid, your agents can use passwords without entering them again. The shorter the period, the safer.';

const UNATTENDED_PHRASES = ['agents get secrets without asking you', 'every secret the vault holds', 'any password, token or key from the vault'];

export async function expectVocabulary(page: Page, where: string) {
  // the product name contains "MCP": it is allowed as a name, not as a term
  // the texts of the unattended mode name "secrets" and a "token or key": the person who turns it on has to read what is at stake
  const text = UNATTENDED_PHRASES.reduce((t, p) => t.split(p).join(''), (await visibleText(page)).split(KEY_SENTENCE).join('').split(PRODUCT_NAME).join(''));
  const bad = text.match(FORBIDDEN) ?? text.match(/(^|[^a-z])key\b/i);
  expect(bad?.[0] ?? null, `forbidden word on "${where}"`).toBeNull();
}

/**
 * The WCAG contrast of an element border color to the background under it; the background is composed of the transparent layers of the ancestors.
 * A border (or the background under it) read in the middle of a CSS transition is a blend of two colors, not the color the user ends up with:
 * the transitions running on the page (the ancestors' backgrounds count too) finish before the measuring (an event, not a pause).
 */
export async function borderContrast(page: Page, selector: string): Promise<{ n: number; ratio: number }[]> {
  return page.evaluate(async (sel) => {
    const running = document.getAnimations().filter((a) => a instanceof CSSTransition);
    await Promise.all(running.map((a) => a.finished.catch(() => undefined)));
    const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true }) as CanvasRenderingContext2D;
    const rgba = (css: string): [number, number, number, number] => {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = '#000';
      ctx.fillStyle = css;
      ctx.fillRect(0, 0, 1, 1);
      const d = ctx.getImageData(0, 0, 1, 1).data;
      // getImageData returns the alpha-premultiplied result of painting over transparent: restore the original values
      const a = (d[3] ?? 0) / 255;
      return a === 0 ? [0, 0, 0, 0] : [(d[0] ?? 0) / a, (d[1] ?? 0) / a, (d[2] ?? 0) / a, a];
    };
    const over = (top: number[], base: number[]): number[] => {
      const a = top[3] ?? 1;
      return [0, 1, 2].map((i) => (top[i] ?? 0) * a + (base[i] ?? 0) * (1 - a)).concat([1]);
    };
    const lum = (c: number[]) => {
      const f = (v: number) => {
        const s = v / 255;
        return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
      };
      return 0.2126 * f(c[0] ?? 0) + 0.7152 * f(c[1] ?? 0) + 0.0722 * f(c[2] ?? 0);
    };
    const out: { n: number; ratio: number }[] = [];
    Array.from(document.querySelectorAll<HTMLElement>(sel)).forEach((el, n) => {
      if (!el.offsetParent) return;
      const chain: HTMLElement[] = [];
      for (let e: HTMLElement | null = el.parentElement; e; e = e.parentElement) chain.unshift(e);
      let bg: number[] = [255, 255, 255, 1];
      for (const e of chain) {
        const c = rgba(getComputedStyle(e).backgroundColor);
        if ((c[3] ?? 0) > 0) bg = over(c, bg);
      }
      const border = rgba(getComputedStyle(el).borderTopColor);
      const line = over(border, bg);
      const [l1, l2] = [lum(line), lum(bg)];
      out.push({ n, ratio: (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05) });
    });
    return out;
  }, selector);
}

/**
 * Moves between screens without reloading the page: the window session lives only in the memory of the tab, so
 * `page.goto` after signing in loses it (this is checked separately). We change the address and tell the router.
 */
export async function spaGo(page: Page, path: string) {
  await page.evaluate((p) => {
    window.history.pushState({}, '', p);
    window.dispatchEvent(new PopStateEvent('popstate'));
  }, path);
}
