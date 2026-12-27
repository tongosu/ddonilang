import { uiMessage } from '../display_locale.js';

/** 그림이 그릴 것이 있을 때만 단추를 보인다. 끄면 그림만 감추고 실행과 출력은 그대로 둔다. */
export function withViewSwitch(runRoot, name, show) {
  const place = `seamgrim.view-off.${name}`;
  const view = runRoot.querySelector(`[data-testid="${name}"]`), button = document.createElement('button');
  button.type = 'button'; button.dataset.testid = `${name}-switch`; button.style.marginBlock = '8px';
  view.before(button);
  let off = false;
  try { off = localStorage.getItem(place) === '1'; } catch { /* 저장소가 막힌 브라우저에서는 켜진 채로 시작한다 */ }
  const paint = () => {
    button.hidden = view.hidden;
    view.style.display = off ? 'none' : '';
    button.setAttribute('aria-pressed', String(!off));
    button.dataset.displayKey = `viewSwitch.${name}.${off ? 'on' : 'off'}`;
    button.textContent = uiMessage(button.dataset.displayKey);
  };
  button.addEventListener('click', () => {
    off = !off;
    try { off ? localStorage.setItem(place, '1') : localStorage.removeItem(place); } catch { /* 이번 화면에서만 듣는다 */ }
    paint();
  });
  paint();
  return record => { try { return show(record); } finally { paint(); } };
}
