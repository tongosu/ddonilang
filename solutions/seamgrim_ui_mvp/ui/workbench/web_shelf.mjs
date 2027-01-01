import {beginnerBooks,beginnerNotice} from './beginner_books.mjs';
import {courseId,japaneseCourses,books, importBook, manageBook, readBook, bookMode} from './book_store.mjs';
import {bookLocale,bookWords} from './book_words.mjs';
import { DISPLAY_STORAGE_KEY, uiMessage } from './display_locale.js';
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
const locale = bookLocale(requested, remembered);
document.documentElement.lang = locale;
const text = (key, values = {}) => uiMessage(key, values, locale);
for (const node of document.querySelectorAll('[data-display-key]')) node.textContent = text(node.dataset.displayKey);
for (const node of document.querySelectorAll('[data-display-aria-key]')) node.setAttribute('aria-label', text(node.dataset.displayAriaKey));
const back = document.querySelector('a');
back.href = './index.html?browse=1&ui=' + encodeURIComponent(locale);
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
  toolTitle.textContent = bookWord.works + ' (' + rows.length + ')';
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
    open.href = './book.html?work=' + encodeURIComponent(row.id) + '&ui=' + encodeURIComponent(locale);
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

const bookWord=bookWords(locale);
search.setAttribute('aria-label',bookWord.find);
search.placeholder=bookWord.find;
const explanations={"en":{"초급01장":"How far did the ball roll?","초급02장":"Does the reading match the recorded value?","초급03장":"How far will the ball fall?","초급04장":"How many items qualify for free shipping?","초급05장":"Can we add three prices at once?","초급06장":"Can I afford everything with my allowance?","초급07장":"How many points for four stars?","초급08장":"When does the bonus start?","초급09장":"What is left after sharing equally?","초급10장":"Can we keep score across three rounds?","초급11장":"How many points in round two?","초급12장":"What is the sum from 1 to 100?","초급13장":"How many points to go?","초급14장":"Build a scoreboard","벽돌깨기":"Brick breaker","물방울":"Catch three drops from the eaves","중급1부_01장":"The ball’s parabola","중급1부_02장":"Price and profit","중급1부_03장":"Savings and interest","중급1부_04장":"Did we hit the wall?","중급1부_05장":"Speed and area","중급1부_06장":"Draw a house and a fence","중급1부_07장":"A student’s ledger","중급1부_08장":"Our class ledger","중급1부_09장":"One hundred dice rolls","중급1부_10장":"The bell and the light","중급1부_11장":"Choose a score card","중급1부_12장":"Taxes and vending machines","중급1부_13장":"An allowance account","중급1부_14장":"A closer look","중급1부_15장":"Previous positions and movement","중급1부_16장":"My maze","중급2부_01장":"Counting stairs","중급2부_02장":"The bell that opens the door","중급2부_03장":"Two days of temperatures","중급2부_04장":"Find a number on a receipt","중급2부_05장":"A scoreboard built with formulas","중급2부_06장":"A ledger in two parts","중급2부_07장":"A bilingual scoreboard","중급2부_08장":"Reopen the scoreboard tomorrow","중급2부_09장":"Things and fruit","중급2부_10장":"A shop that sends and receives requests","고급게임01장":"A boat reaches the island","고급게임02장":"Keys and doors","고급게임03장":"Through a locked door","고급게임04장":"Different choices on the same path","고급경제01장":"Reading a day’s sales table","고급경제02장":"How many sales cover the costs?","고급경제03장":"Seven days of ups and downs","고급물리01장":"What happens when you hang a weight?","고급물리02장":"Let go and it swings","고급물리03장":"Time for one complete swing","고급수학01장":"Moving a tower","고급수학02장":"A machine that compares rules","고급수학03장":"A number trick that always works","고급수학04장":"Recovering the number you thought of","명령줄01장":"Start with a one-line calculation","명령줄02장":"How many steps will the water last?","명령줄03장":"Save the answer to a file","명령줄04장":"Run in sequence or in parts","명령줄05장":"Resume from the step where you stopped","강낭콩":"Growing kidney beans","용돈기록장":"Pocket money ledger"},"ja":{"초급01장":"ボールは全部で何マス転がった？","초급02장":"センサーの値と記録した値は同じ？","초급03장":"ボールはどれだけ下がる？","초급04장":"何個注文すると送料無料になる？","초급05장":"3つの商品の値段をまとめて足せる？","초급06장":"お小遣いで全部買える？","초급07장":"星を4つ取ると何点？","초급08장":"何点からボーナスがもらえる？","초급09장":"均等に分けるといくつ余る？","초급10장":"3回分の得点を続けて記録する？","초급11장":"2回目は何点だった？","초급12장":"1から100まで足すといくつ？","초급13장":"目標まであと何点？","초급14장":"自分の得点板をつくる","벽돌깨기":"ブロック崩し","물방울":"軒先から落ちる水滴を3回受け止めよう","중급1부_01장":"ボールが描く放物線","중급1부_02장":"価格と利益","중급1부_03장":"貯金と利息","중급1부_04장":"壁に当たった？","중급1부_05장":"速さと面積","중급1부_06장":"家と柵を描く","중급1부_07장":"ある生徒の帳簿","중급1부_08장":"クラスの帳簿","중급1부_09장":"サイコロを100回振る","중급1부_10장":"鐘と光","중급1부_11장":"得点カードを選ぼう","중급1부_12장":"税金と自動販売機","중급1부_13장":"お小遣いの通帳","중급1부_14장":"細かく観察する","중급1부_15장":"前の位置と移動","중급1부_16장":"自分の迷路","중급2부_01장":"階段の数を数える","중급2부_02장":"ドアを開ける鐘","중급2부_03장":"2日間の気温表","중급2부_04장":"レシートから番号を探す","중급2부_05장":"数式でつくる得点板","중급2부_06장":"二つに分けた帳簿","중급2부_07장":"二つの言葉で読む得点板","중급2부_08장":"翌日に得点板を開き直す","중급2부_09장":"品物と果物","중급2부_10장":"頼みごとをやり取りする店","고급게임01장":"島に着いた船","고급게임02장":"鍵とドア","고급게임03장":"鍵のかかったドアを通り抜けた","고급게임04장":"同じ道で違う選択","고급경제01장":"一日分の売上表を読む","고급경제02장":"何個売れば元が取れる？","고급경제03장":"日ごとに変わる一週間","고급물리01장":"おもりをつるすと","고급물리02장":"手を放すと揺れる","고급물리03장":"一往復にかかる時間","고급수학01장":"塔を移す","고급수학02장":"規則を比べる機械","고급수학03장":"いつでも当たる数の手品","고급수학04장":"思い浮かべた数を当てる","명령줄01장":"一行の計算から","명령줄02장":"水がもつのは何ステップまで？","명령줄03장":"答えをファイルに保存する","명령줄04장":"続けて実行、分けて実行","명령줄05장":"止めたステップから再開する","강낭콩":"インゲン豆を育てる","용돈기록장":"お小遣い帳"}};
function explain(link,name){
 const label=explanations[locale]?.[name];
 if(!label)return;
 const gloss=document.createElement('small');
 gloss.className='book-gloss';gloss.lang=locale;gloss.textContent=label;
 link.firstElementChild.lang='ko';
 link.firstElementChild.after(gloss);
}

