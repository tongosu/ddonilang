// 개발자 보기의 화면 글(영어·일본어). 표에 있는 글과 글자까지 같은 것만 바꾼다. 원문·출력·값(pre, textarea, code)은 건드리지 않는다.
const table = {
  '고정 제안 체험 · AI 미연결': ['Fixed suggestion demo · no AI connected', '固定の提案を試す · AI未接続'],
  '배달 로봇 예제 열기': ['Open the delivery robot example', '配達ロボットの例を開く'],
  '원 그림 예제 열기': ['Open the circle example', '円の絵の例を開く'],
  '첫걸음 읽기': ['Read the first steps (Korean)', 'はじめの一歩を読む（韓国語）'],
  '작은 수정 후보 검토 · AI 미연결': ['Review a small change · no AI connected', '小さな変更案を確かめる · AI未接続'],
  '어떤 점을 바꾸고 싶나요?': ['What would you like to change?', 'どこを変えたいですか？'],
  '기기 안의 고정 후보를 사용합니다. 현재 공급 후보는 배달 로봇의 속도 1을 1/2로 바꾸는 예제에 한정됩니다. 다른 작품의 후보를 자동으로 만들거나 입력한 의도를 AI가 해석하지 않습니다.': ['This uses a fixed suggestion stored on this device. The only one available changes the delivery robot\'s speed from 1 to 1/2. It does not make suggestions for other works, and no AI reads what you type.', 'この端末にある固定の提案を使います。今あるのは、配達ロボットの速さ1を1/2に変える例だけです。ほかの作品の提案を自動で作ることも、入力した内容をAIが読み取ることもありません。'],
  '후보는 제안입니다. 검사 통과는 의도 충족이나 모든 안전을 보증하지 않습니다. 적용 전 변경 내용을 확인하세요. 적용·원문 복원은 실행·저장·외부 전송을 하지 않으며 실행 세계를 되감지 않습니다.': ['This is only a suggestion. Passing the check does not guarantee that it does what you want or that it is safe. Review the change before applying it. Applying or restoring the source does not run, save or send anything, and does not rewind a run.', 'これは提案です。検査に通っても、思いどおりであることや安全であることは保証されません。適用する前に変更内容を確かめてください。適用やソースの復元では、実行・保存・外部への送信はせず、実行した世界も巻き戻しません。'],
  '원문·의도 확인': ['Check source and request', 'ソースと要望を確かめる'],
  '확인한 원문의 고정 제안 보기': ['Show the fixed suggestion for this source', '確かめたソースへの固定の提案を見る'],
  '요청 취소': ['Cancel request', '依頼を取り消す'],
  '공통 제품 검사': ['Run the standard check', '共通の検査をする'],
  '이 후보 적용': ['Apply this suggestion', 'この提案を適用'],
  '후보 거부': ['Reject suggestion', '提案を断る'],
  '적용 전 원문 복원': ['Restore the source from before', '適用前のソースに戻す'],
  '현재 원문을 기준으로 보관': ['Keep the current source as the baseline', '今のソースを基準として残す'],
  '기준 원문으로 되돌릴 내용 확인': ['Review going back to the baseline', '基準のソースに戻す内容を確かめる'],
  '확인한 기준 원문으로 복원': ['Restore the reviewed baseline', '確かめた基準のソースに戻す'],
  '기준 원문을 보관하면 직접 편집한 뒤에도 내용을 확인하고 되돌릴 수 있습니다.': ['Keep a baseline and you can review it and go back to it, even after editing by hand.', '基準のソースを残しておくと、自分で編集したあとでも内容を確かめて戻せます。'],
  '현재 문서와 변경 의도를 확인하고 다시 시도하세요.': ['Check the current file and your request, then try again.', '今のファイルと変えたい内容を確かめて、もう一度試してください。'],
  '바꾸고 싶은 점을 적어 주세요.': ['Write what you would like to change.', '変えたいところを書いてください。'],
  '문서 판본을 확인할 수 없습니다.': ['The file version could not be confirmed.', 'ファイルの版を確かめられません。'],
  '요청을 취소했습니다. 원문은 그대로입니다.': ['Request cancelled. The source is unchanged.', '依頼を取り消しました。ソースはそのままです。'],
  '원문 또는 작품이 바뀌었습니다. 현재 원문으로 다시 요청하세요.': ['The source or the work has changed. Ask again with the current source.', 'ソースか作品が変わりました。今のソースでもう一度依頼してください。'],
  '변경 의도는 1~1000자, 원문은 16000자 이내여야 합니다.': ['The request must be 1 to 1,000 characters and the source at most 16,000.', '変えたい内容は1〜1000字、ソースは16000字以内にしてください。'],
  '고정 제안 데모입니다. 현재 문서와 의도를 기기 안에서만 사용하며 AI에는 연결하지 않습니다.': ['This is a fixed suggestion demo. The current file and your request stay on this device and no AI is contacted.', '固定の提案のデモです。今のファイルと変えたい内容はこの端末の中だけで使い、AIにはつなぎません。'],
  '작은 수정 후보 하나를 요청했습니다. 취소할 수 있습니다.': ['Asked for one small suggestion. You can cancel.', '小さな提案を一つ依頼しました。取り消せます。'],
  '설명과 바뀔 부분을 확인한 뒤 공통 제품 검사를 실행하세요.': ['Read the explanation and the change, then run the standard check.', '説明と変わる部分を確かめてから、共通の検査をしてください。'],
  '이 원문은 고정 후보의 지원 대상이 아닙니다. 현재 후보는 배달 로봇의 속도 1 한 곳만 지원합니다. 원문은 그대로입니다. 직접 편집해 실험하세요.': ['There is no fixed suggestion for this source. The only one covers speed 1 of the delivery robot. The source is unchanged. Try editing it by hand.', 'このソース向けの固定の提案はありません。今あるのは配達ロボットの速さ1だけです。ソースはそのままです。自分で編集して試してください。'],
  '고정 후보의 속도 1 대상이 여러 곳이라 한 곳을 정할 수 없습니다. 원문은 그대로입니다. 변경할 곳을 확인하고 직접 편집하세요.': ['Speed 1 appears in more than one place, so one could not be chosen. The source is unchanged. Find the place and edit it by hand.', '速さ1が何か所もあり、一つに決められません。ソースはそのままです。変えるところを確かめて、自分で編集してください。'],
  '연결이 실패했거나 제한 시간을 넘었습니다. 원문은 그대로입니다. 다시 요청하거나 직접 편집하세요.': ['The connection failed or took too long. The source is unchanged. Ask again or edit it by hand.', 'つながらなかったか、時間がかかりすぎました。ソースはそのままです。もう一度依頼するか、自分で編集してください。'],
  '공통 제품 경로에서 검사하고 있습니다.': ['Running the standard check.', '共通の検査をしています。'],
  '제품 검사를 통과하지 못했습니다. 원문은 그대로입니다. 의도를 바꿔 다시 요청하세요.': ['The check did not pass. The source is unchanged. Change the request and ask again.', '検査に通りませんでした。ソースはそのままです。変えたい内容を直して、もう一度依頼してください。'],
  '검사를 통과했습니다. 적용 여부는 직접 선택하세요.': ['The check passed. You decide whether to apply it.', '検査に通りました。適用するかどうかは自分で選んでください。'],
  '원문에 적용했습니다. 기존 실행으로 차이를 보고, 다음 실험은 직접 정해 보세요.': ['Applied to the source. Compare it with the earlier run, then choose your next experiment.', 'ソースに適用しました。前の実行との違いを見て、次の実験は自分で決めてみてください。'],
  '적용 전 원문을 복원했습니다. 실행 세계는 되감지 않았습니다. 필요하면 다시 실행하고 저장하세요.': ['The earlier source is back. The run was not rewound. Run and save again if you need to.', '適用前のソースに戻しました。実行した世界は巻き戻していません。必要なら、もう一度実行して保存してください。'],
  '현재 문서의 원문을 작업 중 기준으로 보관했습니다. 문서·작품을 바꾸거나 창을 닫으면 해제됩니다.': ['The current source is kept as the baseline for now. It is dropped when you switch files or works, or close the window.', '今のソースを作業中の基準として残しました。ファイルや作品を変えるか、画面を閉じるとなくなります。'],
  '현재 원문과 기준 원문이 같습니다.': ['The current source and the baseline are the same.', '今のソースと基準のソースは同じです。'],
  '현재 원문을 아래 기준 원문으로 바꿉니다. 내용을 확인한 뒤 복원을 선택하세요.': ['This replaces the current source with the baseline below. Review it, then choose restore.', '今のソースを下の基準のソースに置きかえます。内容を確かめてから、戻すを選んでください。'],
  '보관된 기준 원문이 없습니다. 현재 원문을 먼저 보관하세요.': ['No baseline is kept. Keep the current source first.', '基準のソースがありません。先に今のソースを残してください。'],
  '기준 원문으로 복원했습니다. 실행 세계는 그대로입니다. 실행과 저장은 직접 선택하세요.': ['The baseline is back. The run is unchanged. Run and save when you want to.', '基準のソースに戻しました。実行した世界はそのままです。実行と保存は自分で選んでください。'],
  '후보를 거부했습니다. 원문과 저장본은 그대로입니다.': ['Suggestion rejected. The source and the saved copy are unchanged.', '提案を断りました。ソースも保存したものもそのままです。'],
  '끝난 실행 두 개 견주기': ['Compare two finished runs', '終わった実行を二つくらべる'],
  '끝난 실행 두 개의 원문과 값을 나란히 봅니다. 새로 실행하거나 저장하지 않습니다.': ['See the source and values of two finished runs side by side. Nothing is run or saved.', '終わった実行二つのソースと値を並べて見ます。新しく実行したり保存したりはしません。'],
  '완료 실행 목록 읽기': ['Read the list of finished runs', '終わった実行の一覧を読む'],
  '완료 실행 선택': ['Choose a finished run', '終わった実行を選ぶ'],
  '고른 두 실행 읽기': ['Read the two chosen runs', '選んだ二つの実行を読む'],
  '각 완료 실행과 마디를 선택하세요.': ['Choose a run and a step for each side.', 'それぞれの実行とステップを選んでください。'],
  '서로 다른 완료 실행 두 건을 선택하세요.': ['Choose two different finished runs.', '違う実行を二つ選んでください。'],
  '두 완료 실행의 원자료 사본을 읽었습니다. 새 실행·저장·세계 되감기는 하지 않았습니다.': ['Read copies of the data of both runs. Nothing was run, saved or rewound.', '二つの実行のデータの写しを読みました。新しい実行・保存・巻き戻しはしていません。'],
  '선택한 두 실행 표시': ['Show the two chosen runs', '選んだ二つの実行を表示'],
  '끝난 실행 두 개와 볼 마디를 먼저 고르세요.': ['First choose two finished runs and the steps to view.', '先に、終わった実行を二つと見るステップを選んでください。'],
  '선택한 완료 실행의 관측을 읽었습니다. 새 실행이나 저장은 하지 않았습니다.': ['Read the observations of the chosen runs. Nothing was run or saved.', '選んだ実行の観測を読みました。新しい実行や保存はしていません。'],
  '지금 원문을 한 번 실행합니다. 저장한 작품은 바뀌지 않습니다. 창을 닫으면 저장하지 않은 글은 없어질 수 있습니다.': ['Runs the current source once. Saved works do not change. Text you have not saved may be lost when you close the window.', '今のソースを一度実行します。保存した作品は変わりません。画面を閉じると、保存していない文は消えることがあります。'],
  '실행 마디': ['Steps to run', '実行するステップ'],
  '원문 설정': ['As set in the source', 'ソースの設定'],
  '표시할 보기 이름 (선택)': ['Name of the view to show (optional)', '出す表示の名前（なくてもよい）'],
  '원문에 작성한 보기 이름': ['View name written in the source', 'ソースに書いた表示の名前'],
  '저장하지 않고 실행': ['Run without saving', '保存せずに実行'],
  '실행 멈추기': ['Stop the run', '実行を止める'],
  '출력': ['Output', '出力'],
  '등록된 그림 파일(PNG) 열기': ['Open a registered picture file (PNG)', '登録された絵のファイル（PNG）を開く'],
  '현재 등록 범위는 제공된 images/pixel.png 한 판입니다. 열기만으로 실행·저장하지 않습니다.': ['Only the supplied images/pixel.png is registered for now. Opening it does not run or save anything.', '今登録できるのは、用意された images/pixel.png だけです。開くだけでは実行も保存もしません。'],
  '아직 그림이 없습니다. 실행하면 나와요.': ['No picture yet. Run the work to see one.', 'まだ絵がありません。実行すると出ます。'],
  '수학 작업대': ['Math workbench (Korean)', '数学の作業台（韓国語）'],
  '학생용 안내': ['Student guide (Korean)', '生徒用の案内（韓国語）'],
  '교사용 안내·해답': ['Teacher guide and answers (Korean)', '先生用の案内と答え（韓国語）'],
  '학생용 안내 PDF': ['Student guide PDF (Korean)', '生徒用の案内PDF（韓国語）'],
  '교사용 안내·해답 PDF': ['Teacher guide and answers PDF (Korean)', '先生用の案内と答えのPDF（韓国語）'],
};
const shapes = [
  [/^기준 문서: (.+) · 작업 중에만 보관, 저장본 아님$/u, ['Baseline: $1 · kept only while you work, not saved', '基準：$1 · 作業中だけ残します。保存ではありません']],
  [/^실행 ([AB])$/u, ['Run $1', '実行 $1']],
  [/^완료 실행 ([AB])$/u, ['Finished run $1', '終わった実行 $1']],
  [/^완료 마디 ([AB])$/u, ['Step of run $1', '実行 $1 のステップ']],
  [/^마디 (\d+)$/u, ['Step $1', 'ステップ $1']],
  [/^완료 실행 (\d+)건\. 당시 설정이 없는 과거 실행은 새로 실행해 완료해야 합니다\.$/u, ['Finished runs: $1. An earlier run without its settings must be run again to the end.', '終わった実行：$1件。当時の設定がない前の実行は、もう一度最後まで実行してください。']],
];
const attributes = ['title', 'aria-label', 'placeholder'];
const untouched = 'pre, textarea, code, script, style';

