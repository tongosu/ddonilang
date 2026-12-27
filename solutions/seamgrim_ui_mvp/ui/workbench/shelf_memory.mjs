// 지금 작품이 이 브라우저 보관함의 무엇과 이어지는지 기억한다. 보관함 자료는 바꾸지 않는다.
import { listShelf } from './web_shelf_store.mjs';

const links = new Map();
const kept = new Map();
const key = files => JSON.stringify([...files].map(file => [file.path, file.source]).sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0));
const changed = () => document.dispatchEvent(new CustomEvent('ddn-shelf-memory'));

function keep(row) {
  if (!Array.isArray(row?.snapshot?.files)) return;
  const at = Number.isFinite(row.modifiedAt) ? row.modifiedAt : 0;
  const name = key(row.snapshot.files);
  if (!kept.has(name) || kept.get(name).at <= at) kept.set(name, { id: row.id, name: row.name, at });
}

/** 보관했거나 보관함에서 연 작품을 지금 작품과 잇는다. */
export function rememberShelfRow(projectId, row) {
  keep(row);
  known?.add(row.id);
  links.set(projectId, { id: row.id, name: row.name, at: row.modifiedAt ?? 0, snapshot: row.snapshot });
  changed();
}
export function shelfRowOf(projectId) { return links.get(projectId) ?? null; }

/** same: 지금 원문과 글자까지 같은 보관본이 있다. */
export function shelfState(projectId, files) {
  const same = kept.get(key(files));
  if (same) return { same: true, at: same.at, name: same.name };
  const link = links.get(projectId);
  return link && (!known || known.has(link.id)) ? { same: false, at: link.at, name: link.name } : null;
}
export function shelfTime(at, locale) {
  const today = new Date().toDateString() === new Date(at).toDateString();
  return new Intl.DateTimeFormat(locale, today ? { hour: '2-digit', minute: '2-digit' }
    : { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }).format(at);
}

// 보관함을 읽지 못해도 작업대는 그대로 쓴다.
let known = null;
const reread = () => listShelf().then(rows => {
  kept.clear(); rows.forEach(keep); known = new Set(rows.map(row => row.id)); changed();
}, () => {});
reread();
document.addEventListener('visibilitychange', () => { if (!document.hidden) reread(); });
window.addEventListener('focus', reread);
