import { currentDisplayLocale, uiMessage, DISPLAY_TABLES } from './display_locale.js';
import { courseName } from './screen_r1_course_names.mjs';
import { mountWebReleaseNotice } from './web_release_notice.mjs';
import { askToKeepStorage } from './keep_storage.mjs';
import { markShelfWorkOpened, readShelfWork, shelfSnapshot, keepShelfWork } from './web_shelf_store.mjs';
import { rememberShelfRow } from './shelf_memory.mjs';
import { shelfRowOf, shelfTime } from './shelf_memory.mjs';

const query = new URLSearchParams(location.search);
query.delete('ui');
const practice = /^([1-4])(?:-(경제|수학|게임))?$/u.exec(query.get('fix') ?? '');
const inquiry = query.get('inquiry') === '1';
const courseInquiry = /^([1-4])-(물리|경제|수학|게임)$/u.exec(query.get('compare') ?? '');
const featured = query.get('first-course') === '1';
export const firstCourseProjectId = featured && query.size === 1 ? 'r1_course_1_물리' : null;
const shelfId = query.get('shelf');
const profile = 'v1-core-v25';
const sourcePath = '../../first_steps_rc1/course_domain_r2/초급01/첫계산/물리_두구간.또니';

export const customLearningStart = inquiry || courseInquiry !== null || featured || shelfId !== null || practice !== null;