back.removeAttribute('data-display-key');
back.textContent=({ko:'옛 수업',en:'Earlier lessons',ja:'以前の授業'})[locale]??'Earlier lessons';
document.querySelector('h1').textContent=bookWord.shelfTitle;
const titles={"중급1부_01장": ["중급 1부 1장 · 공이 그리는 포물선", 14], "중급1부_02장": ["중급 1부 2장 · 가격과 이익", 14], "중급1부_03장": ["중급 1부 3장 · 저금과 이자", 14], "중급1부_04장": ["중급 1부 4장 · 벽에 닿았나?", 16], "중급1부_05장": ["중급 1부 5장 · 속력과 넓이", 16], "중급1부_06장": ["중급 1부 6장 · 집과 울타리 그리기", 15], "중급1부_07장": ["중급 1부 7장 · 한 학생의 장부", 16], "중급1부_08장": ["중급 1부 8장 · 우리 반 장부", 16], "중급1부_09장": ["중급 1부 9장 · 주사위 백 번", 8], "중급1부_10장": ["중급 1부 10장 · 종과 불빛", 16], "중급1부_11장": ["중급 1부 11장 · 점수 카드를 골라요", 12], "중급1부_12장": ["중급 1부 12장 · 세금과 자판기", 16], "중급1부_13장": ["중급 1부 13장 · 용돈 통장", 16], "중급1부_14장": ["중급 1부 14장 · 촘촘히 보기", 11], "중급1부_15장": ["중급 1부 15장 · 지난자리와 이동", 16], "중급1부_16장": ["중급 1부 16장 · 내 미로", 11], "중급2부_01장": ["중급 2부 1장 · 계단 수 세기", 10], "중급2부_02장": ["중급 2부 2장 · 문을 여는 종", 16], "중급2부_03장": ["중급 2부 3장 · 이틀의 기온표", 14], "중급2부_04장": ["중급 2부 4장 · 영수증에서 번호 찾기", 16], "중급2부_05장": ["중급 2부 5장 · 수식으로 만드는 점수판", 9], "중급2부_06장": ["중급 2부 6장 · 둘로 나눈 장부", 14], "중급2부_07장": ["중급 2부 7장 · 두 말로 읽는 점수판", 16], "중급2부_08장": ["중급 2부 8장 · 다음 날 다시 여는 점수판", 16], "중급2부_09장": ["중급 2부 9장 · 물건과 과일", 15], "초급01장": ["초급 1장 · 공은 모두 몇 칸을 굴렀을까?", 9], "초급02장": ["초급 2장 · 센서가 읽은 값과 적은 값은 같을까?", 9], "초급03장": ["초급 3장 · 공은 얼마나 낮아질까?", 17], "초급04장": ["초급 4장 · 몇 개를 주문하면 배송비가 없어질까?", 9], "초급05장": ["초급 5장 · 물건 세 개의 값을 한꺼번에 더할까?", 10], "초급06장": ["초급 6장 · 용돈으로 모두 살 수 있을까?", 17], "초급07장": ["초급 7장 · 별을 네 개 잡으면 몇 점일까?", 12], "초급08장": ["초급 8장 · 몇 점부터 보너스를 받을까?", 9], "초급09장": ["초급 9장 · 똑같이 나누고 몇 개 남을까?", 16], "초급10장": ["초급 10장 · 세 판의 점수를 이어서 모을까?", 19], "초급11장": ["초급 11장 · 둘째 판에는 몇 점을 얻었을까?", 15], "초급12장": ["초급 12장 · 1부터 100까지 더하면 얼마일까?", 16], "초급13장": ["초급 13장 · 목표까지 몇 점이 남았을까?", 15], "초급14장": ["초급 14장 · 내 점수판 만들기", 12]};
const subjects=await fetch('./subject_books.json').then(r=>r.json());
const main=document.querySelector('main');
const header=document.createElement('header'),heading=document.querySelector('h1');
heading.removeAttribute('data-display-key');heading.textContent='셈그림';
const mark=document.createElement('template');
mark.innerHTML='<svg viewBox="0 0 48 48" aria-hidden="true"><path d="M9 32L24 9l15 23" fill="none" stroke="#2e8fdf" stroke-width="5" stroke-linejoin="round"/><path d="M6 42h36" stroke="#0f3d91" stroke-width="5" stroke-linecap="round"/><g fill="#fff" stroke-width="3.4"><circle cx="24" cy="10" r="5" stroke="#f6a21e"/><circle cx="10" cy="31" r="5" stroke="#0f3d91"/><circle cx="38" cy="31" r="5" stroke="#39b5e8"/></g></svg>';
const emblem=mark.content.firstElementChild;
const home=document.createElement('a');
home.href=locale==='ko'?'/':'/'+locale+'/';home.textContent=bookWord.home;
const language=document.createElement('select');
language.setAttribute('aria-label',bookWord.language);
for(const [key,label] of [['ko','한국어'],['en','English'],['ja','日本語']]){
 language.add(new Option(label,key,false,key===locale));
}
language.onchange=()=>{
 const url=new URL(location.href);url.searchParams.set('ui',language.value);
 try{localStorage.setItem(DISPLAY_STORAGE_KEY,language.value)}catch{}
 location.assign(url);
};
const version=document.querySelector('[data-testid="development-release-notice"]');
version.style.cssText='margin:0;font-size:0.82rem;white-space:nowrap';
header.append(emblem,heading,version,language);
const destinations=document.createElement('nav');
destinations.append(home);
main.prepend(header,destinations);
const tabs=document.createElement('nav');
tabs.setAttribute('aria-label',bookWord.shelfTitle);
const active=new URLSearchParams(location.search).get('tab');
const sections=['mine','learn','subject','explore'];
const groups=new Map();
for(const key of sections){
 const button=document.createElement('button');
 button.textContent=bookWord[key];button.type='button';
 const group=document.createElement('section');
 group.dataset.shelf=key;
 groups.set(key,group);
 button.onclick=()=>select(key);
 button.dataset.key=key;
 tabs.append(button);
}
function select(key){
 for(const [id,section] of groups)section.hidden=id!==key;
 for(const button of tabs.children)button.setAttribute('aria-pressed',String(button.dataset.key===key));
 const url=new URL(location.href);url.searchParams.set('tab',key);
 history.replaceState(null,'',url);
}
const searchLabel=search.closest('label');

