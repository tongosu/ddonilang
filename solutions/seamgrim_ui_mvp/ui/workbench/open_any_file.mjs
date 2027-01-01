import { uiMessage } from './display_locale.js';

// 파일을 고르는 곳을 하나로 모은다. 읽고 검사하고 여는 일은 원래 하던 곳이 그대로 한다.
const hand = (input, files) => {
  const box = new DataTransfer();
  for (const file of files) box.items.add(file);
  input.files = box.files;
  input.dispatchEvent(new Event('change', { bubbles: true }));
};
const isSource = file => /\.(?:ddn|또니)$/iu.test(file.name);

/** 어느 말씨인지 글로 짐작해 정하지 않는다. 한글이 없는 한자·가나 원문만 사람에게 묻는다. */
export const mayBeJapanese = text => /[\u3040-\u30ff]/u.test(text) || /\p{Script=Han}/u.test(text) && !/\p{Script=Hangul}/u.test(text);

/** 작품 자료 파일의 갈래. 모르는 것은 원래의 가져오기가 까닭을 말하게 넘긴다. */
export function jsonKind(value, text) {
  if (value?.format === 'seamgrim.web-shelf.v1') return 'shelf';
  if (value?.format === 'seamgrim.work-copy-file.v0-trial') return 'copy';
  if (((value?.schema === 'seamgrim.project_snapshot_artifact.v3' && value?.project_snapshot?.schema === 'ddn.saved_runtime_project.v1') || value?.project_snapshot?.schema === 'ddn.saved_runtime_project.v2') && text.includes('data/물장부.csv')) return 'water';
  return 'project';
}

function askLanguage() {
  return new Promise(done => {
    const dialog = document.createElement('dialog'), words = document.createElement('p');
    dialog.dataset.testid = 'open-language';
    words.textContent = uiMessage('open.language');
    dialog.setAttribute('aria-label', words.textContent);
    dialog.append(words);
    for (const [value, key] of [['ja', 'open.ja'], ['ko', 'open.ko'], ['', 'open.cancel']]) {
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = uiMessage(key);
      button.value = value;
      button.addEventListener('click', () => dialog.close(value));
      dialog.append(button, ' ');
    }
    dialog.addEventListener('cancel', () => { dialog.returnValue = ''; });
    dialog.addEventListener('close', () => { dialog.remove(); done(dialog.returnValue); });
    document.body.append(dialog);
    dialog.showModal();
  });
}

/** 열지 못한 까닭은 개발자 보기에만 두지 않고 그 자리에서 말한다. */
export function tellNotOpened(text) {
  const dialog = document.createElement('dialog'), words = document.createElement('p'), close = document.createElement('button');
  dialog.dataset.testid = 'open-failed';
  words.id = 'open-failed-words';
  words.textContent = text;
  words.style.overflowWrap = 'anywhere';
  dialog.setAttribute('aria-labelledby', words.id);
  close.type = 'button';
  close.textContent = uiMessage('close');
  close.addEventListener('click', () => dialog.close());
  dialog.addEventListener('close', () => dialog.remove());
  dialog.append(words, close);
  document.body.append(dialog);
  dialog.showModal();
}

export function mountOpenAnyFile({ opener, openSource, openMany, openShelfFile, openCopyFile, waterInput, projectInput, fail }) {
  const picker = document.createElement('input');
  picker.type = 'file';
  picker.multiple = true;
  picker.accept = '.ddn,.또니,.json,application/json';
  picker.hidden = true;
  picker.dataset.testid = 'open-any-file';
  document.body.append(picker);
  opener.addEventListener('click', () => picker.click());
  picker.addEventListener('change', async () => {
    const files = [...picker.files];
    picker.value = '';
    if (!files.length) return;
    try {
      if (files.every(isSource)) {
        if (files.length > 1) { const input = openMany(); hand(input, files); return; }
        const text = new TextDecoder().decode(await files[0].slice(0, 2_000_000).arrayBuffer());
        const language = mayBeJapanese(text) ? await askLanguage() : 'ko';
        if (language) openSource(language, input => hand(input, files));
        return;
      }
      if (files.length > 1) throw new Error(uiMessage('open.mixed'));
      const [file] = files;
      if (!/\.json$/iu.test(file.name)) throw new Error(uiMessage('open.unknown'));
      let kind = 'project';
      if (file.size <= 64 * 1024 * 1024) {
        const text = await file.text();
        try { kind = jsonKind(JSON.parse(text), text); } catch { /* 깨진 글은 가져오기가 까닭을 말한다. */ }
      }
      if (kind === 'shelf') await openShelfFile(file);
      else if (kind === 'copy') await openCopyFile(file);
      else if (kind === 'water') hand(waterInput(), files);
      else hand(projectInput, files);
    } catch (error) { fail(error); }
  });
}
