// 보관은 Windows용 시작 프로그램이 한다. 웹에는 그것이 없으므로
// 되지 않는 단추를 거두고, 고친 원문을 파일로 받는 길을 보인다.
import { nativeSourceAvailable } from '../ui/runtime/native_source_transport.js';

const byId = id => document.getElementById(id);

function downloadSource() {
  const title = document.title.split(/[|·—]/)[0].replace(/[\\/:*?"<>|]/g, '').trim();
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([byId('source').value], { type: 'text/plain;charset=utf-8' }));
  link.download = `${title || '원문'}.ddn`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

function showWebNotice() {
  const saved = byId('saved');
  const row = saved.closest('.commands');
  for (const control of [byId('save'), saved, document.querySelector('label[for="saved"]'),
    byId('open'), byId('reopen'), byId('resume'), byId('save-status')]) {
    if (control) control.style.display = 'none';
  }
  const notice = document.createElement('p');
  notice.dataset.testid = 'web-save-notice';
  notice.style.margin = '0';
  notice.textContent = '웹에서는 보관할 수 없어요. 보관과 다시 열기는 Windows용 셈그림에서 됩니다. 고친 원문은 파일로 받아 두세요.';
  row.append(notice);
  // 블록 실험에는 원문을 받는 단추가 이미 있다.
  if (!/원문/.test(byId('download')?.textContent ?? '')) {
    const button = document.createElement('button');
    button.type = 'button';
    button.dataset.testid = 'web-source-download';
    button.textContent = '원문 내려받기';
    button.addEventListener('click', downloadSource);
    row.append(button);
  }
  for (const heading of document.querySelectorAll('h2, h3')) {
    if (/보관하고|저장과/.test(heading.textContent)) heading.append(' (Windows용)');
  }
}

// 확인하지 못하면 단추를 그대로 둔다. 되는 보관을 감추지 않는다.
nativeSourceAvailable().then(available => { if (!available) showWebNotice(); }, () => {});
