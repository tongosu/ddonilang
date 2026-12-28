const prefix = '#sg1=';
export function isSupportedShareProfile(profile) {
  return profile === 'v1-core-v25' || profile === 'v1-core-v25-ja-base-r1';
}
const maxUrl = 8192;
const maxBytes = 65536;
const tooLarge = '링크로 나누기에는 큼';

function validate(payload, allowUnknownProfile = false) {
  const profile = payload?.profile;
  if (typeof profile !== 'string' || !profile.trim()
      || (!allowUnknownProfile && !isSupportedShareProfile(profile))
      || typeof payload.path !== 'string'
      || !/^[^/\\\u0000-\u001F]{1,120}\.(ddn|또니)$/iu.test(payload.path)
      || typeof payload.source !== 'string' || !payload.source.trim()) {
    throw new Error('한 파일로 실행하는 한국어 v25 또는 일본어 J1 원문만 링크로 나눌 수 있습니다.');
  }
  return { profile, path: payload.path, source: payload.source };
}

async function readBounded(stream, limit) {
  const reader = stream.getReader();
  let total = 0;
  const chunks = [];
  try {
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      total += value.length;
      if (total > limit) {
        await reader.cancel();
        throw new Error(tooLarge);
      }
      chunks.push(value);
    }
  } finally {
    reader.releaseLock();
  }
  return new Uint8Array(await new Blob(chunks).arrayBuffer());
}

export async function makeWorkShareLink(base, payload, locale = 'ko') {
  const bytes = new TextEncoder().encode(JSON.stringify(validate(payload)));
  if (bytes.length > maxBytes) throw new Error(tooLarge);
  const compressed = await readBounded(new Blob([bytes]).stream().pipeThrough(new CompressionStream('gzip')), maxUrl);
  const token = btoa(String.fromCharCode(...compressed)).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
  const url = new URL('work_share_reader.html', base);
  // 보낸 사람이 보던 말씨로 연다. 받은 사람은 그 쪽에서 바꿀 수 있다.
  if (locale !== 'ko') url.searchParams.set('ui', locale);
  url.hash = prefix + token;
  if (url.href.length > maxUrl) throw new Error(tooLarge);
  return url.href;
}

export async function readWorkShareLink(hash, { allowUnknownProfile = false } = {}) {
  if (hash.length > maxUrl) throw new Error(tooLarge);
  const token = hash.slice(prefix.length);
  if (!hash.startsWith(prefix) || !/^[A-Za-z0-9_-]+$/.test(token)) throw new Error('작품 링크 형식을 확인하세요.');
  const bytes = Uint8Array.from(atob(token.replaceAll('-', '+').replaceAll('_', '/')), c => c.charCodeAt(0));
  const raw = await readBounded(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip')), maxBytes);
  return validate(JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(raw)), allowUnknownProfile);
}

import { currentDisplayLocale, uiMessage } from './display_locale.js';
export function mountWorkShare(readContext) {
  const menu = document.querySelector('[data-testid="save-menu-actions"]');
  const action = document.createElement('button');
  action.type = 'button';
  action.textContent = uiMessage('share.create');
  action.dataset.displayKey = 'share.create';
  action.dataset.testid = 'work-share-create';
  menu.querySelector('[data-testid="project-save"]').after(action);
  const panel = document.createElement('section');
  panel.hidden = true;
  panel.innerHTML = '<p role="status"></p><label hidden><span data-display-key="share.link"></span> <input type="url" readonly></label> <button type="button" data-display-key="share.copy" hidden></button> <button type="button" data-display-key="close"></button>';
  for (const node of panel.querySelectorAll('[data-display-key]')) node.textContent = uiMessage(node.dataset.displayKey);
  const status = panel.querySelector('p');
  // 받을 사람이 볼 문제를 보내는 사람이 먼저 안다. 나누기를 막지 않는다.
  const notice = document.createElement('p');
  notice.dataset.testid = 'work-share-notice';
  notice.hidden = true;
  status.after(notice);
  const field = panel.querySelector('input');
  const [copy, close] = panel.querySelectorAll('button');
  document.querySelector('[data-testid="project-more-menu"]').after(panel);
  let request = 0;
  function clear() {
    request++;
    panel.hidden = true;
    field.value = '';
    notice.hidden = true;
    field.parentElement.hidden = copy.hidden = true;
  }
  action.addEventListener('click', async () => {
    clear();
    const id = request;
    panel.hidden = false;
    close.focus();
    status.textContent = uiMessage('share.making');
    try {
      const context = readContext();
      const href = await makeWorkShareLink(location.href, context.payload, currentDisplayLocale());
      if (id !== request) return;
      if (readContext().key !== context.key) throw new Error(uiMessage('share.changed'));
      field.value = href;
      field.parentElement.hidden = copy.hidden = false;
      status.textContent = uiMessage('share.ready');
      field.focus();
      field.select();
      const found = await context.notices().catch(() => []); // 살피지 못하면 알리지 않을 뿐, 링크는 그대로 쓴다
      if (id !== request || !found.length) return;
      notice.textContent = uiMessage('share.notice', { text: found.join('\n') });
      notice.style.whiteSpace = 'pre-line';
      notice.hidden = false;
    } catch (error) {
      if (id === request) status.textContent = error.message === tooLarge ? uiMessage('share.tooLarge') : error.message;
    }
  });
  copy.addEventListener('click', async () => {
    const id = request;
    try {
      await navigator.clipboard.writeText(field.value);
      if (id === request) status.textContent = uiMessage('share.copied');
    } catch {
      if (id === request) {
        field.focus();
        field.select();
        status.textContent = uiMessage('share.copyYourself');
      }
    }
  });
  close.addEventListener('click', () => {
    clear();
    menu.closest('details').querySelector('summary').focus();
  });
}