main.append(searchLabel,tabs,...groups.values());
const shelf=()=>{const row=document.createElement('div');row.className='sh';return row};
const card=(title,count,color,params)=>{
 const link=document.createElement('a');link.className='bk';link.dataset.c=color;
 const b=document.createElement('b'),small=document.createElement('small');
 b.textContent=title;small.textContent=count+bookWord.pages;
 link.append(b,small);
 explain(link,params.course);
 link.href='./book.html?'+new URLSearchParams({...params,ui:locale});
 return link;
};
const japanese='跳ねるボール';
const japaneseBooks=[
 ["跳ねるボール","跳ねるボール",21],
 ["ボールを描こう","ボールを描こう",7],
 ["迷路_押した順番","迷路 · 押した順番",6],
];
const japaneseCard=([name,title,count]=japaneseBooks[0])=>card(title,count,1,{course:name});
const isJapanese=id=>japaneseCourses.some(name=>id==='course:'+name);
const koreanTitle=title=>locale==='ja'?title+'（韓国語）':title;
const courseCard=(name,color)=>card(koreanTitle(titles[name][0]),titles[name][1],color,{course:name});
const subtitle=text=>{const h=document.createElement('h2');h.textContent=text;return h};
const mine=groups.get('mine'),learn=groups.get('learn'),subject=groups.get('subject'),explore=groups.get('explore');
const bookList=shelf();
const create=document.createElement('a');
create.className='bk';create.dataset.c='n';create.textContent=bookWord.newBook;
create.href='./book.html?'+new URLSearchParams({new:'1',ui:locale});
const pickerBook=document.createElement('input');
pickerBook.type='file';pickerBook.accept='.공책';pickerBook.hidden=true;
const label=document.createElement('button');
label.type='button';label.textContent=bookWord.received;label.onclick=()=>pickerBook.click();
mine.append(bookList,label,pickerBook);
const tools=document.createElement('details'),toolTitle=document.createElement('summary');
toolTitle.textContent=bookWord.works;tools.append(toolTitle);
for(const el of [...main.querySelectorAll(':scope>p,:scope>label')])if(el!==searchLabel&&!el.matches('[role=status]'))tools.append(el);
tools.append(list);mine.append(tools);
refresh().then(() => { tools.open = rows.length > 0; })
  .catch(error => { status.textContent = error.message; });
