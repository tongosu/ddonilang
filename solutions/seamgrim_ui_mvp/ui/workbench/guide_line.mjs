import { uiMessage } from './display_locale.js';
import { noteEnd } from './source_notes.mjs';

// 길잡이 한 줄. 작품을 만든 사람이 시작 파일의 설정에 적은 말을 원문과 결과 위에 보인다.
//   설정 { 길잡이: "값을 바꾸고 다시 견주어 보세요.". }.
// 글자로만 넣는다. 주소도 꾸밈도 눌리거나 읽히지 않는다. 적지 않았으면 줄도 자리도 없다.

/** 원문에서 길잡이를 읽는다. 메모와 따옴표 속의 같은 글자는 세지 않는다. 메모의 끝은 엔진(lexer.rs)과 같다. */
export function guideText(source) {
  const text = String(source ?? ''), size = text.length;
  let at = 0, depth = 0, inSettings = false, previous = '', beforePrevious = '';
  while (at < size) {
    const here = text[at];
    if (/\s/.test(here)) { at += 1; continue; }
    const afterNote = noteEnd(text, at);
    if (afterNote > at) { at = afterNote; continue; }
    let word = here;
    if (here === '"') {
      let end = at + 1;
      while (end < size && text[end] !== '"') end += text[end] === '\\' ? 2 : 1;
      if (end >= size) return '';
      if (inSettings && depth === 1 && previous === ':' && beforePrevious === '길잡이') {
        return text.slice(at + 1, end).replace(/\\(["\\])/g, '$1').replace(/\s+/g, ' ').trim();
      }
      word = '""';
      at = end + 1;
    } else if (/[{}:.]/.test(here)) {
      if (here === '{') { if (depth === 0) inSettings = previous === '설정'; depth += 1; }
      if (here === '}') { depth = Math.max(0, depth - 1); if (depth === 0) inSettings = false; }
      at += 1;
    } else {
      let end = at + 1;
      while (end < size && !/[\s{}:."/?!]/.test(text[end])) end += 1;
      word = text.slice(at, end);
      at = end;
    }
    beforePrevious = previous;
    previous = word;
  }
  return '';
}

const STYLE = `
[data-guide-line] { display:flex; gap:4px 14px; align-items:baseline; margin:0 0 12px; padding:4px 12px; border-left:3px solid #2e6b45; background:var(--panel, #fff); }
[data-guide-line][hidden] { display:none !important; }
[data-guide-line] > p { flex:1 1 0; min-width:0; margin:0; font-size:18px; line-height:1.5; overflow-wrap:anywhere;
  display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:3; overflow:hidden; }
[data-guide-line][data-open] > p { display:block; }
[data-guide-line] > button { flex:0 0 auto; min-height:44px; white-space:nowrap; }
[data-guide-line] > button[hidden] { display:none; }
@media (max-width:720px), (max-height:500px) { [data-guide-line] { padding:4px 10px; } [data-guide-line] > p { font-size:16px; } }
@media (max-height:500px) { [data-guide-line] > p { -webkit-line-clamp:2; } }
[data-testid="bogae-panel"][data-full-view="on"][data-full-view-kind] > [data-guide-line][data-testid]:not([hidden]) { display:flex !important; flex:0 0 auto; max-height:40dvh; margin:0; overflow:auto; }
`;

/** layout 바로 앞에 줄을 둔다. panel: 전체 화면이 되는 결과 칸(없는 화면도 있다). readSource: 시작 파일의 지금 원문을 돌려주는 함수. 돌려받은 함수는 원문이 바뀌었을 때 부른다. */
export function mountGuideLine({ layout, panel = null, readSource }) {
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(STYLE);
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];

  const line = document.createElement('div'), words = document.createElement('p'), more = document.createElement('button');
  line.dataset.guideLine = '';
  line.dataset.testid = 'guide-line';
  line.hidden = true;
  more.type = 'button';
  more.dataset.sgButton = 'secondary';
  more.dataset.testid = 'guide-line-more';
  line.append(words, more);
  layout.before(line);

  const fit = () => {
    const open = line.hasAttribute('data-open'), key = open ? 'work.guide.less' : 'work.guide.more';
    more.hidden = !open && words.scrollHeight <= words.clientHeight + 1;
    more.dataset.displayKey = key;
    more.textContent = uiMessage(key);
    more.setAttribute('aria-expanded', String(open));
  };
  more.addEventListener('click', () => { line.toggleAttribute('data-open'); fit(); });
  new ResizeObserver(fit).observe(line);

  // 전체 화면 동안은 같은 줄을 결과 위로 옮긴다. 둘을 만들면 글이 갈린다.
  if (panel) new MutationObserver(() => {
    if (panel.dataset.fullView === 'on') { if (line.parentElement !== panel) panel.prepend(line); }
    else if (line.parentElement === panel) layout.before(line);
  }).observe(panel, { attributes: true, attributeFilter: ['data-full-view'] });

  return function refresh() {
    const text = guideText(readSource());
    if (words.textContent === text && line.hidden === !text) return;
    words.textContent = text;
    line.removeAttribute('data-open');
    line.hidden = !text;
    if (text) fit();
  };
}
