const prefix = '#sg1=';
const profile = 'v1-core-v25';
const maxUrl = 8192;
const maxBytes = 65536;
const tooLarge = '링크로 나누기에는 큼';

function validate(payload) {
  if (payload?.profile !== profile || typeof payload.path !== 'string'
      || !/^[^/\\\u0000-\u001F]{1,120}\.(ddn|또니)$/iu.test(payload.path)
      || typeof payload.source !== 'string' || !payload.source.trim()) {
    throw new Error('한 파일로 실행하는 v25 원문만 링크로 나눌 수 있습니다.');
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

export async function makeWorkShareLink(base, payload) {
  const bytes = new TextEncoder().encode(JSON.stringify(validate(payload)));
  if (bytes.length > maxBytes) throw new Error(tooLarge);
  const compressed = await readBounded(new Blob([bytes]).stream().pipeThrough(new CompressionStream('gzip')), maxUrl);
  const token = btoa(String.fromCharCode(...compressed)).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
  const url = new URL('work_share_reader.html', base);
  url.hash = prefix + token;
  if (url.href.length > maxUrl) throw new Error(tooLarge);
  return url.href;
}

export async function readWorkShareLink(hash) {
  if (hash.length > maxUrl) throw new Error(tooLarge);
  const token = hash.slice(prefix.length);
  if (!hash.startsWith(prefix) || !/^[A-Za-z0-9_-]+$/.test(token)) throw new Error('작품 링크 형식을 확인하세요.');
  const bytes = Uint8Array.from(atob(token.replaceAll('-', '+').replaceAll('_', '/')), c => c.charCodeAt(0));
  const raw = await readBounded(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip')), maxBytes);
  return validate(JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(raw)));
}

export function mountWorkShare(readContext) {
  const menu = document.querySelector('.project-more-actions');
  const action = document.createElement('button');
  action.type = 'button';
  action.textContent = '작품 링크 만들기';
  action.dataset.testid = 'work-share-create';
  menu.append(action);
  const panel = document.createElement('section');
  panel.hidden = true;
  panel.innerHTML = '<p role="status"></p><label hidden>작품 링크 <input type="url" readonly></label> <button type="button" hidden>복사</button> <button type="button">닫기</button>';
  const status = panel.querySelector('p');
  const field = panel.querySelector('input');
  const [copy, close] = panel.querySelectorAll('button');
  menu.closest('details').after(panel);
  let request = 0;
  function clear() {
    request++;
    panel.hidden = true;
    field.value = '';
    field.parentElement.hidden = copy.hidden = true;
  }
  action.addEventListener('click', async () => {
    clear();
    const id = request;
    panel.hidden = false;
    close.focus();
    status.textContent = '링크를 만드는 중…';
    try {
      const context = readContext();
      const href = await makeWorkShareLink(location.href, context.payload);
      if (id !== request) return;
      if (readContext().key !== context.key) throw new Error('작품이나 원문이 바뀌었습니다. 다시 링크를 만드세요.');
      field.value = href;
      field.parentElement.hidden = copy.hidden = false;
      status.textContent = '주소에 원문이 들어 있습니다. 링크를 가진 사람은 누구나 읽고 직접 실행할 수 있습니다.';
      field.focus();
      field.select();
    } catch (error) {
      if (id === request) status.textContent = error.message;
    }
  });
  copy.addEventListener('click', async () => {
    const id = request;
    try {
      await navigator.clipboard.writeText(field.value);
      if (id === request) status.textContent = '작품 링크를 복사했습니다.';
    } catch {
      if (id === request) {
        field.focus();
        field.select();
        status.textContent = '선택한 주소를 직접 복사하세요.';
      }
    }
  });
  close.addEventListener('click', () => {
    clear();
    menu.closest('details').querySelector('summary').focus();
  });
}