export async function mountLearningFlow({ drafts, firstCourseOpened, workCopies, readCurrent, readEditable, openWork, replaceFiles, reopenSaved }) {
  const heading = document.querySelector('[data-testid=cleanup-browser-heading]');
  const first = document.getElementById('first-course-entry');

  const shelfLink = document.createElement('a');
  shelfLink.href = './web_shelf.html';
  shelfLink.textContent = uiMessage('shelf.title');
  shelfLink.dataset.displayKey = 'shelf.title';
  shelfLink.dataset.sgButton = 'secondary';
  const tools = document.createElement('div');
  tools.className = 'sg-launch';
  const buttons = document.createElement('div');
  buttons.className = 'sg-launch-buttons';
  buttons.append(first, document.querySelector('[data-testid=cleanup-open-file]'), shelfLink);
  const help = document.createElement('div');
  help.className = 'sg-launch-help';
  help.append(document.querySelector('[data-testid=cleanup-startup-notice]'), document.querySelector('.sg-browse-more'));
  tools.append(buttons, help);
  heading.after(tools);
  const layout = document.querySelector('[data-testid=workbench-layout]');
  if (layout) mountWebReleaseNotice({anchor: layout, version: '991ea3aa40f75d04b61f77e86653eb36955f46d5dec3b44312b20aee81de61b7',
    readEditable: () => readEditable() ? readCurrent() : null});

  const menu = document.querySelector('[data-testid="save-menu-actions"]');
  const archive = document.createElement('button');
  archive.type = 'button';
  archive.textContent = uiMessage('shelf.archive');
  archive.dataset.displayKey = 'shelf.archive';
  archive.dataset.testid = 'work-shelf-keep';
  const browseShelf = shelfLink.cloneNode(true);
  browseShelf.target = '_blank';
  browseShelf.rel = 'noopener';
  menu.prepend(archive);
  menu.append(browseShelf);
  const paintShelfLinks = () => {
    const href = './web_shelf.html?ui=' + encodeURIComponent(currentDisplayLocale());
    shelfLink.href = browseShelf.href = href;
    shelfLink.textContent = browseShelf.textContent = uiMessage('shelf.title');
    archive.textContent = uiMessage('shelf.archive');
  };
  document.addEventListener('ddn-display-locale-change', paintShelfLinks);
  paintShelfLinks();

  const status = document.createElement('p');
  status.setAttribute('role', 'status');
  status.hidden = true;
  document.querySelector('[data-testid="project-more-menu"]').after(status);
  // 되돌리기: 이 작품을 보관한 적이 있으면 그 원문으로, 아니면 다른 저장본으로, 그것도 없으면 까닭을 말한다.
  const putBack = document.createElement('button');
  putBack.type = 'button';
  putBack.dataset.testid = 'project-reopen-undo';
  putBack.hidden = true;
  status.after(putBack);
  let edited = null;
  const say = (key, values) => { status.hidden = false; status.textContent = uiMessage(key, values); };
  const forget = () => { edited = null; putBack.hidden = true; };
  document.querySelector('#source-editor').addEventListener('input', forget);
  // 다른 작품을 열면 앞 작품의 단추와 글을 거둔다.
  document.addEventListener('ddn-project-changed', () => { forget(); status.hidden = true; status.textContent = ''; });
  putBack.addEventListener('click', () => {
    if (edited && edited.id === readCurrent().id) { replaceFiles(edited.files); say('shelf.restore.undone'); }
    forget();
  });
  document.querySelector('[data-testid=project-reopen]').addEventListener('click', async () => {
    forget();
    const now = readCurrent(), row = shelfRowOf(now.id);
    try {
      if (!row) {
        if (!await reopenSaved()) say('shelf.restore.none');
        return;
      }
      const files = row.snapshot.files, time = shelfTime(row.at, currentDisplayLocale());
      const text = list => JSON.stringify(list.map(file => [file.path, file.source]).sort());
      if (text(files) === text(now.snapshot.files)) { say('shelf.restore.same', { time }); return; }
      if (JSON.stringify(files.map(file => file.path).sort()) !== JSON.stringify(now.snapshot.files.map(file => file.path).sort())) {
        say('shelf.restore.structure');
        return;
      }
      replaceFiles(files);
      edited = { id: now.id, files: now.snapshot.files };
      putBack.textContent = uiMessage('shelf.restore.undo');
      putBack.hidden = false;
      say('shelf.restore.done', { time });
    } catch (error) {
      status.hidden = false;
      status.textContent = String(error?.message ?? error).replace(/^E_[A-Z0-9_]+:\s*/, '');
    }
  });
  archive.addEventListener('click', async () => {
    if (archive.disabled) return;
    archive.disabled = true;
    status.hidden = false;
    status.textContent = '';
    let attemptedProfile = '';
    try {
      const { id: projectId, title, snapshot } = readCurrent();
      attemptedProfile = snapshot.profile;
      drafts?.beginSave('shelf');
      const { row, already } = await keepShelfWork(title, snapshot);
      void askToKeepStorage();
      drafts?.saved('shelf');
      rememberShelfRow(projectId, row);
      const titleKey = 'browse.card.' + projectId + '.title';
      const name = row.name === DISPLAY_TABLES.ko[titleKey]
        ? DISPLAY_TABLES[currentDisplayLocale()][titleKey] ?? row.name
        : row.name;
      status.textContent = uiMessage(already ? 'shelf.already' : 'shelf.archived', {name});
      await workCopies?.shelfStored(row.id).catch(() => {});
    } catch (error) {
      drafts?.failed('shelf');
      status.textContent = attemptedProfile === 'v1-core-v25-ja-base-r1'
        ? String(error.message) + ' · ' + uiMessage('shelf.saveToDevice')
        : error.message;
    } finally {
      archive.disabled = false;
    }
  });

  if (!customLearningStart || firstCourseOpened) return;
  try {
    let row;
    if (shelfId !== null) {
      row = await readShelfWork(shelfId);
      if (!row) throw new Error('웹 보관함에서 작품을 찾을 수 없습니다.');
    } else {
      const number = practice?.[1];
      const subject = practice?.[2];
      const path = courseInquiry ? `채비비교_${courseInquiry[0]}.또니` : inquiry ? '값하나를바꾸는첫계산.또니' : featured ? '물리_두구간.또니' : `고쳐보기_${number}장${subject ? '_'+subject : ''}.또니`;
      const response = await fetch(featured && !inquiry && !courseInquiry ? sourcePath : `./learning_practice/${path}`);
      if (!response.ok) throw new Error('교재 원문을 불러오지 못했습니다.');
      const source = new TextDecoder('utf-8', { fatal: true }).decode(await response.arrayBuffer());
      row = { name: courseInquiry ? `초급 ${courseInquiry[1]}장 · 채비 비교 (${courseInquiry[2]})` : inquiry ? '초급 1장 · 값 하나를 바꾸는 첫 계산' : featured ? courseName(path).title : `초급 ${number}장 · ${subject ? subject+' ' : ''}고쳐 보기`,
        snapshot: { profile, entry: path, files: [{ path, source }] } };
    }
    await openWork(row.name, shelfSnapshot(row.snapshot),
      shelfId !== null ? id => workCopies?.shelfOpened(shelfId, id).catch(() => {}) : undefined);
    if (shelfId !== null) rememberShelfRow(readCurrent().id, row);
    if (shelfId !== null) {
      try { await markShelfWorkOpened(shelfId); }
      catch { status.hidden = false; status.textContent = uiMessage('shelf.recentFailed'); }
    }
    if (courseInquiry && shelfId === null) {
      document.querySelector('[data-temp="count"]').value = courseInquiry[1]==='3'?'3':'1';
      status.hidden = false;
      status.textContent = '먼저 실행한 뒤 채비 값 하나를 바꾸고 ‘다시 실행’을 누르세요.';
    }
    if (practice && !courseInquiry && !inquiry && !featured && shelfId === null) {
      document.querySelector('[data-temp="count"]').value = practice[1] === '3' ? '3' : '1';
      status.hidden = false;
      status.textContent = '실행해 오류가 난 줄을 찾고, 원문을 고친 뒤 다시 실행하세요.';
    }
  } catch (error) {
    status.hidden = false;
    status.textContent = error.message;
  }
}
