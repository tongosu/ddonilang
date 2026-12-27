import { readShelfWork, storeShelfWork } from './web_shelf_store.mjs';
import { uiMessage } from './display_locale.js';

export function mountWebReleaseNotice({ anchor, version, readEditable }) {
  const notice = document.createElement('section');
  notice.hidden = true;
  const button = document.createElement('button');
  button.type = 'button';
  button.dataset.displayKey = 'work.newVersion';
  button.textContent = uiMessage('work.newVersion');
  const status = document.createElement('p');
  status.setAttribute('role', 'status');
  notice.append(button, status);
  anchor.before(notice);

  let checking = false;
  let savedEdit = null;
  async function checkVersion() {
    if (checking || notice.hidden === false) return;
    checking = true;
    try {
      const url = new URL('./web-release.txt', import.meta.url);
      const response = await fetch(url, { cache: 'no-store', redirect: 'error' });
      if (!response.ok) return;
      const nextVersion = (await response.text()).trim();
      if (/^[a-f0-9]{64}$/.test(nextVersion) && nextVersion !== version) notice.hidden = false;
    } catch {
      // The same-origin release marker may be unavailable while offline.
    } finally {
      checking = false;
    }
  }

  button.onclick = async () => {
    if (button.disabled) return;
    button.disabled = true;
    status.textContent = '';
    let attemptedProfile = '';
    try {
      const captured = readEditable();
      attemptedProfile = captured?.snapshot?.profile ?? '';
      const editKey = JSON.stringify(captured);
      let row = null;
      if (captured) {
        if (savedEdit?.key === editKey) row = await readShelfWork(savedEdit.id);
        if (!row) {
          row = await storeShelfWork(captured.title, captured.snapshot);
          savedEdit = { key: editKey, id: row.id };
        }
      }
      if (JSON.stringify(readEditable()) !== JSON.stringify(captured)) {
        throw new Error(uiMessage('work.newVersion.changed'));
      }
      if (JSON.stringify(readEditable()) !== JSON.stringify(captured)) {
        throw new Error(uiMessage('work.newVersion.changed'));
      }
      if (!captured) {
        location.reload();
        return;
      }
      const target = new URL('./index.html', location.href);
      target.searchParams.set('shelf', row.id);
      location.replace(target);
    } catch (error) {
      const reason = error.message || uiMessage('work.newVersion.notKept');
      status.textContent = attemptedProfile === 'v1-core-v25-ja-base-r1'
        ? reason + ' · ' + uiMessage('shelf.saveToDevice')
        : reason;
      button.disabled = false;
      button.focus();
    }
  };

  const checkVisible = () => { if (!document.hidden) void checkVersion(); };
  const timer = setInterval(checkVisible, 60_000);
  document.addEventListener('visibilitychange', checkVisible);
  window.addEventListener('pageshow', checkVisible);
  window.addEventListener('pagehide', event => {
    if (event.persisted) return;
    clearInterval(timer);
    document.removeEventListener('visibilitychange', checkVisible);
    window.removeEventListener('pageshow', checkVisible);
  });
  if (document.readyState === 'complete') checkVisible();
}
