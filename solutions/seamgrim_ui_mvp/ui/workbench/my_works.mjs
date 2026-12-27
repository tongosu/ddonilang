// "내 작품"의 맨 앞에 새 작품 단추와, 이 브라우저 보관함에 넣은 작품을 보인다. 보관함은 읽기만 한다.
import { uiMessage, currentDisplayLocale } from './display_locale.js';
import { listShelf } from './web_shelf_store.mjs';
import { shelfTime } from './shelf_memory.mjs';

const make = (tag, text = '') => { const node = document.createElement(tag); node.textContent = text; return node; };

export function mountMyWorks({ newWork }) {
  const panel = document.querySelector('[data-testid="my-work-panel"]');
  if (!panel) return;
  const box = make('section'), start = make('button'), words = make('p'), list = make('ul');
  box.className = 'sg-my-works';
  box.dataset.testid = 'my-works';
  start.type = 'button';
  start.dataset.testid = 'my-works-new';
  start.dataset.sgButton = 'primary';
  start.addEventListener('click', newWork);
  words.setAttribute('role', 'status');
  box.append(start, words, list);
  panel.prepend(box);
  let asked = 0;
  async function paint() {
    const turn = ++asked;
    start.textContent = uiMessage('myWorks.new');
    let rows;
    try { rows = await listShelf(); }
    catch { if (turn === asked) { words.textContent = uiMessage('myWorks.unread'); list.replaceChildren(); panel.dataset.kept = 'unknown'; } return; }
    if (turn !== asked) return;
    const locale = currentDisplayLocale();
    rows = [...rows].sort((a, b) => (b.modifiedAt ?? 0) - (a.modifiedAt ?? 0));
    panel.dataset.kept = String(rows.length);
    words.textContent = uiMessage(rows.length ? 'myWorks.count' : 'myWorks.none', { count: rows.length });
    list.replaceChildren(...rows.map(row => {
      const item = make('li'), open = make('a', row.name);
      open.href = './index.html?' + new URLSearchParams({ shelf: row.id, ui: locale });
      open.dataset.shelfWork = row.id;
      item.append(open);
      if (row.modifiedAt) item.append(make('small', shelfTime(row.modifiedAt, locale)));
      return item;
    }));
  }
  document.addEventListener('ddn-shelf-memory', paint);
  document.addEventListener('ddn-display-locale-change', paint);
  // 다른 탭에서 보관했을 수 있으니 이 자리가 다시 보일 때 새로 읽는다.
  let seen = false;
  new IntersectionObserver(entries => { const now = entries.at(-1).isIntersecting; if (now && !seen) paint(); seen = now; }).observe(box);
  paint();
}