const localized=beginnerBooks(locale);
const localizedCard=book=>card(book.title,book.count,1,{course:book.name});
if(localized.length){
 const group=shelf(),note=document.createElement('p');note.textContent=beginnerNotice(locale);
 group.append(...localized.map(localizedCard));
 learn.append(subtitle(bookWord.beginner),note,group);
}
if(locale==='ja'){
 const group=shelf();group.append(...japaneseBooks.map(book=>japaneseCard(book)));
 learn.append(subtitle('日本語'),group);
}
const levels=[bookWord.beginner,bookWord.intermediate1,bookWord.intermediate2];
const intros=[bookWord.introBeginner,bookWord.introIntermediate1,bookWord.introIntermediate2];
for(const [index,prefix] of ['초급','중급1부_','중급2부_'].entries()){
 const group=shelf();
 learn.append(subtitle(index===0&&localized.length?(locale==='ja'?'韓国語版':'Korean edition'):levels[index]));
 const intro=document.createElement('p');intro.textContent=intros[index];learn.append(intro);
 for(const name of Object.keys(titles).filter(x=>x.startsWith(prefix)))group.append(courseCard(name,index+1));
 learn.append(group);
 if(prefix==='초급'){
  const waterGroup=shelf();
  const title={"ko": "여울마을의 물길지기 · 10장", "en": "Water keeper of Yeoul Village · 10 chapters", "ja": "ヨウル村の水守り・全10章"};
  const description={"ko": "수문을 열어 논에 물을 보내고 비와 가뭄에 맞춰 물을 나눠요. 열 장을 따라 집과 잔치가 있는 마을을 키워 보세요.", "en": "Open the gate to water the fields, then share water through rain and drought. Build a village with houses and a festival over ten chapters.", "ja": "水門を開いて田に水を送り、雨や日照りに合わせて水を分けます。10章を通して家が建ち、祭りが開かれる村を育てましょう。"};
  learn.append(subtitle(title[locale]??title.ko));
  const note=document.createElement('p');
  note.textContent=description[locale]??description.ko;
  learn.append(note);
  for(const [key,[name,count]] of Object.entries({"물길지기01장": ["여울마을의 물길지기 · 1장 수문을 열어요", 7], "물길지기02장": ["여울마을의 물길지기 · 2장 비가 와요", 7], "물길지기03장": ["여울마을의 물길지기 · 3장 넘치는 물", 7], "물길지기04장": ["여울마을의 물길지기 · 4장 가뭄이 왔어요", 7], "물길지기05장": ["여울마을의 물길지기 · 5장 세 논", 7], "물길지기06장": ["여울마을의 물길지기 · 6장 논마다 다른 물", 7], "물길지기07장": ["여울마을의 물길지기 · 7장 얼마나 모자랄까", 7], "물길지기08장": ["여울마을의 물길지기 · 8장 집이 생기는 마을", 7], "물길지기09장": ["여울마을의 물길지기 · 9장 마을 잔치", 7], "물길지기10장": ["여울마을의 물길지기 · 10장 우리 마을 설계", 7]})){
   waterGroup.append(card(koreanTitle(name),count,1,{course:key}));
  }
  learn.append(waterGroup);
 }
}
const levelSelect=document.createElement('select');
levelSelect.setAttribute('aria-label',bookWord.school);
for(const level of new Set(subjects.map(x=>x.level)))levelSelect.add(new Option(level,level));
subject.append(levelSelect);
const topics=document.createElement('div');subject.append(topics);
const renderSubjects=()=>{
 topics.replaceChildren();
 const rows=new Map();
 subjects.forEach(({level,subject:name,book},index)=>{
   if(level!==levelSelect.value)return;
   if(!rows.has(name)){
     const row=shelf();rows.set(name,row);topics.append(subtitle(name),row);
   }
   rows.get(name).append(card(koreanTitle(book.이름),book.쪽들.length,1+rows.size%3,{subject:subjects[index].key}));
 });
};
levelSelect.onchange=renderSubjects;renderSubjects();
const recommended=shelf();
for(const [name,color] of [['초급03장',1],['중급1부_16장',2],['중급2부_07장',3]])recommended.append(courseCard(name,color));
explore.append(recommended,back);
select(sections.includes(active)?active:'mine');
const filterBooks=()=>{
 const query=fold(search.value.trim());
 for(const link of main.querySelectorAll('.bk:not([data-c=n])'))link.hidden=!fold(link.textContent).includes(query);
 for(const row of bookList.querySelectorAll('.managed-book'))row.hidden=row.querySelector('a.bk').hidden;
};
search.addEventListener('input',filterBooks);
const mode=bookMode()==='ga';
let refreshing=0;
async function bookAction(item,action){
 const title=item.book.이름;
 if(action==='download'){
   const current=await readBook(item.id);
   if(!current)throw Error('missing');
   const file=document.createElement('a');
   file.download=current.book.이름+'.공책';
   file.href=URL.createObjectURL(new Blob([JSON.stringify(current.book)],{type:'application/json'}));
   file.click();
   setTimeout(()=>URL.revokeObjectURL(file.href),30000);
   return;
 }
 const name=action==='rename'?prompt(bookWord.rename,title):null;
 if(action==='rename'&&!name?.trim())return;
 if(action==='remove'&&!confirm(title+' · '+bookWord.remove+'\n'+bookWord.undo))return;
 await manageBook(item,action,name);
 await refreshBooks();
 status.textContent=action==='remove'?bookWord.undo:action==='restore'?bookWord.restore:name;
}
function actionsFor(item){
 const options=item.removed?['restore']:['rename','download','remove'];
 const title=item.book.이름;
 const perform=action=>bookAction(item,action).catch(()=>status.textContent=bookWord.failed);
 const details=document.createElement('details'),summary=document.createElement('summary');
 summary.textContent=bookWord.manage;
 summary.setAttribute('aria-label',title+' · '+bookWord.manage);
 details.append(summary);
 for(const action of options){
   const link=document.createElement('a');
   link.href='#';link.textContent=bookWord[action];
   link.onclick=event=>{event.preventDefault();perform(action)};
   details.append(link,document.createTextNode(' '));
 }
 return details;
}
const refreshBooks=async()=>{
 const token=++refreshing,items=await books();
 if(token!==refreshing)return;
 bookList.replaceChildren();
 const first=courseId(localized[0]?.name??(locale==='ja'?japanese:'초급01장'));
 if(localized.length){
   const note=document.createElement('p');note.textContent=beginnerNotice(locale);note.style.gridColumn='1 / -1';
   bookList.append(note);
   for(const entry of localized){
     const saved=items.find(item=>item.id===courseId(entry.name));
     if(!saved)bookList.append(localizedCard(entry));
     else if(!saved.removed){
       const link=card(saved.book.이름,saved.book.쪽들.length,1,{notebook:saved.id});
       if(mode){const row=document.createElement('div');row.className='managed-book';row.append(link,actionsFor(saved));bookList.append(row)}
       else bookList.append(link);
     }
   }
 }
 if(localized.length){
   for(const name of Object.keys(titles).filter(x=>x.startsWith('초급')))
     if(!items.some(item=>item.id===courseId(name)))bookList.append(courseCard(name,1));
 }else if(!items.some(item=>item.id===first))bookList.append(locale==='ja'?japaneseCard():courseCard('초급01장',1));
 const removed=document.createElement('details'),summary=document.createElement('summary');
 summary.textContent=bookWord.removed;
 removed.append(summary);
 for(const item of items){
  if(item.removed){
   if(mode){
     const row=document.createElement('div');
     row.append(document.createTextNode(item.book.이름),actionsFor(item));
     removed.append(row);
   }
   continue;
  }
  if(localized.some(entry=>item.id===courseId(entry.name)))continue;
  const link=document.createElement('a');
  link.className='bk';
  if(item.id===first||item.id==='course-first-book-v1'||item.id.startsWith('course:v18:초급')||isJapanese(item.id))link.dataset.c='1';
  else if(item.id.startsWith('course:v18:중급1부_'))link.dataset.c='2';
  else if(item.id.startsWith('course:v18:중급2부_'))link.dataset.c='3';
  const title=document.createElement('b'),count=document.createElement('small');
  const previous=item.id==='course-first-book-v1'||/^course:(?:초급|중급)/u.test(item.id);
  title.textContent=item.id==='course-first-book-v1'||item.id.startsWith('course:')&&!isJapanese(item.id)?koreanTitle(item.book.이름):item.book.이름;if(previous)title.textContent=bookWord.previousBook+' · '+title.textContent;
  count.textContent=item.book.쪽들.length+bookWord.pages;
  link.append(title,count);
  if(item.id.startsWith('course:v18:'))explain(link,item.id.slice('course:v18:'.length));
  link.href='./book.html?'+new URLSearchParams({notebook:item.id,ui:locale});
  if(mode){
   const row=document.createElement('div');
   row.className='managed-book';
   row.append(link,actionsFor(item));
   bookList.append(row);
  }else bookList.append(link);
 }
 bookList.append(create);
 if(mode&&removed.childElementCount>1)bookList.append(removed);
 for(const row of bookList.querySelectorAll('.managed-book'))row.hidden=row.querySelector('a.bk').hidden;
 filterBooks();
};
pickerBook.onchange=async()=>{
 if(!pickerBook.files.length)return;
 try{await importBook(pickerBook.files[0]);await refreshBooks()}
 catch{status.textContent=bookWord.failed}
};
refreshBooks().catch(()=>status.textContent=bookWord.failed);
