import { courseName } from './screen_r1_course_names.mjs';
import { mountWebReleaseNotice } from './web_release_notice.mjs';
import { markShelfWorkOpened, readShelfWork, shelfSnapshot, storeShelfWork } from './web_shelf_store.mjs';

const query = new URLSearchParams(location.search);
const practice = /^([1-4])(?:-(경제|수학|게임))?$/u.exec(query.get('fix') ?? '');
const inquiry = query.get('inquiry') === '1';
const courseInquiry = /^([1-4])-(물리|경제|수학|게임)$/u.exec(query.get('compare') ?? '');
const featured = query.get('first-course') === '1';
export const firstCourseProjectId = featured && query.size === 1 ? 'r1_course_1_물리' : null;
const shelfId = query.get('shelf');
const profile = 'v1-core-v25';
const sourcePath = '../../first_steps_rc1/course_domain_r2/초급01/첫계산/물리_두구간.또니';

export const customLearningStart = inquiry || courseInquiry !== null || featured || shelfId !== null || practice !== null;

export async function mountLearningFlow({ firstCourseOpened, readCurrent, readEditable, openWork }) {
  const heading = document.querySelector('[data-testid=cleanup-browser-heading]');
  const first = document.getElementById('first-course-entry');

  const shelfLink = document.createElement('a');
  shelfLink.href = './web_shelf.html';
  shelfLink.textContent = '보관함';
  shelfLink.dataset.sgButton = 'secondary';
  const tools = document.createElement('div');
  tools.className = 'sg-launch';
  const buttons = document.createElement('div');
  buttons.className = 'sg-launch-buttons';
  buttons.append(first, shelfLink);
  const help = document.createElement('div');
  help.className = 'sg-launch-help';
  help.append(document.querySelector('[data-testid=cleanup-startup-notice]'), document.querySelector('.sg-browse-more'));
  tools.append(buttons, help);
  heading.after(tools);
  const layout = document.querySelector('[data-testid=workbench-layout]');
  if (layout) mountWebReleaseNotice({anchor: layout, version: '__SEAMGRIM_WEB_RELEASE_SHA256__',
    readEditable: () => readEditable() ? readCurrent() : null});

  const menu = document.querySelector('.project-more-actions');
  const archive = document.createElement('button');
  archive.type = 'button';
  archive.textContent = '보관함에 넣기';
  const browseShelf = shelfLink.cloneNode(true);
  browseShelf.target = '_blank';
  browseShelf.rel = 'noopener';
  menu.append(archive, browseShelf);

  const status = document.createElement('p');
  status.setAttribute('role', 'status');
  status.hidden = true;
  menu.closest('details').after(status);
  archive.addEventListener('click', async () => {
    if (archive.disabled) return;
    archive.disabled = true;
    status.hidden = false;
    try {
      const { title, snapshot } = readCurrent();
      const row = await storeShelfWork(title, snapshot);
      status.textContent = `‘${row.name}’ 원문을 이 브라우저에 보관했습니다.`;
    } catch (error) {
      status.textContent = error.message;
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
    await openWork(row.name, shelfSnapshot(row.snapshot));
    if (shelfId !== null) {
      try { await markShelfWorkOpened(shelfId); }
      catch { status.hidden = false; status.textContent = '작품을 열었습니다. 최근 연 순서는 갱신하지 못했습니다.'; }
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
