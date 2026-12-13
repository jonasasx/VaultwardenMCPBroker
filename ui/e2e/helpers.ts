import { expect, type APIRequestContext, type Page } from '@playwright/test';

export const PASSWORD = 'correct-horse';
export const CODE = '123456';

/** Сбрасывает мок-демон в сценарий (поля — как в mock/server.mjs, defaults()). */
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

/** Открывает окно так, как это делает `vaultwarden-mcp-broker open`: токен во фрагменте адреса. */
export async function openWindow(page: Page, view = '', path = '/') {
  await page.goto(`${path}#token=good-token${view ? `&view=${view}` : ''}`);
}

/** Нарушения CSP и ошибки консоли собираются в массив. */
export function watchConsole(page: Page): string[] {
  const bad: string[] = [];
  page.on('console', (m) => {
    if (/failed to load resource/i.test(m.text())) return; // ожидаемые 4xx API
    if (m.type() === 'error' || /content security policy/i.test(m.text())) bad.push(m.text());
  });
  page.on('pageerror', (e) => bad.push(String(e)));
  return bad;
}

export async function noHorizontalScroll(page: Page) {
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
}

/** Сессия окна мока — то, что мок возвращает в теле POST /api/session. */
export const MOCK_SESSION = 'a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90';
export const CONFIRM_CODE = '482917';

/**
 * Текст страницы без блока «Для опытных» (`[data-expert]`): по нему проверяется единый словарь (U-40).
 * Берётся весь текст в разметке, в том числе скрытый (таблица на узком экране, подписи для скринридеров): проверка строже видимого.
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

/** Слова, запрещённые вне блока «Для опытных». «ключ» разрешён только в одной подписи срока хранения (U-14, дословно из ревью). */
export const FORBIDDEN = /мастер-пароль|MCP|Playwright|\bKDF\b|терминал|vaultwarden-mcp-broker/i;
export const PRODUCT_NAME = 'Vaultwarden MCP Broker';
export const KEY_SENTENCE = 'Пароль брокер не хранит, а запоминает зашифрованный ключ доступа в защищённом хранилище Windows. Пока ключ действует, ваши агенты могут пользоваться паролями без повторного ввода. Чем короче срок, тем безопаснее.';

export async function expectVocabulary(page: Page, where: string) {
  // the product name contains «MCP»: it is allowed as a name, not as a term
  const text = (await visibleText(page)).split(KEY_SENTENCE).join('').split(PRODUCT_NAME).join('');
  const bad = text.match(FORBIDDEN) ?? text.match(/(^|[^а-яё])ключ/i);
  expect(bad?.[0] ?? null, `запрещённое слово на «${where}»`).toBeNull();
}

/** Контраст (WCAG) цвета границы элемента к фону под ним; фон складывается из прозрачных слоёв предков. */
export async function borderContrast(page: Page, selector: string): Promise<{ n: number; ratio: number }[]> {
  return page.evaluate((sel) => {
    const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true }) as CanvasRenderingContext2D;
    const rgba = (css: string): [number, number, number, number] => {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = '#000';
      ctx.fillStyle = css;
      ctx.fillRect(0, 0, 1, 1);
      const d = ctx.getImageData(0, 0, 1, 1).data;
      // getImageData отдаёт предумноженный на альфу результат закраски по прозрачному: восстанавливаем исходные значения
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
 * Переход между экранами без перезагрузки страницы: сессия окна живёт только в памяти вкладки, поэтому
 * `page.goto` после входа её теряет (это и проверяется отдельно). Меняем адрес и сообщаем роутеру.
 */
export async function spaGo(page: Page, path: string) {
  await page.evaluate((p) => {
    window.history.pushState({}, '', p);
    window.dispatchEvent(new PopStateEvent('popstate'));
  }, path);
}
