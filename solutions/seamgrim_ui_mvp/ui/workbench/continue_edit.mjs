import { uiMessage } from './display_locale.js';

// 첫 화면 맨 위의 한 줄. 이미 있는 편집 복구 자료를 읽기만 한다. 누르기 전에는 아무것도 열지 않는다.
export function mountContinueEdit({ pending, titleOf, openKnown, openSource, restore, showWork, opened = () => {} }) {
  const browser = document.querySelector('[data-testid="cleanup-browser"]');
  const heading = document.querySelector('[data-testid="cleanup-browser-heading"]');
  const line = document.createElement('section');
  line.className = 'sg-continue';
  line.dataset.testid = 'continue-edit';
  line.hidden = true;
  const words = document.createElement('p'), go = document.createElement('button'), later = document.createElement('button');
  words.setAttribute('role', 'status');
  go.type = later.type = 'button';
  go.dataset.testid = 'continue-edit-open';
  go.dataset.sgButton = 'primary';
  line.append(words, go, later);
  // 머리글 줄 안이 아니라 그 위에 온 너비로 둔다.
  let top = heading;
  while (top.parentElement !== browser) top = top.parentElement;
  top.before(line);
  let current = null;
  // 목록에 없는 작품은 이름이 파일 이름뿐이라, 어느 글인지 알 수 있게 첫 줄을 함께 보인다.
  const firstLine = work => {
    if (titleOf(work.project_id)) return '';
    const text = work.files[0].text.split('\n').map(row => row.trim()).find(row => row && !row.startsWith('//')) ?? '';
    const letters = [...text];
    return text ? ' ' + uiMessage('continue.line', { line: letters.length > 40 ? letters.slice(0, 40).join('') + '…' : text }) : '';
  };
  const dismissed = new Set();
  function paint() {
    let works = [];
    try { works = pending().filter(work => !dismissed.has(JSON.stringify(work))); } catch { /* 저장소가 막혀도 첫 화면은 열린다. */ }
    current = works[0] ?? null;
    const mark = current ? JSON.stringify(current) : '';
    line.hidden = !current;
    if (!current) return;
    line.dataset.mark = mark;
    words.textContent = uiMessage('continue.words', { title: titleOf(current.project_id) || current.files[0].path.split('/').pop().replace(/\.(?:또니|ddn)$/u, '') })
      + firstLine(current)
      + (works.length > 1 ? ' ' + uiMessage('continue.more', { count: works.length - 1 }) : '');
    go.textContent = uiMessage('continue.open');
    later.textContent = uiMessage('work.recovery.later');
  }
  later.addEventListener('click', () => { dismissed.add(line.dataset.mark); paint(); });
  async function openWork(chosen) {
      if (titleOf(chosen.project_id)) { await openKnown(chosen.project_id); await restore(); showWork(); }
      else await openSource(words.dataset.title || chosen.files[0].path.split('/').pop().replace(/\.(?:또니|ddn)$/u, ''),
        { profile: chosen.profile, entry: chosen.files[0].path, root: '', files: chosen.files.map(file => ({ path: file.path, role: 'main', source: file.text })) });
      opened(chosen.project_id);
  }
  go.addEventListener('click', async () => {
    const chosen = current;
    if (!chosen) return;
    go.disabled = true;
    try { await openWork(chosen); } catch (error) { words.textContent = String(error?.message ?? error); }
    finally { go.disabled = false; }
  });
  document.addEventListener('ddn-display-locale-change', paint);
  new MutationObserver(() => { if (!browser.hidden) paint(); }).observe(browser, { attributes: true, attributeFilter: ['hidden'] });
  paint();
  // 작업대의 알림도 같은 길로 연다. 여러 파일 작품은 뿌리를 알 수 없어 열지 않는다.
  return { can: work => Boolean(work && (titleOf(work.project_id) || work.files.length === 1)), openWork,
    words: work => uiMessage('continue.words', { title: titleOf(work.project_id) || work.files[0].path.split('/').pop().replace(/\.(?:또니|ddn)$/u, '') }) + firstLine(work) };
}