export function developerText(korean, locale) {
  const at = locale === 'en' ? 0 : locale === 'ja' ? 1 : -1;
  if (at < 0) return korean;
  const body = korean.trim();
  let shown = Object.hasOwn(table, body) ? table[body][at] : null;
  if (shown === null) for (const [form, words] of shapes) if (form.test(body)) { shown = body.replace(form, words[at]); break; }
  return shown === null ? korean : korean.replace(body, () => shown);
}

export function installDeveloperTexts(document, roots) {
  const known = new WeakMap(), watched = new Set();
  const locale = () => document.documentElement.dataset.displayLocale ?? 'ko';
  // 우리가 적은 글이 그대로 있으면 처음의 한국어에서 다시 옮긴다. 제품이 새 글을 적었으면 그것이 새 처음 글이다.
  const next = (owner, slot, now) => {
    let slots = known.get(owner);
    if (!slots) known.set(owner, slots = {});
    if (slots[slot]?.shown !== now) slots[slot] = { korean: now };
    return slots[slot].shown = developerText(slots[slot].korean, locale());
  };
  const paint = root => {
    const texts = document.createTreeWalker(root, 4);
    for (let node = texts.nextNode(); node; node = texts.nextNode()) {
      if (!node.data.trim() || node.parentElement?.closest(untouched)) continue;
      const shown = next(node, 'text', node.data);
      if (shown !== node.data) node.data = shown;
    }
    for (const element of [root, ...root.querySelectorAll('[title], [aria-label], [placeholder]')]) for (const name of attributes) {
      const now = element.getAttribute(name);
      if (now === null) continue;
      const shown = next(element, name, now);
      if (shown !== now) element.setAttribute(name, shown);
    }
  };
  const observer = new MutationObserver(records => {
    for (const root of new Set(records.map(record => [...watched].find(root => root.contains(record.target))))) if (root) paint(root);
  });
  for (const root of roots) if (root && !watched.has(root)) {
    watched.add(root);
    observer.observe(root, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: attributes });
    paint(root);
  }
  const repaint = () => watched.forEach(paint);
  document.addEventListener('ddn-display-locale-change', repaint);
  return () => { observer.disconnect(); document.removeEventListener('ddn-display-locale-change', repaint); };
}
