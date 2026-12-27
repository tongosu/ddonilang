// 언제 남길지, 남기지 못했을 때 묻기, 목록, 새 작품으로 열기. 원문을 덮거나 저절로 실행하지 않는다.
import { currentDisplayLocale, uiMessage } from './display_locale.js';
import { askToKeepStorage } from './keep_storage.mjs';
import { copyFileText, copyIsIntact, findLine, listCopies, makeCopy, nameCopy, readCopy, readCopyFile, rememberLine, removeCopy, storeCopy } from './work_copies_store.mjs';
import { removeResultsOf, resultKeys, sweepResults, withRoom } from './work_copy_results_store.mjs';

const make = (tag, properties = {}, ...children) => {
  const element = Object.assign(document.createElement(tag), properties);
  element.append(...children);
  return element;
};
const saveFile = (name, text) => {
  const link = make('a', { href: URL.createObjectURL(new Blob([text], { type: 'application/json' })), download: name });
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
};
const reasonKey = { run: 'copies.reason.run', open: 'copies.reason.open', change: 'copies.reason.change', first: 'copies.reason.first', otherTab: 'copies.reason.otherTab', cleared: 'copies.reason.cleared', browserOnly: 'copies.reason.browserOnly' };

/** readWork: 지금 작품을 한 번에 읽는다. openWork: 받은 묶음을 새 작품으로 연다. */
/** noteCopy, describe: 남긴 것에 실행 결과를 잇는 쪽이 있으면 쓴다. */
export function createWorkCopies({ readWork, openWork, noteCopy = () => {}, describe = () => [] }) {
  const lines = new Map();
  let withoutCopies = false, pending = false, alreadyAsked = false;
  const lineOf = work => lines.get(work.projectId) ?? `project:${work.projectId}`;
  const fileName = copy => `${copy.title.replace(/[\\/:*?"<>|\u0000-\u001f]/g, '_').slice(0, 60)}_${new Date(copy.at).toISOString().slice(0, 16).replace(/[-:]/g, '')}.seamgrim-copy.json`;

  function ask(copy, error) {
    return new Promise(resolve => {
      const answer = value => { dialog.close(); dialog.remove(); resolve(value); };
      const button = (key, value) => {
        const element = make('button', { type: 'button', textContent: uiMessage(key) });
        element.dataset.copyAnswer = value;
        element.addEventListener('click', () => answer(value));
        return element;
      };
      const why = error?.copyCode === 'full' || error?.name === 'QuotaExceededError' ? 'copies.why.full'
        : error?.copyCode === 'large' ? 'copies.why.large' : 'copies.why.other';
      const dialog = make('dialog', { className: 'work-copies-ask' },
        make('h2', { textContent: uiMessage('copies.failed') }), make('p', { textContent: uiMessage(why) }),
        make('div', { className: 'work-copies-actions' }, ...(copy ? [button('copies.answer.file', 'file')] : []),
          button('copies.answer.without', 'without'), button('copies.answer.stop', 'stop')));
      dialog.dataset.testid = 'work-copies-ask';
      dialog.addEventListener('cancel', event => { event.preventDefault(); answer('stop'); });
      document.body.append(dialog);
      dialog.showModal();
    });
  }

  /** 계속해도 되면 true. 사람이 그만두거나, 앞의 물음이 아직 열려 있으면 false. */
  async function before(reason) {
    if (pending) return false;
    if (withoutCopies || alreadyAsked) return true;
    pending = true;
    let copy = null;
    try {
      let work = await readWork(reason);
      if (!work?.edited) return true;
      for (let attempt = 0; ; attempt += 1) {
        copy = await makeCopy({ ...work, line: lineOf(work), reason });
        const again = await readWork(reason);
        if (again.stamp === work.stamp) break;
        if (attempt === 2) throw new Error('source kept changing');
        work = again;
      }
      const kept = await withRoom(() => storeCopy(copy));
      void askToKeepStorage();
      noteCopy({ copy: kept.copy, fresh: kept.stored, projectId: work.projectId, reason });
      return true;
    } catch (error) {
      const answer = await ask(copy, error);
      if (answer === 'file') saveFile(fileName(copy), await copyFileText(copy));
      if (answer === 'without') withoutCopies = true;
      return answer !== 'stop';
    } finally { pending = false; }
  }

  /** 다른 탭에서 쓰던 글(otherTab)이나 다 지우기 앞의 글(cleared)을 남긴다. 묻는 창은 띄우지 않는다. 남겼으면 true. */
  async function keepDraft(draft, reason = 'otherTab') {
    const work = await readWork('otherTab');
    if (work?.projectId !== draft.project_id) return false;
    const text = new Map(draft.files.map(file => [file.path, file.text]));
    const files = work.files.filter(file => text.has(file.path)).map(file => ({ ...file, source: text.get(file.path) }));
    if (files.length !== draft.files.length) return false;
    await withRoom(async () => storeCopy(await makeCopy({ ...work, files, lock: { ...work.lock, matched: false }, line: lineOf(work), reason })));
    void askToKeepStorage();
    return true;
  }

  async function openCopy(copy) {
    const title = uiMessage('copies.openedTitle', { name: copy.title });
    alreadyAsked = true;
    try { await openWork(title, { profile: copy.profile, root: copy.root, entry: copy.entry,
      files: copy.files.map(({ path, role, source }) => ({ path, role, source })) }, projectId => lines.set(projectId, copy.line)); }
    finally { alreadyAsked = false; }
  }

  const list = make('div', { className: 'work-copies-list' });
  const message = make('p'); message.setAttribute('role', 'status');
  const dialog = make('dialog', { className: 'work-copies' });
  dialog.dataset.testid = 'work-copies';
  const firstDifference = (copy, work) => {
    const now = new Map(work.files.map(file => [file.path, file.source]));
    for (const file of copy.files) {
      const lines = String(file.source).split('\n'), other = now.get(file.path)?.split('\n');
      if (!other) return `${file.path}`;
      const at = lines.findIndex((line, index) => line !== other[index]);
      if (at >= 0) return `${at + 1}: ${lines[at].trim()}`;
      if (other.length !== lines.length) return `${lines.length + 1}: `;
      now.delete(file.path);
    }
    return now.size ? [...now.keys()][0] : '';
  };
  async function paint() {
    let copies, work = await readWork('list');
    const results = await resultKeys().catch(() => []);
    try { copies = await listCopies(); }
    catch { list.replaceChildren(make('p', { textContent: uiMessage('copies.unreadable') })); return; }
    await sweepResults(results, copies.map(copy => copy.id)).catch(() => {});
    const line = lineOf(work), rows = [...copies.filter(copy => copy.line === line), ...copies.filter(copy => copy.line !== line)];
    const time = new Intl.DateTimeFormat(currentDisplayLocale(), { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' });
    list.replaceChildren(...await Promise.all(rows.map(async copy => {
      const intact = await copyIsIntact(copy).catch(() => false), own = copy.line === line;
      const row = make('article', { className: 'work-copies-row' });
      row.dataset.copyId = copy.id; row.dataset.intact = String(intact);
      const act = (key, run) => {
        const button = make('button', { type: 'button', textContent: uiMessage(key) });
        button.dataset.copyAction = key.split('.').at(-1);
        button.addEventListener('click', async () => {
          button.disabled = true; message.textContent = '';
          try { await run(); } catch { message.textContent = uiMessage('copies.actionFailed'); } finally { button.disabled = false; }
        });
        return button;
      };
      const difference = intact ? (own ? firstDifference(copy, work) : '') : '';
      row.append(make('strong', { textContent: copy.name || copy.title || '—' }),
        make('span', { textContent: `${time.format(copy.at)} · ${uiMessage(reasonKey[copy.reason] ?? 'copies.reason.run')}` }));
      if (!intact) row.append(make('p', { textContent: uiMessage('copies.broken') }));
      else if (own) row.append(make('code', { textContent: difference || uiMessage('copies.sameAsNow') }));
      if (copy.missing?.length) row.append(make('p', { textContent: uiMessage('copies.missing', { names: copy.missing.join(', ') }) }));
      if (copy.lock?.present && !copy.lock.matched) row.append(make('p', { textContent: uiMessage('copies.lockUnknown') }));
      row.append(...await describe(copy, intact), make('div', { className: 'work-copies-actions' },
        ...(intact ? [act('copies.action.open', async () => {
          const fresh = await readCopy(copy.id);
          if (!await copyIsIntact(fresh)) { await paint(); return; }
          if (!await before('open')) return;
          await openCopy(fresh); dialog.close();
        }), act('copies.action.name', async () => {
          const name = prompt(uiMessage('copies.namePrompt'), copy.name || copy.title)?.trim();
          if (name) { await nameCopy(copy.id, name.slice(0, 100)); await paint(); }
        })] : []),
        act('copies.action.file', async () => saveFile(intact ? fileName(copy) : 'broken.txt', intact ? await copyFileText(copy)
          : (copy.files ?? []).map(file => `# ${file?.path}\n${file?.source ?? ''}`).join('\n\n'))),
        act('copies.action.remove', async () => {
          if (confirm(uiMessage('copies.removeAsk'))) { await removeCopy(copy.id); await removeResultsOf(copy.id).catch(() => {}); await paint(); }
        })));
      return row;
    })));
    if (!rows.length) list.append(make('p', { textContent: uiMessage('copies.empty') }));
  }
  async function openFile(file) {
    const copy = await readCopyFile(await file.text());
    if (!await before('open')) return false;
    await openCopy(copy);
    return true;
  }
  function mount(menu) {
    const button = make('button', { type: 'button', textContent: uiMessage('copies.title') });
    button.dataset.displayKey = 'copies.title'; button.dataset.testid = 'work-copies-open';
    const close = make('button', { type: 'button', textContent: uiMessage('copies.close') });
    close.addEventListener('click', () => dialog.close());
    const input = make('input', { type: 'file', accept: '.json,application/json' }); input.dataset.testid = 'work-copies-file';
    input.addEventListener('change', async () => {
      const file = input.files[0]; input.value = ''; message.textContent = '';
      if (!file) return;
      try { if (await openFile(file)) dialog.close(); }
      catch (error) { message.textContent = uiMessage(error.copyCode === 'broken' ? 'copies.fileBroken' : 'copies.fileUnknown'); }
    });
    button.addEventListener('click', async () => {
      // 누른 단추는 더보기가 닫히면 사라진다. 창을 닫을 때 돌아올 자리로 더보기를 남긴다.
      const more = menu.closest('details');
      if (menu.contains(document.activeElement)) more.querySelector('summary')?.focus();
      more.open = false; message.textContent = '';
      dialog.replaceChildren(make('h2', { textContent: uiMessage('copies.title') }), make('p', { textContent: uiMessage('copies.onlyHere') }),
        message, list, make('label', {}, `${uiMessage('copies.openFile')} `, input), close);
      close.textContent = uiMessage('copies.close');
      await paint(); dialog.showModal();
    });
    menu.append(button); document.body.append(dialog);
  }
  return { before, keepDraft, mount, openFile,
    async shelfStored(rowId, work = null) { await rememberLine(`shelf:${rowId}`, lineOf(work ?? await readWork('list'))); },
    async shelfOpened(rowId, projectId) { lines.set(projectId, await findLine(`shelf:${rowId}`) ?? `shelf:${rowId}`); } };
}
