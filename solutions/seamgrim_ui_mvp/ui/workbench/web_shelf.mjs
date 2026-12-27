import { DISPLAY_LOCALES, DISPLAY_STORAGE_KEY, uiMessage } from './display_locale.js';
import { deleteShelfWork, importShelfFile, listShelf, renameShelfWork, shelfFile, shelfPreview } from './web_shelf_store.mjs';

const list = document.querySelector('ul');
const status = document.querySelector('[role=status]');
const rename = document.querySelector('form');
const remove = document.querySelector('#remove-work');
const picker = document.querySelector('input[type=file]');
const search = document.querySelector('[data-shelf-search]');
const sort = document.querySelector('[data-shelf-sort]');
const requested = new URL(location.href).searchParams.get('ui');
let remembered;
try { remembered = localStorage.getItem(DISPLAY_STORAGE_KEY); } catch { /* UI preference unavailable */ }
const locale = DISPLAY_LOCALES.includes(requested) ? requested : DISPLAY_LOCALES.includes(remembered) ? remembered : 'ko';
document.documentElement.lang = locale;
const text = (key, values = {}) => uiMessage(key, values, locale);
for (const node of document.querySelectorAll('[data-display-key]')) node.textContent = text(node.dataset.displayKey);
for (const node of document.querySelectorAll('[data-display-aria-key]')) node.setAttribute('aria-label', text(node.dataset.displayAriaKey));
const back = document.querySelector('a');
back.href = './index.html?ui=' + encodeURIComponent(locale);
const date = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'medium' });
const fold = value => value.normalize('NFC').toLocaleLowerCase('ko');
const newest = row => row.lastOpenedAt ?? 0;
let rows = [];
let pending = null;
let busy = false;

function closeAction({ focus = true } = {}) {
  const previous = pending;
  pending = null;
  rename.hidden = remove.hidden = true;
  if (focus) previous?.button.focus();
}

function button(label, handler) {
  const node = document.createElement('button');
  node.type = 'button';
  node.textContent = label;
  node.addEventListener('click', () => { if (!busy) handler(node); });
  return node;
}

async function refresh() {
  rows = await listShelf();
  renderList();
}

function renderList() {
  closeAction({ focus: false });
  list.after(rename, remove);
  const query = fold(search.value.trim());
  const matches = rows.filter(row => fold(row.name).includes(query));
  list.replaceChildren();
  if (!matches.length) {
    const message = document.createElement('li');
    message.textContent = query ? text('shelf.noMatches') : text('shelf.empty');
    list.append(message);
  }
  for (const row of matches.sort((a, b) =>
    (sort.value === 'recent' ? newest(b) - newest(a) : 0)
    || a.name.localeCompare(b.name, 'ko') || a.id.localeCompare(b.id))) {
    const item = document.createElement('li');
    const heading = document.createElement('h2');
    heading.textContent = row.name;
    const modified = document.createElement('p');
    modified.textContent = text('shelf.modified') + ' ';
    if (Number.isFinite(row.modifiedAt)) {
      const time = document.createElement('time');
      time.dateTime = new Date(row.modifiedAt).toISOString();
      time.textContent = date.format(row.modifiedAt);
      modified.append(time);
    } else {
      modified.append(text('shelf.noDate'));
    }
    const controls = document.createElement('div');
    controls.className = 'controls';
    const open = document.createElement('a');
    open.textContent = text('work.open');
    open.href = './index.html?shelf=' + encodeURIComponent(row.id) + '&ui=' + encodeURIComponent(locale);
    open.setAttribute('aria-label', text('shelf.openNamed', {name: row.name}));
    const change = button(text('shelf.rename'), opener => {
      closeAction({ focus: false });
      item.append(rename);
      pending = { kind: 'rename', id: row.id, button: opener };
      rename.hidden = false;
      rename.elements.workName.value = row.name;
      rename.elements.workName.select();
    });
    const download = button(text('shelf.export'), () => {
      const link = document.createElement('a');
      link.href = URL.createObjectURL(shelfFile(row));
      link.download = row.name.replace(/[<>:"/\\|?*]/g, '_') + '.셈그림보관.json';
      document.body.append(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(link.href), 1000);
      status.textContent = text('shelf.exported');
    });
    const erase = button(text('shelf.delete'), opener => {
      closeAction({ focus: false });
      item.append(remove);
      pending = { kind: 'delete', id: row.id, button: opener };
      remove.querySelector('p').textContent = text('shelf.deleteQuestion', {name: row.name});
      remove.hidden = false;
      remove.querySelector('[data-cancel]').focus();
    });
    controls.append(open, change, download, erase);
    const preview = document.createElement('p'), seen = shelfPreview(row, rows);
    preview.dataset.testid = 'shelf-preview';
    preview.append(text('shelf.lines', {count: seen.count}));
    if (seen.line) {
      const code = document.createElement('code');
      code.textContent = seen.line;
      preview.append(' · ', code);
    }
    preview.style.overflowWrap = 'anywhere';
    item.append(heading, modified, preview, controls);
    list.append(item);
  }
}

async function perform(operation, message) {
  if (busy) return;
  busy = true;
  try {
    await operation();
    closeAction({ focus: false });
    await refresh();
    status.textContent = message;
    picker.focus();
  } catch (error) {
    status.textContent = error.message;
  } finally {
    busy = false;
  }
}

rename.addEventListener('submit', event => {
  event.preventDefault();
  if (pending?.kind === 'rename') perform(() => renameShelfWork(pending.id, rename.elements.workName.value), text('shelf.renamed'));
});
remove.querySelector('[data-remove]').addEventListener('click', () => {
  if (pending?.kind === 'delete') perform(() => deleteShelfWork(pending.id), text('shelf.deleted'));
});
for (const cancel of document.querySelectorAll('[data-cancel]')) cancel.onclick = () => { if (!busy) closeAction(); };
document.addEventListener('keydown', event => { if (event.key === 'Escape' && !busy && pending) closeAction(); });
picker.addEventListener('change', () => {
  const file = picker.files[0];
  picker.value = '';
  if (file) perform(() => importShelfFile(file), text('shelf.imported'));
});
search.addEventListener('input', renderList);
sort.addEventListener('change', renderList);
refresh().catch(error => { status.textContent = error.message; });
