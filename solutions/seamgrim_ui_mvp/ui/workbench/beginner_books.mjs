// 試験版: turn off either list without changing the Korean course IDs.
const trial = { en:true, ja:true };
const books = {
 "ko": [
  {
   "name": "초급01장",
   "title": "초급 1장 · 공은 모두 몇 칸을 굴렀을까?",
   "count": 9
  },
  {
   "name": "초급02장",
   "title": "초급 2장 · 센서가 읽은 값과 적은 값은 같을까?",
   "count": 9
  },
  {
   "name": "초급03장",
   "title": "초급 3장 · 공은 얼마나 낮아질까?",
   "count": 17
  },
  {
   "name": "초급04장",
   "title": "초급 4장 · 몇 개를 주문하면 배송비가 없어질까?",
   "count": 9
  },
  {
   "name": "초급05장",
   "title": "초급 5장 · 물건 세 개의 값을 한꺼번에 더할까?",
   "count": 10
  },
  {
   "name": "초급06장",
   "title": "초급 6장 · 용돈으로 모두 살 수 있을까?",
   "count": 17
  },
  {
   "name": "초급07장",
   "title": "초급 7장 · 별을 네 개 잡으면 몇 점일까?",
   "count": 12
  },
  {
   "name": "초급08장",
   "title": "초급 8장 · 몇 점부터 보너스를 받을까?",
   "count": 9
  },
  {
   "name": "초급09장",
   "title": "초급 9장 · 똑같이 나누고 몇 개 남을까?",
   "count": 16
  },
  {
   "name": "초급10장",
   "title": "초급 10장 · 세 판의 점수를 이어서 모을까?",
   "count": 19
  },
  {
   "name": "초급11장",
   "title": "초급 11장 · 둘째 판에는 몇 점을 얻었을까?",
   "count": 15
  },
  {
   "name": "초급12장",
   "title": "초급 12장 · 1부터 100까지 더하면 얼마일까?",
   "count": 16
  },
  {
   "name": "초급13장",
   "title": "초급 13장 · 목표까지 몇 점이 남았을까?",
   "count": 15
  },
  {
   "name": "초급14장",
   "title": "초급 14장 · 내 점수판 만들기",
   "count": 12
  }
 ],
 "ja": [
  {
   "name": "初級-01",
   "title": "初級第1章・ボールは何マス転がった？",
   "count": 9
  },
  {
   "name": "初級-02",
   "title": "初級第2章・いちばん近い整数は？",
   "count": 9
  },
  {
   "name": "初級-03",
   "title": "初級第3章・ボールの高さを追おう",
   "count": 17
  },
  {
   "name": "初級-04",
   "title": "初級第4章・送料はいくら？",
   "count": 9
  },
  {
   "name": "初級-05",
   "title": "初級第5章・買い物の合計",
   "count": 10
  },
  {
   "name": "初級-06",
   "title": "初級第6章・お小遣いで買えるかな？",
   "count": 17
  },
  {
   "name": "初級-07",
   "title": "初級第7章・星を集めて得点を計算しよう",
   "count": 12
  },
  {
   "name": "初級-08",
   "title": "初級第8章・ボーナスの条件",
   "count": 9
  },
  {
   "name": "初級-09",
   "title": "初級第9章・商と余り",
   "count": 16
  },
  {
   "name": "初級-10",
   "title": "初級第10章・試合ごとの得点",
   "count": 19
  },
  {
   "name": "初級-11",
   "title": "初級第11章・列の番号と書き換え",
   "count": 15
  },
  {
   "name": "初級-12",
   "title": "初級第12章・星の数と平均",
   "count": 16
  },
  {
   "name": "初級-13",
   "title": "初級第13章・目標までの差",
   "count": 15
  },
  {
   "name": "初級-14",
   "title": "初級第14章・星集めの得点表",
   "count": 12
  }
 ],
 "en": [
  {
   "name": "Beginner-01",
   "title": "Beginner 1 - How far did the ball roll?",
   "count": 9
  },
  {
   "name": "Beginner-02",
   "title": "Beginner 2 - Which square is closest?",
   "count": 9
  },
  {
   "name": "Beginner-03",
   "title": "Beginner 3 - A falling ball",
   "count": 17
  },
  {
   "name": "Beginner-04",
   "title": "Beginner 4 - Free shipping",
   "count": 9
  },
  {
   "name": "Beginner-05",
   "title": "Beginner 5 - A shopping list",
   "count": 10
  },
  {
   "name": "Beginner-06",
   "title": "Beginner 6 - Can I afford it?",
   "count": 17
  },
  {
   "name": "Beginner-07",
   "title": "Beginner 7 - Stars and points",
   "count": 12
  },
  {
   "name": "Beginner-08",
   "title": "Beginner 8 - The bonus threshold",
   "count": 9
  },
  {
   "name": "Beginner-09",
   "title": "Beginner 9 - Sharing snacks",
   "count": 16
  },
  {
   "name": "Beginner-10",
   "title": "Beginner 10 - Keep a running score",
   "count": 19
  },
  {
   "name": "Beginner-11",
   "title": "Beginner 11 - Scores by round",
   "count": 15
  },
  {
   "name": "Beginner-12",
   "title": "Beginner 12 - Count and collect",
   "count": 16
  },
  {
   "name": "Beginner-13",
   "title": "Beginner 13 - Reach the target",
   "count": 15
  },
  {
   "name": "Beginner-14",
   "title": "Beginner 14 - Build a scoreboard",
   "count": 12
  }
 ]
};
export function beginnerBooks(lang){
 return trial[lang] ? books[lang] : [];
}
export function beginnerNotice(lang){
 if(!trial[lang])return '';
 return lang==='en'?'Trial edition. Explanations are in English; programs are in Korean.':'試験版です。日本語の初級ノートの下に韓国語版があります。';
}
export function beginnerName(lang){
 return beginnerBooks(lang)[0]?.name??'초급01장';
}
export function beginnerCourse(name){
 return ['en','ja'].some(lang=>beginnerBooks(lang).some(item=>item.name===name));
}
export function beginnerLink(name,ui){
 return './book.html?'+new URLSearchParams({course:name,ui});
}
export function appendBeginnerCards(container,lang,query){
 if(!beginnerBooks(lang).length)return;
 const matched=[...beginnerBooks(lang),...books.ko].filter(item=>!query||item.title.toLowerCase().includes(query.toLowerCase()));
 if(!matched.length)return;
 const note=document.createElement('p');
 note.textContent=beginnerNotice(lang);note.style.gridColumn='1 / -1';container.append(note);
 for(const item of matched){
   const link=document.createElement('a');link.className='cleanup-card';link.href=beginnerLink(item.name,lang);
   link.dataset.beginner=item.name;
   const title=document.createElement('strong');title.textContent=item.title;
   title.lang=item.name.startsWith('초급')?'ko':lang;
   link.append(title);container.append(link);
 }
}
