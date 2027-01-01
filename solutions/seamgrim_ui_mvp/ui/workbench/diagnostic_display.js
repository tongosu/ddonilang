import {adjustNameParticles} from './diagnostic_words_ko.mjs';
var g=Object.defineProperty;var r=(t,n)=>g(t,"name",{value:n,configurable:!0});import{DISPLAY_LOCALES as p,uiMessage as d}from"./display_locale.js";function f(t,n,e="ko"){if(!p.includes(e))throw new RangeError("Unsupported display locale");return Object.freeze({original:displayVersionText(n),guidance:"",fallback:e!=="ko"})}r(f,"diagnosticPresentation");function y(t,n,e,i="ko"){const o=f(n.code,e,i),s=t.ownerDocument;if(t.dataset.diagnosticCode=n.code,o.fallback){t.dataset.displayFallback="original";const c=s.createElement("span");c.textContent=d("work.diagnostic.original",{},i)+" \xB7 ",t.append(c)}else delete t.dataset.displayFallback;const a=s.createElement("span");a.dataset.testid="diagnostic-original",a.textContent=o.original,t.append(a)}r(y,"appendDiagnosticPresentation");function x(t,n,e){if(!p.includes(t))throw new RangeError("Unsupported display locale");return{label:d(n?"work.diagnostic.summary":"work.diagnostic.none",{count:n},t),aria:d("work.diagnostic.aria",{count:n,errors:e},t),empty:d("work.diagnostic.empty",{},t)}}r(x,"diagnosticSummary");let u=null;function b(){return import("./diagnostic_words_ko.mjs").then(t=>{u=t.diagnosticWordsKo},()=>{})}r(b,"loadEasyDiagnostics");const m=[[/^(?:\uD30C\uC2F1 \uC2E4\uD328: )?\uB9C8\uCE68\uD45C\(\.\)\uAC00 \uBE60\uC9C4/u,()=>["A period (.) seems to be missing.","\u300C.\u300D\u304C\u629C\u3051\u3066\u3044\u308B\u3088\u3046\u3067\u3059\u3002"]],[/줄 끝에 마침표\(\.\)가 빠진/u,()=>["A period (.) seems to be missing at the end of the line.","\u884C\u306E\u7D42\u308F\u308A\u306E\u300C.\u300D\u304C\u629C\u3051\u3066\u3044\u308B\u3088\u3046\u3067\u3059\u3002"]],[/^파싱 실패: \)/u,()=>["A closing parenthesis is missing.","\u9589\u3058\u304B\u3063\u3053\u304C\u3042\u308A\u307E\u305B\u3093\u3002"]],[/^`이 될때` 둘이 같은 이름을 바꿉니다: `([^`]+)`/u,t=>["Two `이 될때` blocks change the same name: `"+t+"`. If both become true in one step, the run stops there. Put the changes to `"+t+"` in a single `될때`.","二つの `이 될때` が同じ名前 `"+t+"` を変えます。同じステップで両方が真になると、そこで止まります。`"+t+"` を変えるのは一つの `될때` にまとめてください。"]],[/^파싱 실패: \]/u,()=>["The square brackets could be read only up to here. Put a comma between values and ] at the end. If a letter is attached to a number, remove it.","角かっこの中は、ここまでしか読めませんでした。値と値の間には「,」を入れ、最後に「]」を付けてください。数に文字が付いていたら消してください。"]],[/^파싱 실패: 파라미터/u,()=>["An opening parenthesis seems to have no match. Check for a missing ).","開きかっこの相手がないようです。) が抜けていないか確かめてください。"]],[/\uB2F4\uB294 \uC774\uB984\uC5D0 \uC6D0\uC18C\uC758 \uC528\uB97C \uC801\uC73C\uC138\uC694/u,()=>["The kind of a value taken from this list or map is not known, so this calculation cannot run. Write the kind of the items on the name that holds it, as in `x:(\uBC14\uB978\uC218)\uCC28\uB9BC`, or `x:(\uBC14\uB978\uC218@m)\uCC28\uB9BC` for numbers with a unit.","\u3053\u306E\u4E26\u3073\u3084\u5BFE\u5FDC\u304B\u3089\u53D6\u308A\u51FA\u3057\u305F\u5024\u306E\u7A2E\u985E\u304C\u6C7A\u307E\u3089\u306A\u3044\u305F\u3081\u3001\u8A08\u7B97\u3067\u304D\u307E\u305B\u3093\u3002\u5165\u308C\u308B\u540D\u524D\u306B\u8981\u7D20\u306E\u7A2E\u985E\u3092\u66F8\u3044\u3066\u304F\u3060\u3055\u3044\u3002\u4F8B: `x:(\uBC14\uB978\uC218)\uCC28\uB9BC`\u3001\u5358\u4F4D\u306E\u4ED8\u3044\u305F\u6570\u306F `x:(\uBC14\uB978\uC218@m)\uCC28\uB9BC`\u3002"]],[/\uC218\uC2DD\uC758 \uB2F5\uC740 \uB3CC\uB9B4 \uB54C \uC528\uAC00 \uC815\uD574\uC838\uC11C/u,()=>["The kind of a `\uC218\uC2DD` answer is settled only when it runs, so it cannot be stored in, or calculated with, a number whose kind is already written. Add `\uB098\uB214\uC218\uB85C` to the answer, as in `\uB2F5 <- ((x=\uBC88) \uC218\uC2DD{x/3}) \uB098\uB214\uC218\uB85C.`","`\uC218\uC2DD` \u306E\u7B54\u3048\u306E\u7A2E\u985E\u306F\u5B9F\u884C\u3057\u305F\u3068\u304D\u306B\u6C7A\u307E\u308B\u305F\u3081\u3001\u7A2E\u985E\u306E\u6C7A\u307E\u3063\u305F\u6570\u306B\u305D\u306E\u307E\u307E\u5165\u308C\u305F\u308A\u3001\u4E00\u7DD2\u306B\u8A08\u7B97\u3057\u305F\u308A\u3067\u304D\u307E\u305B\u3093\u3002\u7B54\u3048\u306B `\uB098\uB214\uC218\uB85C` \u3092\u4ED8\u3051\u3066\u304F\u3060\u3055\u3044\u3002\u4F8B: `\uB2F5 <- ((x=\uBC88) \uC218\uC2DD{x/3}) \uB098\uB214\uC218\uB85C.`"]],[/^파싱 실패: 문장 종결: \uC9DD\uC774 \uC5C6\uB294 `\)`/u,()=>["There is a ) without a matching (. Check whether a ( is missing before it.","\u5BFE\u5FDC\u3059\u308B\u958B\u304D\u62EC\u5F27\u300C(\u300D\u306E\u306A\u3044\u300C)\u300D\u304C\u3042\u308A\u307E\u3059\u3002\u524D\u306B\u300C(\u300D\u304C\u629C\u3051\u3066\u3044\u306A\u3044\u304B\u78BA\u8A8D\u3057\u3066\u304F\u3060\u3055\u3044\u3002"]],[/^파싱 실패: 문장 종결: \uC9DD\uC774 \uC5C6\uB294 `\]`/u,()=>["There is a ] without a matching [. Check whether a [ is missing before it.","\u5BFE\u5FDC\u3059\u308B\u958B\u304D\u89D2\u62EC\u5F27\u300C[\u300D\u306E\u306A\u3044\u300C]\u300D\u304C\u3042\u308A\u307E\u3059\u3002\u524D\u306B\u300C[\u300D\u304C\u629C\u3051\u3066\u3044\u306A\u3044\u304B\u78BA\u8A8D\u3057\u3066\u304F\u3060\u3055\u3044\u3002"]],[/^파싱 실패: 문장 종결/u,()=>["The sentence does not end here; other words follow. Check whether a sign or a name is missing before this place.","\u6587\u304C\u3053\u3053\u3067\u7D42\u308F\u3089\u305A\u3001\u5225\u306E\u8A00\u8449\u304C\u7D9A\u3044\u3066\u3044\u307E\u3059\u3002\u3053\u306E\u524D\u306B\u8A18\u53F7\u3084\u540D\u524D\u304C\u629C\u3051\u3066\u3044\u306A\u3044\u304B\u78BA\u8A8D\u3057\u3066\u304F\u3060\u3055\u3044\u3002"]],[/^파싱 실패: 표현식/u,()=>["A value or expression is needed here.","ここには値か計算式が必要です。"]],[/문자열이 닫히지 않/u,()=>["The text has no closing quotation mark.","\u6587\u5B57\u3092\u9589\u3058\u308B\u5F15\u7528\u7B26\u304C\u3042\u308A\u307E\u305B\u3093\u3002"]],[/^정의되지 않은 이름입니다: ([^\s]+) \(`<-`와 `->`는/u,t=>["Name not found: "+t+". `<-` and `->` only change a name that already exists. To make it for the first time, use `:=`, as in `"+t+" := …`. If the value must last from step to step, make it at the top: `채비 { "+t+" := … }.`","名前が見つかりません: "+t+"。`<-` と `->` は、すでにある名前の値を変えるだけです。初めて作るときは `"+t+" := …` のように `:=` で書いてください。ステップが変わっても残す値は、いちばん上の `채비 { "+t+" := … }.` で作ってください。"]],[/^(?:파싱 실패: )?E_V25_IF_SURFACE: 조건은 중괄호가 아니라 소괄호로 적습니다\. `(.+)`처럼/u,t=>["A condition goes in round brackets, not curly ones. Write it like this: `"+t+"`.","条件は波かっこではなく丸かっこで書きます。次のように直してください: `"+t+"`"]],[/^(?:파싱 실패: )?E_V25_IF_SURFACE: '아니면'은/u,()=>["Put `아니면` right after the closing curly bracket of the part before it.","`아니면` は、前のまとまりを閉じる波かっこのすぐ後に書いてください。"]],[/^(?:파싱 실패: )?E_V25_IF_SURFACE: /u,()=>["Write a condition as `(조건)이면 { … } 아니면 { … }.`.","条件文は `(조건)이면 { … } 아니면 { … }.` と書いてください。"]],[/^(?:파싱 실패: )?E_VALUE_BLOCK_END: `에 따라`로/u,()=>["`{ … }한것` that ends with `에 따라` does not give the last value of a branch. Move this work into a `셈씨` and store the answer in every branch with `이름 <- 값.`","`에 따라` で終わる `{ … }한것` は、枝の最後の値を返しません。この仕事を `셈씨` に分け、どの枝でも `이름 <- 값.` で答えを入れてください。"]],[/^(?:파싱 실패: )?E_VALUE_BLOCK_END: `(.+?)` 문장으로 끝나는/u,t=>["`{ … }한것` ends with a `"+t+"` sentence, so it has no value to give. Add one more line after it with the value, for example `5.`","`{ … }한것` が `"+t+"` の文で終わっているので、返す値がありません。その文の後に、返す値を一行書いてください(例: `5.`)。"]],[/^정의되지 않은 이름입니다: ([^\s]+)/u,t=>["Name not found: "+t,"\u540D\u524D\u304C\u898B\u3064\u304B\u308A\u307E\u305B\u3093: "+t]],[/갈래나 되풀이 안에서 처음 담은 이름 `([^`]+)`/u,t=>["`"+t+"` is first made inside a branch or loop, and an action also reads or changes it. The two would hold different values. Make it first at the top of the source: 채비 { "+t+" := … }.","`"+t+"` \u306F\u5206\u5C90\u3084\u304F\u308A\u8FD4\u3057\u306E\u4E2D\u3067\u521D\u3081\u3066\u4F5C\u3089\u308C\u3001\u52D5\u4F5C\u3082\u305D\u306E\u540D\u524D\u3092\u8AAD\u307F\u66F8\u304D\u3057\u307E\u3059\u3002\u4E8C\u3064\u306F\u5225\u3005\u306E\u5024\u306B\u306A\u308A\u307E\u3059\u3002\u30BD\u30FC\u30B9\u306E\u3044\u3061\u3070\u3093\u4E0A\u3067\u5148\u306B\u4F5C\u3063\u3066\u304F\u3060\u3055\u3044: 채비 { "+t+" := … }."]],[/^0으로 나눌 수 없습니다/u,()=>["Cannot divide by zero.","0\u3067\u5272\u308B\u3053\u3068\u306F\u3067\u304D\u307E\u305B\u3093\u3002"]],[/피연산자 형식이 맞지 않/u,()=>["These values cannot be calculated together.","\u3053\u306E\u5024\u3069\u3046\u3057\u306F\u4E00\u7DD2\u306B\u8A08\u7B97\u3067\u304D\u307E\u305B\u3093\u3002"]],[/^(?:파싱 실패: )?E_V25_CHOOSE_REMOVED: .*모든 경우 다룸/u,()=>["`고르기` and `모든 경우 다룸` are no longer used. Write `(값 < 4)이면 { … } 아니면 { … }.` instead. Missing cases are no longer reported, so say what to do for the rest in the last `아니면`.","`고르기` と `모든 경우 다룸` は使えなくなりました。`(값 < 4)이면 { … } 아니면 { … }.` と書いてください。抜けた場合は知らせないので、残りの場合にすることを最後の `아니면` に書いてください。"]],[/^(?:파싱 실패: )?E_V25_CHOOSE_REMOVED: /u,()=>["`고르기` is no longer used. Write `(값 < 4)이면 { … } 아니면 (값 < 8)이면 { … } 아니면 { … }.` instead.","`고르기` は使えなくなりました。`(값 < 4)이면 { … } 아니면 (값 < 8)이면 { … } 아니면 { … }.` と書いてください。"]],[/^(?:파싱 실패: )?E_V25_HOOK_WHILE_REMOVED: /u,()=>["`(조건)인 동안` no longer checks every step. To check every step, put `(매마디)마다 { (조건)이면 { … }. }.` after the block that changes the value. To repeat on the spot, write `(조건)인 동안 { … }.`.","`(조건)인 동안` はステップごとの確認には使えなくなりました。ステップごとに確かめるには、値を変えるまとまりより後に `(매마디)마다 { (조건)이면 { … }. }.` を置いてください。その場でくり返すには `(조건)인 동안 { … }.` と書いてください。"]],[/^(?:파싱 실패: )?E_V25_DO_BLOCK_REMOVED: .*`마침`이 있어/u,()=>["`{ … }하고` is no longer used. It holds `돌려줘` or `마침`, so removing only the braces would change the answer. Move this part into its own `셈씨` or `움직씨`.","`{ … }하고` は使えなくなりました。中に `돌려줘` か `마침` があるので、波かっこを消すだけでは答えが変わります。この部分を `셈씨` か `움직씨` に分けてください。"]],[/^(?:파싱 실패: )?E_V25_DO_BLOCK_REMOVED: /u,()=>["`{ … }하고` is no longer used. Remove `하고` and the braces and keep the sentences inside. Give any name made inside with `:=` a new name that is not used outside.","`{ … }하고` は使えなくなりました。`하고` と波かっこを消し、中の文をそのまま書いてください。中で `:=` を使って作った名前は、外で使っていない新しい名前に変えてください。"]],[/^(?:파싱 실패: )?E_V25_BARE_BLOCK: /u,()=>["`{ … }` alone is not a sentence. Remove the braces and keep the sentences inside. Give any name made inside with `:=` a new name that is not used outside.","`{ … }` だけでは文になりません。波かっこを消し、中の文をそのまま書いてください。中で `:=` を使って作った名前は、外で使っていない新しい名前に変えてください。"]],[/^(?:파싱 실패: )?NAME-LINT-01: 조사 '([^']+)'/u,t=>["`"+t+"` is a Korean particle, so it cannot be a name by itself. Use another name.","`"+t+"` は韓国語の助詞なので、それだけでは名前に使えません。別の名前にしてください。"]],[/^(?:파싱 실패: )?NAME-LINT-01: (?:예약어 )?'([^']+)'/u,t=>["`"+t+"` is a word the language already uses, so it cannot be a name. Use another name.","`"+t+"` は言語がすでに使っている言葉なので、名前に使えません。別の名前にしてください。"]],[/^(?:파싱 실패: )?E_HOOK_CONDITION_ACTS: .*여기서 부른 `([^`]+)`.*무작위/u,t=>["The condition of `이 될때` only looks. Calling `"+t+"` here would change the next random value each time. Store the drawn value in a name and compare that name.","`이 될때` の条件は見るだけです。ここで `"+t+"` を呼ぶと、そのたびに次の乱数が変わります。引いた値を名前に入れ、条件ではその名前を比べてください。"]],[/^(?:파싱 실패: )?E_HOOK_CONDITION_ACTS: .*여기서 부른 `([^`]+)`/u,t=>["The condition of `이 될때` only looks. Calling `"+t+"` here could change the world. Store its answer in a name and compare that name.","`이 될때` の条件は見るだけです。ここで `"+t+"` を呼ぶと世界が変わることがあります。答えを名前に入れ、条件ではその名前を比べてください。"]],[/^(?:파싱 실패: )?E_HOOK_CONDITION_SETUP: .*만든 `([^`]+)`/u,t=>["The condition of `이 될때` is checked at the end of each step, so it cannot read `"+t+"`, which is made with `:=` inside an action. Make `"+t+"` in `채비 { … }.` at the top and delete that line in the action.","`이 될때` の条件はステップの終わりに確かめるので、動作の中で `:=` を使って作った `"+t+"` は読めません。いちばん上の `채비 { … }.` に `"+t+"` を書き、動作の中のその行は消してください。"]],[/^(?:파싱 실패: )?E_HOOK_CONDITION_SETUP: .*살핍니다\. `([^`]+)`/u,t=>["`이 될때` also checks its condition before the first step. Write the first value of `"+t+"` inside `채비 { … }.`.","`이 될때` は最初のステップの前にも条件を確かめます。`"+t+"` の最初の値を `채비 { … }.` の中に書いてください。"]],[/^(?:파싱 실패: )?E_HOOK_NESTED: `([^`]+)` 안에 `([^`]+)` 훅이.*적으세요: (`.+`)/u,(a,b,c)=>["Hook `"+b+"` is inside `"+a+"`. Hooks go only at the top level, or directly inside the starting action. Put the hook outside and write the rest inside it: "+c,"フック `"+b+"` が `"+a+"` の中にあります。フックを書けるのは、いちばん外側か、作品を始める動作のすぐ中だけです。フックを外に出し、残りをその中に書いてください: "+c]],[/^(?:파싱 실패: )?E_HOOK_NESTED: `([^`]+)` 안에 `([^`]+)` 훅이.*/u,(a,b,c)=>["Hook `"+b+"` is inside `"+a+"`. Hooks go only at the top level, or directly inside the starting action. Write the two hooks side by side. If the inner work should run only when the outer hook runs, remove the inner hook's heading and keep its work.","フック `"+b+"` が `"+a+"` の中にあります。フックを書けるのは、いちばん外側か、作品を始める動作のすぐ中だけです。二つのフックを並べて書いてください。外側のフックが動くときだけの仕事なら、内側のフックの見出しを消し、仕事だけを残してください。"]],[/^(?:파싱 실패: )?E_CONDITION_ACTION_CALL: .*여기서 부른 `([^`]+)`.*인 동안/u,(a,b,c)=>["A condition only looks, so it cannot call `"+a+"`, which is an action or calls one. Store its answer in a name before the loop, compare that name, and store it again at the end of the loop.","条件は見るだけなので、動作である(または動作を呼ぶ) `"+a+"` は呼べません。くり返しの前に答えを名前に入れ、条件ではその名前を比べ、くり返しの終わりでもう一度入れてください。"]],[/^(?:파싱 실패: )?E_CONDITION_ACTION_CALL: .*여기서 부른 `([^`]+)`/u,(a,b,c)=>["A condition only looks, so it cannot call `"+a+"`, which is an action or calls one. Store its answer in a name first and use that name in the condition: `값 := () 마시기. (값 > 0)이면 { … }.`","条件は見るだけなので、動作である(または動作を呼ぶ) `"+a+"` は呼べません。先に答えを名前に入れ、条件ではその名前を使ってください: `값 := () 마시기. (값 > 0)이면 { … }.`"]],[/^예제 파일을 불러오지 못했습니다: (.+) \((.+)\)$/u,(a,b)=>["Could not load the example file: "+a+" ("+b+")","例のファイルを読み込めませんでした: "+a+" ("+b+")"]],[/^(?:E_[A-Z0-9_]+: )?(?:파싱 실패: )?`수`라는 씨는 없습니다\. 바른수\(정수\)[\s\S]*$/u,()=>["There is no kind called `수`. Choose one of 바른수 (integer), 나눔수 (fraction), 정확수 (exact number) or 셈수 (approximate number).","`수` という種類はありません。바른수（整数）・나눔수（分数）・정확수（正確な数）・셈수（近似の数）から選んで書いてください。"]],[/^(?:E_[A-Z0-9_]+: )?(?:파싱 실패: )?`(.+?)`이?라는 씨는 없습니다\. 씨 이름을 확인하세요[\s\S]*$/u,a=>["There is no kind called `"+a+"`. Check the name of the kind.","`"+a+"` という種類はありません。種類の名前を確かめてください。"]],[/^(?:E_[A-Z0-9_]+: )?(?:파싱 실패: )?(.+?)에는 셈수가 필요합니다\. 나눔수는 저절로 바꾸지 않습니다\. `(.+?)`처럼 쓰고[\s\S]*$/u,(a,b)=>["`"+a+"` needs an approximate number (셈수). A fraction is not converted automatically. Write `"+b+"`, and start the name that holds the answer as 셈수 too: `높이 := (0) 셈수로.`","`"+a+"` には近似の数（셈수）が必要です。分数は自動では変わりません。`"+b+"` のように書き、答えを入れる名前も `높이 := (0) 셈수로.` のように 셈수 で始めてください。"]],[/^(?:E_[A-Z0-9_]+: )?(?:파싱 실패: )?함수 자리에는 글이 아니라 셈씨를 넘깁니다\. 셈씨 이름을 따옴표 없이 쓰세요: (.+)$/u,a=>["This place takes a function (셈씨), not text. Write the function name without quotes: "+a,"ここには文字ではなく関数（셈씨）を渡します。関数の名前を引用符なしで書いてください: "+a]],[/^(?:E_[A-Z0-9_]+: )?(?:수 종류의 정적 공급을 확정할 수 없습니다: )?선택 위치의 씨는 바른수여야 합니다: 소수나 나눗셈이 든 셈의 답은 [\s\S]*$/u,()=>["The position to pick must be an integer (바른수). The answer of a calculation with a decimal or a division is a fraction (나눔수), even when it comes out whole. To use it here, add `바른수로`, as in `(6 / 2) 바른수로`.","選ぶ位置は整数（바른수）でなければなりません。小数や割り算が入った計算の答えは、割り切れても分数（나눔수）です。ここで使うには `(6 / 2) 바른수로` のように `바른수로` を付けてください。"]],[/^(?:E_[A-Z0-9_]+: )?(?:파싱 실패: )?이 모듬에서 정의되지 않은 호출 이름입니다: (.+?)\. 이 모듬에 정의하거나[\s\S]*$/u,a=>["The name `"+a+"` is called, but it is not defined in this module. Define it here, or call an exposed name through its import alias.","`"+a+"` という名前を呼んでいますが、このモジュールでは定義されていません。ここで定義するか、公開された名前を取り込みの別名を付けて呼んでください。"]],[/^(?:파싱 실패: )?E_SEED_NAME_UNMADE: 움직씨 `([^`]+)`(?:이\(가\)|이|가) 쓰는 이름 `([^`]+)`/u,(a,b,c)=>["Action `"+a+"` uses `"+b+"`, but no such name has been made. Make it first at the top with `채비 { "+b+" := … }.`, or receive it as an input of the action.","動作 `"+a+"` が使う名前 `"+b+"` は、まだ作られていません。いちばん上で `채비 { "+b+" := … }.` と先に作るか、動作の入力として受け取ってください。"]],[/^(?:파싱 실패: )?E_SUM_MATCH_BINDER_CAPTURE: 바깥에 이미 `([^`]+)`.*움직씨로 빼세요/u,t=>["The name `"+t+"` already exists outside, so a branch cannot receive its value under the same name. Rename the outer `"+t+"`, or move this branch into an action written above the outer `"+t+"`.","外側にすでに `"+t+"` という名前があるので、枝で同じ名前を使って値を受け取ることはできません。外側の `"+t+"` を別の名前に変えるか、この分かれ道を外側の `"+t+"` より上に書いた動作に移してください。"]],[/^(?:파싱 실패: )?E_SUM_MATCH_BINDER_CAPTURE: 바깥에 이미 `([^`]+)`/u,t=>["The name `"+t+"` already exists in `채비`, so a branch cannot receive its value under the same name. Rename `"+t+"` in `채비`.","`채비` にすでに `"+t+"` という名前があるので、枝で同じ名前を使って値を受け取ることはできません。`채비` の `"+t+"` を別の名前に変えてください。"]],[/고름씨나 맺음의 값은 아직 `채비`/u,()=>["A `고름씨` or `맺음` value cannot be stored in a `채비` name yet. Store true or false, a number, or text instead.","`고름씨` や `맺음` の値は、まだ `채비` の名前に入れられません。代わりに真偽、数、文字列のどれかを入れてください。"]],[/이름을 처음 정할 때는 `:=`를 씁니다/u,()=>["`=` cannot make a new name. Give the first value with `:=`.","初めて使う名前に「=」は使えません。最初の値は「:=」で決めてください。"]],[/값을 넣을 때는 `<-`를 씁니다/u,()=>["To put a value into a name that already exists, use `<-`.","値を代入するときは「<-」を使います。"]],[/이름을 처음 정하면 `:=`를, 이미 있는 이름에 값을 넣으면 `<-`를 씁니다/u,()=>["Use `:=` to make a new name, and `<-` to put a value into a name that already exists.","名前を初めて定めるときは「:=」を、すでにある名前に値を代入するときは「<-」を使います。"]],[/같은지 볼 때는 `==`를 씁니다/u,()=>["To check whether two values are equal, use `==`.","等しいかどうかを調べるときは「==」を使います。"]],[/같은 지역 범위에 같은 이름을 중복 결속할 수 없습니다/u,()=>["This name is already made in the same place. To change its value, use `<-`.","同じ範囲に同じ名前がすでにあります。値を変えるときは「<-」を使います。"]],[/^(-?\d+)번 칸은 없습니다\. 차림에 값이 (\d+)개 있습니다\. 첫 칸은 \[0\], 마지막 칸은 \[(\d+)\]/u,(t,n,e)=>["There is no place ["+t+"]. The list has "+n+" values: the first is [0] and the last is ["+e+"].","["+t+"] の位置はありません。列には値が"+n+"個あり、最初は [0]、最後は ["+e+"] です。"]],[/^(-?\d+)번 칸은 없습니다\. 차림에 값이 하나 있습니다/u,t=>["There is no place ["+t+"]. The list has one value. Use [0].","["+t+"] の位置はありません。列の値は一つです。[0] を使ってください。"]],[/^(-?\d+)번 칸은 없습니다\. 빈 차림/u,t=>["There is no place ["+t+"]. The list is empty.","["+t+"] の位置はありません。列は空です。"]],[/설정 마디수는 1 이상의 정수여야 합니다/u,()=>["The number of steps must be a whole number, 1 or more. Put `:` before the number, not `:=`.","ステップ数は1以上の整数にします。数の前は `:=` ではなく、半角の `:` にしてください。"]],[/^수치가 필요합니다$/u,()=>["A number is needed here. Check the values you calculate with or compare.","ここには数が必要です。計算や比較に使っている値を確かめてください。"]],[/^함수 '([^']+)'(?:을|를) 찾을 수 없습니다$/u,t=>["Function not found: "+t+". Check the name.","関数が見つかりません: "+t+"。名前を確かめてください。"]],[/^(\S+?)[은는] 인자 (\d+)개를 받습니다$/u,(t,n)=>["`"+t+"` takes "+n+(n==="1"?" value":" values")+". Check how many values you put in the parentheses.","`"+t+"` に渡す値は"+n+"個です。かっこの中の値の数を確かめてください。"]]];function w(t){const n=t.replace(/^파싱 실패: (?=(?:E_[A-Z0-9_]+|NAME-LINT-\d+): )/u,"").replace(/^(?:E_[A-Z0-9_]+|NAME-LINT-\d+): (?=[^\s=]*[가-힣`'])/u,"");return placed(n.replace(/ \(\d+:\d+\)$/u,""))}r(w,"withoutCode");/* \uC148\uC758 \uC528\uB97C \uC815\uD558\uC9C0 \uBABB\uD55C \uAE00: \uC790\uB9AC \uC22B\uC790\uC640 \uB178\uB4DC \uBC88\uD638 \uB300\uC2E0 \uADF8 \uC790\uB9AC\uC758 \uC6D0\uBB38\uB9CC \uBCF4\uC778\uB2E4. \uAE4C\uB2ED\uC774 \uC0AC\uB78C \uB9D0\uC774\uBA74 \uC55E\uBA38\uB9AC\uB3C4 \uBE80\uB2E4. \uC6D0\uB798 \uAE00\uC740 \uAC1C\uBC1C\uC790 \uBCF4\uAE30\uC5D0 \uADF8\uB300\uB85C \uC788\uB2E4. */function placed(t){const n=/^(\uC218 \uC885\uB958\uC758 \uC815\uC801 \uACF5\uAE09\uC744 \uD655\uC815\uD560 \uC218 \uC5C6\uC2B5\uB2C8\uB2E4: )([\s\S]*) \((?:[^()\n]|\([^()\n]*\))*?:(?:Some\(Span \{ start: \d+, end: \d+ \}\)|None); \uB178\uB4DC=\d+; \uC6D0\uBB38=(".*")\)$/u.exec(t);if(!n)return t;let c=n[3];try{c=JSON.parse(c)}catch{c=c.slice(1,-1)}const l=[...c.replace(/\s+/gu," ").trim()],q=l.length>60?l.slice(0,60).join("")+"\u2026":l.join("");return(/owner|\uB178\uB4DC|\uC11C\uBA85/u.test(n[2])?n[1]:"")+n[2]+(q?" (\uC6D0\uBB38: "+q+")":"")}r(placed,"placed");const lockedNow={ko:"\uc774 \uc791\ud488\uc740 \uc9c0\uae08 \ub354 \uc2e4\ud589\ud558\uac70\ub098 \uc800\uc7a5\ud560 \uc218 \uc5c6\uc5b4\uc694. \ucc3d\uc744 \ub2eb\uc9c0 \ub9d0\uace0 \uc704\uc758 \u2018\ubcf4\uad00\u2019\uc5d0\uc11c \uc6d0\ubb38\uc744 \uba3c\uc800 \ub0a8\uae30\uc138\uc694.",en:"This work cannot be run or saved right now. Do not close this window. Use \u201cKeep\u201d above to keep your source first.",ja:"\u3053\u306e\u4f5c\u54c1\u306f\u4eca\u3001\u5b9f\u884c\u3082\u4fdd\u5b58\u3082\u3067\u304d\u307e\u305b\u3093\u3002\u30a6\u30a3\u30f3\u30c9\u30a6\u3092\u9589\u3058\u305a\u306b\u3001\u307e\u305a\u4e0a\u306e\u300c\u4fdd\u7ba1\u300d\u3067\u539f\u6587\u3092\u6b8b\u3057\u3066\u304f\u3060\u3055\u3044\u3002"};const notStarted={ko:"\uc2e4\ud589\uc744 \uc2dc\uc791\ud558\uc9c0 \ubabb\ud588\uc5b4\uc694. \ucc3d\uc744 \ub2eb\uc9c0 \ub9d0\uace0 \uc704\uc758 \u2018\ubcf4\uad00\u2019\uc5d0\uc11c \uc6d0\ubb38\uc744 \uba3c\uc800 \ub0a8\uae34 \ub4a4 \ub2e4\uc2dc \uc2e4\ud589\ud574 \ubcf4\uc138\uc694.",en:"The run could not start. Do not close this window. Use \u201cKeep\u201d above to keep your source first, then run it again.",ja:"\u5b9f\u884c\u3092\u59cb\u3081\u3089\u308c\u307e\u305b\u3093\u3067\u3057\u305f\u3002\u30a6\u30a3\u30f3\u30c9\u30a6\u3092\u9589\u3058\u305a\u306b\u3001\u307e\u305a\u4e0a\u306e\u300c\u4fdd\u7ba1\u300d\u3067\u539f\u6587\u3092\u6b8b\u3057\u3066\u304b\u3089\u3001\u3082\u3046\u4e00\u5ea6\u5b9f\u884c\u3057\u3066\u304f\u3060\u3055\u3044\u3002"};function lockedAdvice(t,n,e){const i=h(t,n).trim();if(!Object.hasOwn(lockedNow,e))return null;if(t==="E_VC04_COMPLETE_RESOURCE_BINDING"&&i==="InvalidInput")return notStarted[e];return/^E_(?:SOURCE|VC04)_[A-Z_]+$/u.test(t??"")&&i==="RecoveryRequired"?lockedNow[e]:null}r(lockedAdvice,"lockedWorkAdvice");function E(t,n,e,z){const q=lockedAdvice(t,n,e);if(q)return q;const i=h(t,n);if(e==="en"||e==="ja"){const head=missingHeader(i,n,z);if(head)return head[e==="en"?0:1];for(const[a,c]of m){const l=a.exec(i)??a.exec(t+": "+i);if(l)return c(l[1]??"",l[2]??"",l[3]??"")[e==="en"?0:1]}return w(i)}if(e!=="ko"||!u)return w(i);let o=null;try{o=u({code:t,message:String(n??"")},typeof z=="string"?{sourceText:z}:z&&typeof z.source=="string"?{sourceText:z.all??z.source,file:z.source,span:z.span}:void 0)}catch{return w(i)}if(!o)return w(i);const s=o.facts.map(([a,c])=>a+": "+c).join(", ");return[o.what+(s?" ("+s+")":""),o.how].filter(Boolean).join(" ")}r(E,"explainDiagnostic");
// Student-facing guidance for common diagnostics. Keep source ranges and
// producer messages intact, and interpolate only captured names or values.
const lessonRules = [
  [/^\d+줄 끝에 마침표\(\.\)가 빠진 것 같습니다/u,
    "문장 끝에 마침표(.)를 붙이세요.", "End the statement with a period (.).", "文末にピリオド（.）を付けてください。"],
  [/^문장 종결: 짝이 없는 .\).가 있습니다/u,
    "닫는 괄호 )에 맞는 여는 괄호 (가 없습니다. 앞을 살펴보세요.", "This ) has no matching (. Check the opening bracket.", "この「)」に対応する「(」がありません。手前の括弧を確認してください。"],
  [/^함수 '([^']+)'(?:을|를) 찾을 수 없습니다/u,
    "함수 ‘$1’을 찾지 못했습니다. 이름과 쓰려는 기능을 확인하세요.", "Cannot find the function “$1”. Check its name and what it does.", "関数「$1」が見つかりません。名前と使い方を確認してください。"],
  [/^문장 종결$/u,
    "여기서 문장이 끝나지 않습니다. 앞에 빠진 기호나 이름이 있는지 확인하세요.", "This statement is incomplete. Check for a missing symbol or name just before this point.", "文がここで終わっていません。直前に記号や名前が抜けていないか確認してください。"],
  [/^(?:이름을|이름과 씨를|셈씨를|묶음씨를) (?:처음 정할|처음 정의할) 때는 .:=.를 씁니다/u,
    "처음 만들 때는 = 대신 :=를 쓰세요.", "Use := instead of = when defining something for the first time.", "初めて定義するときは「=」ではなく「:=」を使ってください。"],
  [/^파라미터$/u,"받는 자리의 이름과 씨를 확인하세요. 예: (물:바른수)","Check the parameter name and type. Example: (물:바른수)","引数の名前と型を確認してください。例: (물:바른수)"],
  [/^\)$/u,"여는 괄호와 짝이 되도록 )를 적으세요.","Add the closing parenthesis ).","閉じ丸括弧「)」を付けてください。"],
  [/^표현식$/u,"여기에는 값이나 계산식이 필요합니다.","Write a value or an expression here.","ここには値か式が必要です。"],
  [/^정의되지 않은 이름입니다: ([^\s(]+)/u,
    "‘$1’이 아직 정해지지 않았습니다. 먼저 값을 넣거나 철자를 확인하세요.", "“$1” is undefined. Give it a value first or check the spelling.", "「$1」は未定義です。先に値を入れるか、綴りを確認してください。"],
  [/^받는 자리는 .\(이름:씨\).로 적습니다/u,
    "받는 자리에는 이름과 씨를 함께 적으세요. 예: (물:바른수)", "Write the parameter name and type together. Example: (물:바른수)", "引数の名前と型を一緒に書いてください。例: (물:바른수)"],
  [/^\]$/u,"차림이나 칸의 끝에 ]를 적으세요.","Close the list or index with ].","列や位置の指定を「]」で閉じてください。"],
  [/^0으로 나눌 수 없습니다/u,"나누는 수가 0입니다. 0이 아닌 수로 나누세요.","The divisor is zero. Divide by a nonzero number.","割る数が0です。0以外の数で割ってください。"],
  [/^:$/u,"이름과 씨 또는 값 사이에 :를 적으세요.","Put : between the name and its type or value.","名前と型または値の間に「:」を書いてください。"],
  [/^공개 관측 선언이 없거나 모호합니다/u,"보기에 쓸 값이 어느 내보임에서 오는지 하나로 정해 주세요.","Make sure exactly one observation supplies the value used in this view.","この表示に使う値が、どの観測から来るか一つに決めてください。"],
  [/^같은 지역 범위에 같은 이름을 중복 결속/u,"같은 구역에서 이 이름을 이미 썼습니다. 다른 이름을 쓰세요.","This name is already in use here. Choose another name.","この範囲では同じ名前がすでに使われています。別の名前を選んでください。"],
  [/^자기 결과 자리 이름을 지역 결속으로/u,"셈씨 이름은 답을 담는 자리입니다. 같은 이름을 새로 만들지 말고 <-로 답을 넣으세요.","The function name holds its result. Use <- to assign the result instead of declaring that name again.","関数名は結果を入れる場所です。同じ名前を再定義せず、「<-」で結果を入れてください。"],
  [/^정수 값이 필요합니다/u,"여기에는 소수나 분수가 아닌 정수가 필요합니다.","Use an integer here, rather than a decimal or fraction.","ここには小数や分数ではなく整数を使ってください。"],
  [/^연산자 ([+\-*/])의 피연산자 형식이 맞지 않습니다: (글|수) [+\-*/] (글|수)$/u,
    "연산자 $1에는 $2, $3 조합을 쓸 수 없습니다. 양쪽 값의 씨를 확인하세요.", "You cannot use $1 with $2 and $3. Check the types of both values.", "「$1」では$2と$3を計算できません。両方の型を確認してください。"],
  [/^변환할 수 크기 또는 수의 씨가 맞지 않습니다/u,"바꾸려는 수의 크기와 씨가 허용 범위에 드는지 확인하세요.","Check that the number is in range and has the right type for this conversion.","変換する数の大きさが範囲内か、型が合っているか確認してください。"],
  [/^이 중괄호를 닫는/u,"여는 중괄호 {에 맞는 }를 적으세요.","Close the opening brace { with a matching }.","開いた中括弧「{」に対応する「}」を書いてください。"],
  [/^한 차림에 글과 수를 함께 담을 수 없습니다/u,"글과 수를 한 차림에 섞지 말고 두 차림으로 나누세요.","Keep text and numbers in separate lists.","文字列と数を混ぜず、別々の列に入れてください。"],
  [/^글무늬 블록이 닫히지 않았습니다/u,"글무늬의 끝에 }를 적고 안쪽 괄호도 확인하세요.","Close the text template with }. Check the braces inside it too.","文字列テンプレートを「}」で閉じ、内側の括弧も確認してください。"],
  [/^공개하지 않은 이름입니다: ([^\s]+)/u,"‘$1’은 밖에서 쓸 수 있는 이름이 아닙니다. 공개된 이름을 확인하세요.","“$1” is not exported. Check which names are available outside the module.","「$1」は公開されていません。モジュールの外から使える名前を確認してください。"],
  [/^글은 크기 비교에 쓸 수 없습니다/u,"글로 크기를 비교할 수 없습니다. 양쪽에 수를 쓰세요.","To compare magnitudes, use numbers on both sides instead of text.","大小を比べるときは、文字列ではなく両側に数を使ってください。"],
  [/^(?:수치|수 값)[이가] 필요합니다/u,"여기에는 수가 필요합니다. 값이 글인지 확인하세요.","A number is required here. Check whether the value is text.","ここには数が必要です。値が文字列になっていないか確認してください。"],
  [/^셈씨나 움직씨의 이름을 찾지 못했습니다: '([^']+)'/u,"‘$1’이라는 셈씨나 움직씨를 찾지 못했습니다. 이름과 부르는 법을 확인하세요.","Cannot find a function or action called “$1”. Check its name and how to call it.","「$1」という関数や手続きが見つかりません。名前と呼び方を確認してください。"],
  [/^인덱스는 정수여야 합니다/u,"차림의 칸 번호에는 정수를 쓰세요. 첫 칸은 0입니다.","Use an integer for the list index. The first index is 0.","列の位置には整数を使ってください。最初の位置は0です。"],
  [/^묶음에 .([^`]+). 필드가 없습니다/u,"이 묶음에는 ‘$1’ 칸이 없습니다. 점 뒤의 칸 이름을 확인하세요.","This record has no field “$1”. Check the name after the dot.","このレコードに「$1」という項目はありません。点の後の名前を確認してください。"],
  [/^:=$/u,"이름을 처음 정할 때는 :=를 적으세요.","Use := when you first define a name.","名前を初めて定義するときは「:=」を書いてください。"],
  [/^이 식의 값을 쓰는 곳이 없습니다/u,"이 식의 값이 쓰이지 않습니다. 이름에 담거나 식 뒤에 보여주기를 적으세요.","This value is unused. Assign it to a name or write 보여주기 after the expression.","式の値が使われていません。名前に入れるか、式の後に「表示」を書いてください。"],
  [/^.채비.의 이름 도입에는/u,"채비에서 이름을 처음 정할 때는 = 대신 :=를 쓰세요. 예: 물 := 값.","In 채비, introduce a name with :=, not =. Example: 물 := 값.","「채비」で名前を初めて定義するときは「=」ではなく「:=」を使います。例: 물 := 값."],
  [/^단위는 수치에만 붙일 수 있습니다/u,"단위는 글이 아니라 수에 붙이세요. 예: 3@m","Attach a unit to a number, not to text. Example: 3@m","単位は文字列ではなく数に付けてください。例: 3@m"],
  [/^핀=([^\s]+) 기대=([^\s]+) 실제=([^\s]+)/u,"‘$1’ 자리의 씨가 다릅니다. 필요한 씨는 $2, 들어온 씨는 $3입니다.","“$1” expects $2, but received $3.","「$1」には$2が必要ですが、$3が渡されました。"],
  [/^두 값으로 어떤 셈을 할 수 있는지 정할 수 없습니다/u,"두 값으로 할 계산을 정할 수 없습니다. 두 값이 모두 주어졌는지, 수의 씨가 맞는지 확인하세요.","The calculation is ambiguous. Check that both values are present and their number types agree.","計算を決められません。両方の値があり、数の型が合っているか確認してください。"],
  [/^([^\s]+)의 (?:재결속|정의) 형식이 맞지 않습니다: 기대 ([^,]+), 실제 ([^\s]+)/u,"‘$1’의 씨가 다릅니다. 필요한 씨는 $2, 들어온 씨는 $3입니다.","“$1” expects $2, but received $3.","「$1」には$2が必要ですが、$3が入りました。"],
  [/^\.$/u,"문장 끝에 마침표(.)를 적으세요.","Put a period (.) at the end of the statement.","文末にピリオド（.）を書いてください。"],
  [/^설정 마디수는 1 이상의 정수/u,"마디수에는 1 이상의 정수를 쓰세요. 예: 마디수=4.","Use a whole number of at least 1 for 마디수. Example: 마디수=4.","「마디수」には1以上の整数を使ってください。例: 마디수=4."],
  [/^선언 이름$/u,"새로 만들 이름을 적으세요. 불필요한 마침표가 있는지도 확인하세요.","Write the name you want to define. Check for an extra period.","定義する名前を書いてください。余分なピリオドがないかも確認してください。"],
  [/^두 값의 씨를 함께 쓸 수 없습니다/u,"두 값을 함께 쓸 수 없습니다. 수의 씨와 단위를 확인하세요.","These values cannot be used together. Check their number types and units.","この二つの値は一緒に使えません。数の型と単位を確認してください。"],
  [/^정확수 연산에는 정확한 수 또는 정확한 단위량/u,"정확수 계산에는 정확한 수나 정확한 단위량만 쓰세요.","Use exact numbers or exact quantities with units for this calculation.","この計算には正確な数か、単位の付いた正確な量を使ってください。"],
  [/^차림 위치는 수여야 합니다/u,"차림의 칸을 고를 때는 글 대신 숫자로 위치를 적으세요.","Use a number, not text, to select a position in a list.","列の位置を指定するときは、文字列ではなく数を使ってください。"],
  [/^.([^`]+).을\(를\) 부를 때 이름표를 적은 자리/u,"‘$1’을 부를 때는 모든 값에 이름표를 붙이거나 모두 빼고 순서대로 적으세요.","When calling “$1”, name every argument or leave all names out and use the declared order.","「$1」を呼ぶときは、すべての引数に名前を付けるか、すべての名前を省いて宣言順に書いてください。"],
  [/^빈 .차림\[\].을 첫 값으로/u,"빈 차림은 담을 값의 씨를 먼저 적으세요. 예: 점수들:(바른수)차림 := 차림[].","For an empty list, specify the item type first. Example: 점수들:(바른수)차림 := 차림[].","空の列には要素の型を先に指定してください。例: 점수들:(바른수)차림 := 차림[]."],
  [/^이름형 값꾸러미 필드는/u,"이름을 쓰는 값꾸러미는 모든 칸을 이름:값으로 적으세요. 순서만으로 적는 칸을 섞지 마세요.","Write every named field as name:value. Do not mix named and positional entries.","名前付きの項目はすべて「名前:値」で書き、位置だけで指定する項目を混ぜないでください。"],
  [/^원문의 모든 차림 공급에서 위치 (\d+)가 범위 밖입니다/u,"어느 차림에도 $1번 칸이 없습니다. 칸 수와 번호를 확인하세요.","Index $1 is outside every possible list. Check the index and list length.","どの列にも位置$1はありません。位置と列の長さを確認してください。"],
  [/^위치형 위치가 범위를 벗어났습니다/u,"꾸러미에 없는 칸입니다. 첫 칸은 0이고 마지막 칸은 칸 수보다 하나 작습니다.","That position is outside the tuple. Indexing starts at 0 and ends one before the length.","その位置は組の範囲外です。最初は0、最後は要素数より1小さい位置です。"],
  [/^.\$갈래. 앞에는/u,"갈래 앞에 어느 고름씨의 갈래인지 이름을 적으세요.","Write the name of the choice type before its branch.","分岐の前に、どの選択型の分岐かを示す名前を書いてください。"],
  [/^설정에 ‘([^’]+)’ 항목은 없습니다/u,"설정에는 ‘$1’ 항목이 없습니다. 설정 블록이 닫혔는지 확인하세요.","“$1” is not a setting. Check that you closed the settings block.","「$1」は設定項目ではありません。設定ブロックを閉じたか確認してください。"],
  [/^넣을 값을 앞에/u,"넣을 값을 먼저 쓰고 셈씨 이름을 뒤에 적으세요. 예: ((0 - 3) 절댓값) 보여주기.","Write the argument first and the function name after it. Example: ((0 - 3) 절댓값) 보여주기.","引数を先に書き、その後に関数名を書いてください。例: ((0 - 3) 절댓값) 보여주기."],
  [/^묶음씨 정의의 마침표/u,"묶음씨 정의 끝에 마침표(.)를 붙이세요.","End the record type definition with a period (.).","レコード型の定義の末尾にピリオド（.）を付けてください。"],
  [/^두 값이 0 이상 정수이고/u,"두 값이 모두 0 이상의 정수인지, 새 값이 이전 값보다 작은지 확인하세요.","Check that both values are nonnegative integers and the new value is smaller.","両方が0以上の整数で、新しい値が前の値より小さいか確認してください。"],
  [/^(\d+)번 칸은 없습니다\. 차림에 값이 (\d+)개 있습니다\. 첫 칸은 \[(\d+)\], 마지막 칸은 \[(\d+)\]/u,
    "$1번 칸은 없습니다. 값 $2개가 있는 차림에서 [$3]부터 [$4] 사이를 고르세요.","Index $1 is out of range. This list has $2 items. Choose an index from $3 to $4.","位置$1は範囲外です。列には$2個の値があります。$3から$4の間で選んでください。"],
  [/^단위가 붙은 수는 어느 단위의 정수로/u,"맞출 단위로 나눈 뒤 반올림하고 같은 단위를 다시 곱하세요.","Divide by the unit to round to, round the number, then multiply by the same unit.","丸めたい単位で割ってから数を丸め、同じ単位を掛けてください。"],
  [/^글 위치가 글자 수 범위를 벗어났습니다/u,"글에 없는 위치입니다. 글자 수와 위치 번호를 확인하세요.","That position is outside the text. Check the character count and position.","文字列の範囲外です。文字数と位置を確認してください。"],
  [/^이미 정의된 이름을 다시 정의할 수 없습니다: ([^\s]+)/u,"‘$1’이 이미 있습니다. 값을 바꾸려면 <-를 쓰고, 새 값에는 다른 이름을 붙이세요.","“$1” is already defined. Use <- to change its value or choose a new name.","「$1」は定義済みです。値を変えるには「<-」を使うか、新しい名前を付けてください。"],
  [/^(최솟값|최댓값)에는 글 대신 수를 넣으세요/u,"$1을 구하려면 글 대신 수를 쓰세요.","Use numbers, not text, to find the $1.","$1を求めるには、文字列ではなく数を使ってください。"],
];
function lessonAdvice(code, message, locale) {
  const head=String(message??'').split('\n')[0].replace(/^(?:파싱 실패: |E_[A-Z0-9_]+: )+/u,'');
  const examples=[
    [/^설정 마디수는 1 이상의 정수/u,'마디수는 1 이상의 정수로 정하세요. 예: 마디수=4.','Use a positive integer, as in 마디수=4.','1以上の整数を使います。例：마디수=4.'],
    [/^설정에서 마디수 뒤에 쌍점/u,'마디수 뒤에 =를 쓰세요. 예: 마디수=3.','Use = after 마디수, as in 마디수=3.','마디수 の後に = を書きます。例：마디수=3.'],
    [/^(?:E_PACK_MIXED_SHAPE: )?여기는 이름표를 받지 않습니다/u,'이 자리에는 이름표를 쓸 수 없어요. 한 칸 묶음은 (id:3), 두 칸 묶음은 (id=3, 값=4)처럼 쓰세요.','Labels are not allowed here. Use (id:3) for one field or (id=3, 값=4) for two fields.','ここでは名札を使えません。1項目なら (id:3)、2項目なら (id=3, 값=4) と書きます。'],
    [/^(?:여러 공개 관찰 필드는 모두|공개 관찰 식에는) `이름: 식`/u,'보여줄 값마다 이름을 붙이세요. 예: (점수=점수) 내보임.','Name each value, as in (점수=점수) 내보임.','値ごとに名前を付けます。例：(점수=점수) 내보임.'],
    [/^매김의 `범위:`에는 아직/u,'범위에는 ..를 쓰세요. 예: 범위=0..40.','Use .. for the range, as in 범위=0..40.','範囲には .. を使います。例：범위=0..40.']
  ];
  for(const [pattern,ko,en,ja] of examples)if(pattern.test(head))return ({ko,en,ja})[locale]??null;
  const heading = String(message ?? "").split("\n")[0]
    .replace(/^(?:파싱 실패: |E_[A-Z0-9_]+: )+/u, "")
    .replace(/ \(\d+:\d+\)$/u, "");
  if (heading.startsWith("보내는 문장에만 보낸 이의 이름을 적으세요.")) {
    return ({
      ko: "알림을 보낼 때는 받을 곳을 적으세요. 묶음의 칸을 읽으려면 ‘의’ 대신 점을 씁니다. 예: 철수.나이",
      en: "For a signal, specify the receiver. To read a field, use a dot instead of 의, as in 철수.나이.",
      ja: "通知を送るときは受け取る先を書いてください。項目を読むときは 의 ではなく点を使います。例：철수.나이"
    })[locale] ?? null;
  }
  if (heading.startsWith("수식의 0이 아닌 값이 현재 수 표현에서 0이 될 만큼 작습니다.")) {
    return ({
      ko: "수식 안의 값이 너무 작아 0이 됩니다. 어림값으로 계산해도 된다면 입력에 셈수로를 붙여 보세요. 예: x=((1) 셈수로).",
      en: "A nonzero value in the formula is too small to represent. For an approximate answer, try an approximate input, e.g. x=((1) 셈수로).",
      ja: "式の中の値が小さすぎて 0 になります。概算でよければ入力に 셈수로 を付けてみてください。例：x=((1) 셈수로)"
    })[locale] ?? null;
  }
  if (!/^(?:E_PARSE|E_RUNTIME_EXECUTION|E_CHECK_[A-Z_]+|E_TYPE_MISMATCH|E_RUNTIME_TYPE_MISMATCH|E_SYMBOL_NOT_EXPORTED|E_FIELD_MISSING|E_RECURSION_DECREASE_UNPROVED|E_SELECTION_BOUNDS|E_V25_DEFINITION_MIGRATION_REQUIRED)$/.test(code)) return null;
  if (!["ko", "en", "ja"].includes(locale)) return null;
  const first = String(message ?? "").split("\n")[0]
    .replace(/^파싱 실패: /u, "")
    .replace(/ \(\d+:\d+\)$/u, "");
  const body = first.replace(/^(?:\[?E_[A-Z0-9_]+\]?:? |CHARIM_INDEX_OUT_OF_RANGE: |이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: )+/u, "");
  const types = {글:["글","text","文字列"],수:["수","a number","数"],바른수:["바른수","an integer","整数"],나눔수:["나눔수","a fraction","分数"],최댓값:["최댓값","maximum","最大値"],최솟값:["최솟값","minimum","最小値"]};
  const index = ["ko","en","ja"].indexOf(locale);
  for (const [pattern, ...words] of lessonRules) {
    const parts = pattern.exec(body);
    if (!parts) continue;
    return words[index].replace(/\$(\d)/g, (_, n) => {
      const value = parts[Number(n)];
      const typeSlot = (code === "E_CHECK_TYPE_MISMATCH" || code === "E_RUNTIME_TYPE_MISMATCH")
        && Number(n) > 1;
      if (code === "E_RUNTIME_EXECUTION" && (value === "최솟값" || value === "최댓값")
          && body.startsWith(value + "에는 글 대신 수를")) return types[value][index];
      return typeSlot && Object.hasOwn(types, value) ? types[value][index] : value;
    });
  }
  return null;
}

function learnerHint(code, message, locale, hint) {
  const language = ["ko", "en", "ja"].indexOf(locale);
  if (language < 0) return null;
  const raw = String(message ?? "");
  const first = raw.split("\n")[0].replace(/^파싱 실패: /u, "").replace(/ \(\d+:\d+\)$/u, "");
  const source = typeof hint === "string" ? hint : hint?.all ?? hint?.source ?? "";
  const line = raw.split("\n")[1] ?? "";
  const choose = (ko, en, ja) => [ko, en, ja][language];

  if (code === "E_PARSE") {
    const pin = /^핀 '([^']+)'(?:을|를) 찾을 수 없습니다$/u.exec(first);
    if (pin) {
      return choose(
        "‘" + pin[1] + "’에 해당하는 받는 칸이 없어요. 부르는 곳의 = 앞을 셈씨가 받는 칸 이름으로 바꾸세요.",
        "There is no input named “" + pin[1] + "”. Replace the name before = with one listed in the function definition.",
        "「" + pin[1] + "」という引数はありません。= の前を、関数の定義にある引数名に直してください。"
      );
    }
    if(first==="표현식" && /\(\s*[\p{L}_][\p{L}\p{N}_]*\s*=\s*\)\s*내보임\./u.test(line)){
      return choose("표에 적을 값이 비었어요. = 뒤에 수를 넣어 (점=3) 내보임.처럼 쓰세요.",
        "The table cell is empty. Put a value after =, as in (점=3) 내보임.",
        "表に入れる値がありません。= の後に値を入れ、(점=3) 내보임. のように書いてください。");
    }
    if (first === "표현식" && /\(\s*[\p{L}_][\p{L}\p{N}_]*\s*:\s*\)/u.test(line)) {
      if (/\)\s*내보임\./u.test(line)) {
        return choose(
          "표에 적을 값이 비었어요. 점= 뒤에 수를 넣어 (점=3) 내보임.처럼 쓰세요.",
          "The table cell is empty. Put a value after =, as in (점=3) 내보임.",
          "表に入れる値がありません。= の後に値を入れ、(점=3) 내보임. のように書いてください。"
        );
      }
      return choose(
        "칸 이름 뒤에 값이 없어요. 쌍점 뒤에 값을 넣어 (값:3)처럼 쓰세요.",
        "The field has no value. Put a value after the colon, as in (값:3).",
        "欄の値がありません。コロンの後に値を入れ、(값:3) のように書いてください。"
      );
    }
    if (first === "owner.$갈래" && /맺음\./u.test(line)) {
      return choose(
        "맺음 뒤에 갈래 이름이 필요해요. 성공한 값을 받으려면 맺음.$잘됨(값)이라고 쓰세요.",
        "Choose a branch after 맺음. To read a successful result, write 맺음.$잘됨(값).",
        "맺음 の後に分岐名が必要です。成功した値を受け取るには 맺음.$잘됨(값) と書いてください。"
      );
    }
    if (first.startsWith("E_SUM_OWNER_UNSUPPORTED:") && /\)\s*[\p{L}\p{N}_]+\.\$잘됨\(/u.test(line)) {
      return choose(
        "잘됨을 어느 결과에서 찾을지 알 수 없어요. 성공과 실패를 나누는 자리라면 맺음.$잘됨(값)처럼 쓰세요.",
        "The result type for this branch is missing. To handle a successful result, use 맺음.$잘됨(값).",
        "分岐する結果の種類が分かりません。成功した値を扱うなら 맺음.$잘됨(값) と書いてください。"
      );
    }
  }
  if (code === "E_TYPE_MISMATCH" && first.includes("장면의 수 자리에는") && /가로범위\s*=\s*차림\s*\[\s*0\s*,\s*[\p{L}_]+\s*\]/u.test(source)) {
    return choose(
      "그림에 쓰는 수를 확인하세요. 가로범위에는 차림[0,10]처럼 단위 없는 수를 넣거나 먼저 이름에 수를 담으세요.",
      "Check the numbers in the scene. For a range such as 가로범위, use numbers without units or names you have already defined.",
      "図に使う数を確認してください。가로범위 などには単位のない数か、先に定義した名前を使ってください。"
    );
  }
  if (code === "E_SELECTION_BOUNDS" && first.includes("CHARIM_INDEX_OUT_OF_RANGE")) {
    return choose(
      "차림에 없는 칸 번호예요. 칸이 둘이면 [0]이나 [1]을 쓰세요. 괄호가 겹치면 바깥 차림부터 세세요.",
      "That index is outside the list. For two items, use [0] or [1]. For nested lists, check the outer index first.",
      "リストにその番号の要素はありません。2個なら [0] か [1] を使い、入れ子なら外側から確認してください。"
    );
  }
  if (code === "E_RUNTIME_EXECUTION" && first === "타입 오류: 글" && /\(\s*"[^"]*"\s*,\s*\d+\s*\)\s*자르기/u.test(source)) {
    return choose(
      "자르기의 둘째 값은 글이어야 해요. 빈칸에서 나누려면 (\"빵 물\", \" \") 자르기처럼 쓰세요.",
      "The second argument of 자르기 must be text. To split at spaces, write (\"빵 물\", \" \") 자르기.",
      "자르기 の第2引数には文字列が必要です。空白で分けるには (\"빵 물\", \" \") 자르기 と書いてください。"
    );
  }
  if (code === "E_RUNTIME_EXECUTION" && first === "거듭제곱은 바른수 지수가 필요합니다" && /\^\s*\d{20,}/u.test(source)) {
    return choose(
      "거듭제곱의 지수가 너무 커요. ^ 뒤에 더 작은 수를 넣어 2 ^ 10처럼 시험해 보세요.",
      "The exponent is too large. Try a smaller number after ^, as in 2 ^ 10.",
      "指数が大きすぎます。^ の後に小さい数を入れ、2 ^ 10 のように試してください。"
    );
  }
  if (code === "E_TYPE_MISMATCH" && first.startsWith("사인에는 셈수가 필요합니다") && /\(\s*\d+@m\s*\)\s*사인/u.test(source)) {
    return choose(
      "m은 길이 단위예요. 각도를 쓰려면 30@m 대신 30@도처럼 적으세요.",
      "m measures length. For an angle in degrees, use 30@도 instead of 30@m.",
      "m は長さの単位です。角度を度で表すなら 30@m ではなく 30@도 と書いてください。"
    );
  }
  return null;
}

function displayVersionText(value){return typeof value==="string"?value.replace(/이 시험판에서는(?= (?:도 단위가 있는 값의 크기를 견줄 수 없습니다|도를 씨 이름으로 쓸 수 없습니다|도 단위가 든 차림의 합계를 구할 수 없습니다|동기 알림))/u,"이 판에서는"):value}function displayEasyDiagnostic(...args){
 const [code,message,lang]=args;
 const raw=String(message??'');
 const depth=raw.match(/resource=call_depth,\s*actual=\d+,\s*limit=(\d+)/u);
 if(depth&&lang==='en')return 'Calls nested more than '+depth[1]+' levels deep. Check the stopping condition and whether each call moves closer to it.';
 if(depth&&lang==='ja')return '呼び出しが'+depth[1]+'段を超えました。終了条件と、呼び出すたびにその条件に近づくかを確認してください。';
 const space=raw.match(/이름 안의 전각 빈칸을 지우고 ([\p{L}\p{N}_]+)처럼 붙여 쓰세요/u);
 if(space){
   const name=space[1];
   if(lang==='en')return 'Remove the full-width space inside the name and write '+name+' without a space.';
   if(lang==='ja')return '名前の中の全角スペースを取り、'+name+' のように続けて書いてください。';
   if(lang==='ko')return '이름 안의 전각 빈칸을 지우고 '+name+'처럼 붙여 쓰세요.';
 }
 if(lang==='ko'){
   const line=raw.split(/\r?\n/u,1)[0];
   if(line.includes('半角のピリオド'))return '문장 끝에 반각 마침표(.)를 붙이세요. 예: 1 表示.';
   const width=line.match(/全角の「([^」]+)」を半角の「([^」]+)」/u);
   if(width)return '전각 '+width[1]+' 대신 반각 '+width[2]+'을 쓰세요.';
   const suggestion=line.match(/「([^」]+)」を使ってください/u);
   if(suggestion)return '일본어 글에서는 '+suggestion[1]+'을 쓰세요.';
   if(/E_J1_|[ぁ-んァ-ン]/u.test(line))return '일본어 글의 표시된 위치에서 낱말과 문장 끝의 마침표(.)를 확인하세요. 자세한 내용은 원문 진단에서 볼 수 있습니다.';
 }
 if(code==='E_BOIM_FIELD_NAME_REQUIRED'||/E_BOIM_FIELD_NAME_REQUIRED|(?:여러 공개 관찰 필드는 모두|공개 관찰 식에는) `이름: 식`/u.test(raw)){
   const advice={
     ko:'내보임의 각 칸에 이름=값을 쓰세요. 예: (점수=점수) 내보임.',
     en:'Use name=value for each field, as in (점수=점수) 내보임.',
     ja:'各項目を 名前=値 の形で書きます。例：(점수=점수) 내보임.'
   }[lang];
   if(advice)return advice;
 }
 // The original diagnostic and source span remain available to the detail view.
 const lines=raw.split(/\r?\n/u);
 const unitNote='수와 단위는 @로 붙여 쓰세요. 더할 때는 길이와 시간처럼 종류가 다른 단위를 섞지 마세요.';
 const oldNote='옛은 이제 정한 말입니다. 이름에는 다른 낱말을 쓰세요.';
 const marker=/ \(\d+:\d+\)$/u.test(lines[0])&&/^\s*\^+\s*$/u.test(lines[2]??'');
 if(lines.length===4&&marker&&lines[3]===oldNote&&lines[0].includes('옛은 마치면 조건 안에서만')){
   return ({en:'옛 is reserved. Choose another name.',ja:'옛 は予約語です。別の名前を使ってください。'})[args[2]]??oldNote;
 }
 if((lines.length===4&&marker||lines.length===2)&&lines.at(-1)===unitNote){
   const first=lines[0];
   if(/E_UNIT_FRACTION_GROUP|@ 뒤 단위 또는 자원|E_TYPE_MISMATCH: .*지수/u.test(first)){
     args[1]=lines.slice(0,-1).join('\n');
   }
 }
 const text=displayVersionText(parseAware(...args));
 return args[2]==='ko'&&typeof text==='string'&&text!==args[1]?adjustNameParticles(text):text;
}function parseAware(t,n,e,z){const hint=learnerHint(t,n,e,z);if(hint!==null)return hint;const lesson=lessonAdvice(t,n,e);if(lesson!==null)return lesson;if(t!=="E_PARSE"&&t!=="E_PROJECT_MODULE_PARSE")return E(t,n,e,z);const i=String(n??"");if(!/^(?:\uD30C\uC2F1 \uC2E4\uD328: |E_|NAME-LINT)/u.test(i)){const o="\uD30C\uC2F1 \uC2E4\uD328: "+i,s=E("E_PARSE",o,e,z);if(s!==w(h("E_PARSE",o)))return s}return E("E_PARSE",n,e,z)}r(parseAware,"easyDiagnostic");function h(t,n){const e=String(n??""),i=e.split(`
`),o=i.length>=3&&/ \(\d+:\d+\)$/u.test(i[0])&&/^\s*\^+\s*$/u.test(i[2])?i[0]:e,s=typeof t=="string"&&t?t+": ":"";return s&&o.startsWith(s)?o.slice(s.length):o}r(h,"diagnosticHeadline");export{y as appendDiagnosticPresentation,h as diagnosticHeadline,f as diagnosticPresentation,x as diagnosticSummary,displayEasyDiagnostic as easyDiagnostic,b as loadEasyDiagnostics};
/* 한국어 안내가 글을 읽고 찾은 칸과 고칠 글을 영어·일본어로 옮긴다. 모르는 꼴이면 null이라 위의 표로 간다(982) */
function placeAdvice(message,hint){
 if(!u||!/꺼낸 값의 씨를|유일한 수 서명|두 값으로 어떤 셈을|owner가 필요합니다/u.test(message))return null;
 const all=typeof hint==="string"?hint:hint?.all??hint?.source;if(typeof all!=="string")return null;
 let words=null;try{words=u({code:"E_TYPE_MISMATCH",message},typeof hint==="string"?{sourceText:hint}:{sourceText:all,file:hint.source,span:hint.span})}catch{return null}
 if(!words)return null;
 const place=/‘(.+?)’/u.exec(words.what)?.[1],fix=[...words.how.matchAll(/‘(.+?)’/gu)].map(x=>x[1]),last=/0번부터 (\d+)번까지/u.exec(words.how)?.[1];
 if(!place)return null;
 if(/알림에 실려 온 값입니다/u.test(words.what)&&fix[0])return ["`"+place+"` is a value carried by the signal. Write the name of the received signal before it, as in `"+fix[0]+"`.","`"+place+"` は知らせに載ってきた値です。`"+fix[0]+"` のように、受け取った知らせの名前を前に付けてください。"];
 if(/^이름을 찾지 못했습니다/u.test(words.what))return ["Name not found: `"+place+"`. Check the spelling, and that you made this name.","名前が見つかりません: `"+place+"`。つづりと、この名前を作ったかを確かめてください。"];
 if(/^한 대괄호에/u.test(words.what)&&fix[0])return ["Two places are written in one pair of square brackets. For a list inside a list, use one pair for each, as in `"+fix[0]+"`.","一つの角かっこに番号が二つあります。列の中の列なら、`"+fix[0]+"` のように番号ごとに角かっこを分けてください。"];
 if(/칸은 없습니다\.$/u.test(words.what))return last===undefined?["There is no place `"+place+"`. The list has only one place, [0].","`"+place+"` という場所はありません。この列にあるのは [0] だけです。"]:["There is no place `"+place+"`. The first place is [0] and the last is ["+last+"].","`"+place+"` という場所はありません。最初は [0]、最後は ["+last+"] です。"];
 if(/꺼낸 값은 글이라/u.test(words.what)&&fix.length===2)return ["`"+place+"` is text, so it cannot be used in a calculation. Change it to a number first: `"+fix[0]+"`, or for a decimal `"+fix[1]+"`.","`"+place+"` は文字列なので計算できません。先に数へ変えてください: `"+fix[0]+"`。小数なら `"+fix[1]+"`。"];
 if(/은 차림이라 수 하나를/u.test(words.what)&&fix[0])return ["`"+place+"` is itself a list, so one number cannot be put there. Choose a place inside it, as in `"+fix[0]+"`","`"+place+"` はそれ自体が列なので、数一つは入れられません。中の場所まで選んでください。例: `"+fix[0]+"`"];
 if(/의 씨를 알 수 없어/u.test(words.what)&&fix.length===4)return ["The kind of `"+place+"` is not known, so it cannot be used in a calculation. If it is a number, write the kind on the name, as in `"+fix[0]+"`, or `"+fix[1]+"` with a unit. If it is text, change it to a number first: `"+fix[2]+"`, or for a decimal `"+fix[3]+"`.","`"+place+"` の種類が分からないので計算できません。数なら、入れる名前に `"+fix[0]+"`、単位があれば `"+fix[1]+"` のように種類を書いてください。文字列なら、先に数へ変えてください: `"+fix[2]+"`。小数なら `"+fix[3]+"`。"];
 return null;
}
// 첫 줄을 빠뜨린 일본어 글: 원문의 첫 줄이 없고, 멈춘 줄에 일본어 문법 말이 있을 때만(966)
function missingHeader(first,message,hint){
 const placed=placeAdvice(String(message??""),hint);if(placed)return placed;
 const source=typeof hint==="string"?hint:hint?.source;
 if(typeof source!=="string"||!source||source.startsWith("#!日本語")||!/^(?:파싱 실패: )?문장 종결/u.test(first))return null;
 const line=String(message??"").split("\n")[1]?.replace(/"(?:\\.|[^"\\])*"|\/\/.*$/gu," ")??"";
 return /\)\s*(?:なら|でなければ|について|ごとに|の間)|(?:^|[\s)])表示\s*\./u.test(line)?["The first line of this Japanese source is missing. Write `#!日本語` on the very first line.","日本語のソースの一行目が抜けています。いちばん上の行に `#!日本語` と書いてください。"]:null;
}
/* 영어·일본어 화면에 한국어로 남던 거부 안내(697). 위의 표에서 못 찾은 것만 여기까지 온다 */
{const P="^(?:파싱 실패: )?(?:E_[A-Z0-9_]+: )?",a=(s,c)=>m.push([new RegExp(s.replace("^^",P),"u"),c]);
a("^^단위 뒤 연산자는 양쪽을 띄우세요[.].*?`([^`]+)`, 단위면 `([^`]+)`",(x,y)=>["Put spaces on both sides of the operator: `"+x+"`. For the unit, write `"+y+"`.","演算子の両側を空けて `"+x+"` と書きます。単位なら `"+y+"` と書きます。"]);
a("^^단위 뒤 연산자는 양쪽을 띄우세요[.].*?`([^`]+)`",x=>["Put spaces on both sides of the operator: `"+x+"`.","演算子の両側を空けて `"+x+"` と書きます。"]);
a("단위가 있는 값은 아직 거듭제곱할 수 없습니다[.].*?`([^`]+)`",x=>["Powers of values with units are not yet supported. To square the value, write `"+x+"`.","単位のある値はまだ累乗できません。二乗は `"+x+"` と書きます。"]);
a("단위가 있는 값은 아직 거듭제곱할 수 없습니다",()=>["Powers of values with units are not yet supported. Multiply the same value repeatedly.","単位のある値はまだ累乗できません。同じ値を繰り返し掛けてください。"]);
a("^^하나의 알림에는 보낸 이 하나를",()=>["Put one sender before the message, for example `(문)의 (() 켜라) ~> 등.`","通知の送り手を一つ書いてください。例：`(문)의 (() 켜라) ~> 등.`"]);
a("^^(?:씨앗 종류|타입)",()=>["After a name, `:` must be followed by a kind. To put a value in a name, write `:=`, as in `x := 3.`","名前のあとの `:` には種類を書きます。名前に値を入れるときは `x := 3.` のように `:=` と書いてください。"]);
a("^^보일 값을 `([^`]+)` 앞에 적으세요\\. 예: `(.+?)`",(n,e)=>["Write the value to show before `"+n+"`, as in `"+e+"`","見せる値は `"+n+"` の前に書いてください。例: `"+e+"`"]);
a("^^무엇을 보일지 없습니다\\. 보일 값을 앞에 적으세요\\. 예: `(.+?)`",e=>["There is nothing to show. Write the value first, as in `"+e+"`","見せる値がありません。値を前に書いてください。例: `"+e+"`"]);
a("^^넣을 값을 앞에, 셈씨 이름을 뒤에 적으세요\\. 예: `\\(\\((.+)\\) 차림\\)`",v=>["A list is made with square brackets, as in `차림["+v+"]`.","列は角かっこで作ります。例: `차림["+v+"]`（日本語のソースでは `列["+v+"]`）"]);
a("^^넣을 값을 앞에, 셈씨 이름을 뒤에 적으세요\\. 예: `(.+?)`",e=>{const pick=e.includes("절댓값");return ["Write the value first and the name of the calculation after it, as in `"+e+"`"+(pick?" To pick one item of a list, use square brackets, as in `점수들[1]`.":""),"入れる値を前に、計算の名前を後ろに書いてください。例: `"+e+"`"+(pick?" 列の値を一つ選ぶときは `점수들[1]` のように角かっこを使います。":"")]});
a("^^Gate0: 이름\\(인자\\) 호출은",()=>["Write the value first and the name after it: `(value) name`, not `name(value)`.","`名前(値)` ではなく、`(値) 名前` のように値を前に書いてください。"]);
a("^^`->`의 대상은",()=>["`->` puts the value on its left into the name on its right, so only a name can be on the right. To change `x`, write `x <- x - 2.` or `(x - 2) -> x.`","`->` は左の値を右の名前に入れる記号なので、右には名前だけを書きます。`x` を変えるときは `x <- x - 2.` か `(x - 2) -> x.` と書いてください。"]);
a("^^이 중괄호를 닫는 `\\}`가",()=>["The } that closes this curly bracket seems to be missing.","この波かっこを閉じる } が抜けていないか確かめてください。"]);
a("^^\\{(?: \\(\\d|$)",()=>["An opening curly bracket { is needed here. Put what to do inside { and }. To add a condition to `아니면`, write `아니면 (조건)이면 { … }`.","ここには開き波かっこ { が必要です。することは { と } で囲みます。`아니면` に条件を付けるときは `아니면 (조건)이면 { … }`（日本語のソースでは `そうでなければ (条件)なら { … }`）と書いてください。"]);
a("^^명시 꼴바꿈은 `\\}`로",()=>["The word before { is not the name of a block, or its } is missing. Check the spelling. The block that prepares names is `채비 { … }.`","{ の前の言葉がまとまりの名前ではないか、閉じる } がありません。つづりを確かめてください。名前を用意するまとまりは `채비 { … }.` です。"]);
a("^^\\.(?: \\(\\d|$)",()=>["A period (.) is needed here. Check for a missing period, or for a name or kind split by a space.","ここには「.」が必要です。「.」が抜けていないか、名前や種類の途中に空白が入っていないか確かめてください。"]);
a("^^크거나 같은지 볼 때는 `>=`",()=>["For \"greater than or equal to\", write `>=`. The > comes first.","「以上」は `>=` と書きます。> を先に書いてください。"]);
a("^^알 수 없는 문자: `(.+?)`(?:을|를) `(.+?)`로",(x,y)=>["`"+x+"` cannot be used here. Change it to `"+y+"`.","`"+x+"` は使えません。`"+y+"` に直してください。"]);
a("^^알 수 없는 문자",()=>["This character cannot be used here. Text goes in double quotes (\"), and the comparison signs are `>=` and `<=`.","この文字はここでは使えません。文字列は半角の二重引用符 (\") で囲み、大小の記号は `>=`、`<=` と書いてください。"]);
a("^^E_J1_UNREGISTERED_SURFACE(?: \\(\\d|$)|^E_J1_UNREGISTERED_SURFACE$",()=>["This sign or word cannot be used here. Write ≥ as `>=`, × as `*`, and put text in plain double quotes (\").","この記号か言葉はここでは使えません。≥ は `>=`、× は `*` と書き、文字列は半角の二重引用符 (\") で囲んでください。"]);
a("^^값을 고르는 식에는 `아니면`과",()=>["Choosing a value needs `아니면` and a value for the other case: `((조건)이면 값1 아니면 값2)`. To choose what to do, use curly brackets: `(조건)이면 { … }.`","値を選ぶ式には `아니면` と、そのときの値が必要です: `((조건)이면 값1 아니면 값2)`。することを分けるときは `(조건)이면 { … }.` のように波かっこを使ってください。"]);
a("^^값을 고르는 식은 전체를 괄호로",()=>["Put round brackets around the whole choice: `((조건)이면 값1 아니면 값2)`.","値を選ぶ式は全体を丸かっこで囲んでください: `((조건)이면 값1 아니면 값2)`"]);
a("^^(?:차림 원소|축 선택)",()=>["A value is missing inside the square brackets [ ]. Check for an extra comma.","角かっこ [ ] の中に値が足りません。余分なコンマがないか確かめてください。"]);
a("^^'\\+='/'-='는",()=>["`+=` and `-=` are not used. Write `x +<- 2.` to add and `x -<- 2.` to subtract.","`+=` と `-=` は使えません。足すときは `x +<- 2.`、引くときは `x -<- 2.` と書いてください。"]);
a("^^조건 뒤에 `이면`이 필요한지 확인하세요\\. 예: `(.+?)`",e=>["Check whether `이면` is missing after the condition, as in `"+e+"` To repeat at every step, write `(매마디)마다 { … }.`","条件のあとに `이면` が抜けていないか確かめてください。例: `"+e+"` ステップごとにくり返すときは `(매마디)마다 { … }.` と書いてください。"]);
a("^^조건이 비었습니다",()=>["The condition is empty. Write something that is true or false, as in `(x > 50)`.","条件が空です。`(x > 50)` のように、真か偽になる式を書いてください。"]);
a("^^`\\((.+?) = (.+?)\\)`(?:은|는) `.+?`이라는 이름표에",(x,y)=>["`=` does not compare. To ask whether they are equal, write `("+x+" == "+y+")`.","`=` では比べられません。等しいかどうかは `("+x+" == "+y+")` と書いてください。"]);
a("^^글은 크기 비교에",()=>["Text cannot be compared as larger or smaller. Use numbers on both sides.","文字列の大小は比べられません。両側に数を書いてください。"]);
a("수 결과씨에는 독립적으로 해소된 원문 입력 owner가[\\s\\S]*?(?:원문=\"([^\"\\\\]+)\"\\))?$",s=>["The kind of a number used here is not settled, so this cannot be calculated"+(s?": `"+s+"`":"")+". Decimals and whole numbers may be mixed in a list. Where the answer is first put in a name, add `나눔수로`, as in `x := (…) 나눔수로.`","ここで使う数の種類が決まらないため、計算できません"+(s?": `"+s+"`":"")+"。小数と整数が一つの並びに混ざっているかもしれません。答えを初めて名前に入れるところで、`x := (…) 나눔수로.` のように `나눔수로` を付けてください。"]);
a("나눗셈의 답은 나누어떨어져도 나눔수입니다\\. [^`]*`([^`]+)`",e=>["The answer of a division is a fraction (나눔수), even when it comes out whole. To use it as an integer (바른수), add `바른수로`, as in `"+e+"`.","割り算の答えは、割り切れても分数（나눔수）です。整数（바른수）として使うには `"+e+"` のように `바른수로` を付けてください。"]);
a("나눔수 차림에는 바른수를 그대로",()=>["This list holds fractions (나눔수), so an integer (바른수) cannot go in as it is. Write it with a decimal point, as in `4.0`.","この並びには分数（나눔수）が入るので、整数（바른수）はそのままでは入りません。`4.0` のように小数で書いてください。"]);
// The engine can wrap an exact reason in a type diagnostic.
const typeReason = "^^(?:이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: )?";
const sceneReason = "^^(?:E_SCENE_UNIT: )?";
a(sceneReason + "축에 단위가 있으면 모든 자리에도 단위를 붙이세요", () => [
  "If the axes have units, give every position a unit too.",
  "軸に単位がある場合は、すべての位置にも単位を付けてください。"
]);
a(sceneReason + "자리에 단위가 있으면 가로범위와 세로범위에도 단위를 붙이세요", () => [
  "If positions have units, give both the horizontal and vertical ranges units too.",
  "位置に単位がある場合は、横と縦の範囲にも単位を付けてください。"
]);
a(sceneReason + "축과 자리에는 모두 단위를 붙이세요[.] 예: 3@m", () => [
  "Give all axes and positions units. For example: `3@m`.",
  "軸と位置のすべてに単位を付けてください。例: 3@m"
]);
a(sceneReason + "반지름의 단위[(]([^)]+)[)]와 중심의 단위[(]([^)]+)[)]가 다릅니다", (radius, center) => [
  "The radius unit " + radius + " does not match the center unit " + center + ". Use units of the same dimension.",
  "半径の単位 " + radius + " と中心の単位 " + center + " が合いません。同じ種類の単位を使ってください。"
]);
a(typeReason + "도와 라디안은 바로 더하거나 뺄 수 없습니다", () => [
  "You cannot add or subtract degrees and radians directly. Use degrees for both values.",
  "度とラジアンはそのまま足したり引いたりできません。度どうしで計算してください。"
]);
a(typeReason + "도 단위의 값에는 아직 수를 곱할 수 없습니다", () => [
  "This version cannot multiply an angle in degrees by a number. Calculate the number first, then attach `@도`.",
  "この版では度で表す角度に数を掛けられません。先に数を計算し、`@도` を付けてください。"
]);
a(typeReason + "도 단위가 있는 값은 아직 나눌 수 없습니다", () => [
  "This version cannot divide values in degrees. Calculate the number first, then attach `@도`.",
  "この版では度で表す値を割れません。先に数を計算し、`@도` を付けてください。"
]);
a(typeReason + "이 시험판에서는 도 단위가 있는 값의 크기를 견줄 수 없습니다", () => [
  "This version cannot compare the order of angles in degrees.",
  "この版では度で表す角度の大小を比較できません。"
]);
a(typeReason + "도 단위의 값은 도 단위의 값끼리만 더하거나 뺄 수 있습니다", () => [
  "When adding or subtracting angles in degrees, use degrees for both values.",
  "度で表す角度の足し算や引き算では、両方の値を度で書いてください。"
]);
a("^^90도와 270도의 탄젠트는 정의되지 않습니다", () => [
  "The tangent is undefined at 90 and 270 degrees.",
  "90度と270度のタンジェントは定義されていません。"
]);
a("^^(?:NAME-LINT-01: )?이 시험판에서는 도를 씨 이름으로 쓸 수 없습니다", () => [
  "This version does not accept `도` as a type name. Write an angle with a unit, as in `30@도`.",
  "この版では `도` を型名に使えません。角度には `30@도` のように単位を付けてください。"
]);
a("^^도 단위의 값은 바로 셈수로 바꿀 수 없습니다", () => [
  "Convert the angle from degrees to radians before using `셈수로`.",
  "角度を度からラジアンに変換してから `셈수로` を使ってください。"
]);
a("^^식으로 남은 값입니다[.].*?어림값이 필요하면 `([^`]+)`", example => [
  "The result remains a formula. For an approximation, use radians, as in `" + example + "`.",
  "結果は式のままです。近似値を求めるときは `" + example + "` のようにラジアンで計算してください。"
]);
a("^^이 시험판에서는 도 단위가 든 차림의 합계를 구할 수 없습니다", () => [
  "This version cannot sum a list of angles in degrees. Use `+` to add angles in degrees.",
  "この版では度で表す角度の列を合計できません。度どうしの足し算には `+` を使ってください。"
]);
a("^^섭씨나 화씨로 적은 온도끼리는 더할 수 없습니다", () => [
  "You cannot add temperatures in Celsius or Fahrenheit. To find their average, use the mean.",
  "摂氏や華氏の温度どうしは足せません。平均を求めるには、温度の平均を使ってください。"
]);
a(typeReason + "단위량의 지수는 차원을 미리 정할 수 있는 0 이상의 바른수 상수식이어야 합니다", () => [
  "For a value with a unit, use a constant expression that gives a whole number of zero or more as the exponent. The unit must be known in advance.",
  "単位のある値の指数には、0以上の整数になる定数式を使ってください。単位をあらかじめ決められる必要があります。"
]);
a(typeReason + "단위 차원 지수 범위를 넘었습니다", () => [
  "The exponent in the resulting unit is too large or too small. Use a smaller power.",
  "計算後の単位の指数が範囲を超えました。累乗の指数を小さくしてください。"
]);
a("^^묶음 이름 뒤에 칸 하나만 적고 <-로 바꾸세요", () => [
  "After the record name, specify one field and change it with `<-`.",
  "レコード名の後に欄を一つだけ指定し、`<-` で値を変えてください。"
]);
a("^^빈 차림에는 (최솟값|최댓값)이 없습니다", name => [
  "An empty list has no " + (name === "최솟값" ? "minimum" : "maximum") + ". Add at least one number.",
  "空の列には" + (name === "최솟값" ? "最小値" : "最大値") + "がありません。数を1つ以上入れてください。"
]);
a(typeReason + "벡터의 각 칸은 단위 없는 수여야 합니다", () => [
  "Each vector component must be a number without a unit. If the values have units, calculate each component separately, keeping its unit.",
  "ベクトルの各成分には単位のない数を使ってください。単位のある値は、単位を保って成分ごとに計算してください。"
]);
a(typeReason + "배율은 단위 없는 수여야 합니다", () => [
  "The scale factor must be a number without a unit. To multiply speed by time, calculate the unit of each component separately.",
  "倍率には単位のない数を使ってください。速さと時間を掛けるときは、成分ごとに単位を計算してください。"
]);
a(typeReason + "벡터의 각 칸은 같은 수의 씨로 맞추세요", () => [
  "Use the same kind of number for every vector component.",
  "ベクトルのすべての成分で、数の種類をそろえてください。"
]);
a(typeReason + "벡터끼리는 [*]로 곱할 수 없습니다", () => [
  "You cannot multiply two vectors with `*`. For a dot product, call a named function such as `선형.내적2`.",
  "ベクトルどうしを `*` で掛けることはできません。内積には `선형.내적2` などの関数を使ってください。"
]);
a("^^마무리에는 값 정리와 보여주기만 적으세요", () => [
  "In the closing block, only tidy up values and show results. Do not send a new message, schedule a task, or request another ending.",
  "終了処理では値の整理と表示だけを行ってください。新しい通知や予約、再度の終了要求はできません。"
]);
a("^^(?:이 시험판에서는 동기 알림|synchronized hand-off runtime is not implemented)", () => [
  "This version cannot run synchronous messages (`<~~`, `~~>`).",
  "この版では同期通知（`<~~`、`~~>`）を実行できません。"
]);
a("^^(?:하나의 수 결속에 서로 다른 씨가|같은 자리에 서로 다른 수의 씨가 필요합니다)",()=>["Two different kinds of number meet here. If an approximate answer is fine, add `셈수로`, as in `(x) 셈수로`. If it must be exact, use the same kind on both sides, or add `나눔수로`. A name must hold the same kind from its first value.","種類の違う数が一緒に使われています。およその値でよければ `(x) 셈수로` のように `셈수로` を付けてください。正確な値が必要なら、両方を同じ種類にするか `나눔수로` を付けてください。名前には初めから同じ種類の数を入れます。"]);
a("두 값의 씨를 함께 쓸 수 없습니다",()=>["These two values cannot be used together. Check that both are numbers and that their units match.","この二つの値は一緒に使えません。どちらも数か、単位が合っているか確かめてください。"]);
a("^^`채비`의 이름 도입에는",()=>["In `채비`, make a name with `:=`, as in `x := 3.` Use `<-` later, to change it.","`채비` の中では `x := 3.` のように `:=` で名前を作ります。`<-` はあとで値を変えるときに使ってください。"]);
a("^^고름씨 갈래 조건에는 `([^`]+)`만",t=>["Only `"+t+"` can follow a branch here.","ここの分かれ道の条件には `"+t+"` だけが使えます。"]);
a("^^\\(N마디\\) 훅 접미는",()=>["After the number of steps, only `마다` can be written (`ごと` in Japanese source): `(2마디)마다 { … }.`","ステップの数のあとには `마다`（日本語のソースでは `ごと`）だけが使えます: `(2ステップ)ごと { … }.`"]);
a("^^일본어 글판 원문 첫 줄에",()=>["Write `#!日本語` on the first line of a Japanese source.","日本語のソースは、一行目に `#!日本語` と書いてください。"]);
a("^^접미 순서는 값@단위",()=>["The marks after a value go in this order: `@unit`, `:pin`, `~particle`. Put `:pin` before `~particle`.","値のあとに付ける印は `@単位`、`:ピン`、`~助詞` の順に書きます。`:ピン` は `~助詞` より前に置いてください。"]);
a("^^이름과 받는자리 경계가 둘 이상",()=>["It is not clear where the name ends and the particle begins. Mark the place with `~`.","名前と助詞の切れ目が一つに決まりません。切れ目に `~` を入れてください。"]);
const R="^^`값 돌려줘\\.`은 이제 쓰지 않습니다\\. ";
a(R+"여기에는 답을 담을 자리가 없습니다\\. [\\s\\S]*?예: `(.+?)`",e=>["`값 돌려줘.` is no longer used, and there is no place for an answer here. Move this work into a `셈씨` and store the answer there, as in `"+e+"`","`값 돌려줘.` は使えなくなりました。ここには答えを入れる場所がありません。この仕事を `셈씨` に分け、その中で答えを入れてください。例: `"+e+"`"]);
a(R+"답을 담고 바로 끝내도록 `(.+?)`으로",e=>["`값 돌려줘.` is no longer used. Store the answer and stop: `"+e+"` If it is the last sentence, `마침.` is not needed.","`값 돌려줘.` は使えなくなりました。答えを入れて終わるように `"+e+"` と書いてください。最後の文なら `마침.` は要りません。"]);
a(R+"이 움직씨는 답을 내지 않으니[\\s\\S]*?예: `(.+?)`\\) `(.+?)`으로",(x,y)=>["`값 돌려줘.` is no longer used. This `움직씨` gives no answer, so write only `마침.` to stop here. To give an answer, write its kind in the heading, as in `"+x+"`, and then `"+y+"`","`값 돌려줘.` は使えなくなりました。この `움직씨` は答えを出さないので、ここで終えるには `마침.` だけを書いてください。答えを出すには、見出しに `"+x+"` のように答えの種類を書き、`"+y+"` と書いてください。"]);
a(R+"머리에 결과 씨를 적고\\(예: `(.+?)`\\) `(.+?)`으로",(x,y)=>["`값 돌려줘.` is no longer used. Write the kind of the answer in the heading, as in `"+x+"`, and then `"+y+"`","`값 돌려줘.` は使えなくなりました。見出しに `"+x+"` のように答えの種類を書き、`"+y+"` と書いてください。"]);
/* 교재에서 본 안내(966). */
a("^^全角の「(.+?)」を半角の「(.+?)」に",(x,y)=>["`"+x+"` is a full-width character. Change it to `"+y+"`.","全角の「"+x+"」を半角の「"+y+"」に直してください。"]);
a("^^공개하지 않은 이름입니다: (분포|선형|상수|적분|진자|시간)\\.([^\\s.]+)",(x,y)=>["`"+x+"` has no name `"+y+"`. Check the spelling.","`"+x+"` に `"+y+"` という名前はありません。つづりを確かめてください。"]);
a("^^공개하지 않은 이름입니다: ([^\\s.]+)\\.([^\\s.]+)",(x,y)=>["The module `"+x+"` does not make the name `"+y+"` public. Check the spelling. If it is right, add the name to `드러냄` in the first file of that module.","モジュール `"+x+"` は名前 `"+y+"` を公開していません。つづりを確かめてください。合っていれば、そのモジュールの最初のファイルの `드러냄` に名前を書いてください。"]);
a("^^다축 선택 대상은 텐서여야",()=>["Two places are written in one pair of square brackets. For a list inside a list, use one pair for each: `x[1][0]`.","一つの角かっこに番号が二つあります。列の中の列なら、`x[1][0]` のように番号ごとに角かっこを分けてください。"]);
a("^^선택 범위는 반열림 범위여야",()=>["`..=` cannot be used to pick items from a list. Use `..<`. The number after it is not included, as in `x[1..<3]`.","列の要素を選ぶときは `..=` を使えません。`..<` を使ってください。後ろの数は含まれません。例: `x[1..<3]`"]);
a("^^정수 정수 문자열 형식이",()=>["This text cannot be turned into an integer (바른수). It may hold digits only: leave out commas and units. For a decimal, write `((\"1.5\") 숫자로) 나눔수로`.","この文字列は整数（바른수）に変えられません。数字だけにして、コンマや単位は消してください。小数なら `((\"1.5\") 숫자로) 나눔수로` と書きます。"]);
a("^^정수 정수 문자열이 비었습니다",()=>["Empty text cannot be turned into an integer (바른수).","空の文字列は整数（바른수）に変えられません。"]);
a("^^나눔수는 인자 2개",()=>["`나눔수` takes two values, as in `(1, 2) 나눔수`. To change one number, write `(value) 나눔수로`.","`나눔수` は `(1, 2) 나눔수` のように値を二つ受け取ります。数一つを変えるときは `(値) 나눔수로` と書いてください。"]);
a("^^길잡이말\\(#|^(?:파싱 실패: )?E_FRONTDOOR_LEGACY_HEADER_FORBIDDEN",()=>["Lines that start with `#` are not used. `#!日本語` may appear only once, on the very first line. Write notes after `//`.","`#` で始まる行は使えません。`#!日本語` はいちばん上の行に一度だけ書きます。メモは `//` のあとに書いてください。"]);
a("^^이 공통 원문 경로는 등록된",()=>["The language named on the first line cannot be used yet. For Japanese source write `#!日本語`; for Korean source delete the first line.","一行目に書いた言葉はまだ使えません。日本語のソースなら `#!日本語` と書き、韓国語のソースなら一行目を消してください。"]);
a("^^언어 머리표는 byte zero",()=>["`#!日本語` must be the very first thing in the source. Delete the spaces, empty lines, or text before it.","`#!日本語` はソースのいちばん最初に書きます。その前の空白や空の行、ほかの文字を消してください。"]);
/* 엔진이 이미 일본어로 적은 안내: 한국어 머리말과 부호만 뺀다 */
a("^^([^가-힣]*[ぁ-んァ-ヶ][\\s\\S]*?)(?: \\(\\d+:\\d+\\))?$",t=>[t,t]);}
/* 단위가 맞지 않는 셈의 영어·일본어 안내(697에 덧붙임) */
{const P="^(?:파싱 실패: )?(?:\\[?E_[A-Z0-9_]+\\]?:? )?",a=(s,c)=>m.push([new RegExp(P+s,"u"),c]),x=u=>/^(?:[A-Za-z]+|m\/s(?:\^2)?)$/u.test(u),e=u=>x(u)?"Put the unit on the number, as in `2@"+u+"`.":"Both need the same unit.",j=u=>x(u)?"`2@"+u+"` のように数に単位を付けてください。":"両方を同じ単位にしてください。";
a("단위 차원이 다릅니다: 1 vs (\\S+)",u=>["A number with no unit and a value in `@"+u+"` cannot be added, subtracted, or compared. "+e(u),"単位のない数と `@"+u+"` の値は、足したり引いたり比べたりできません。"+j(u)]);
a("단위 차원이 다릅니다: (\\S+) vs 1(?!\\S)",u=>["A value in `@"+u+"` and a number with no unit cannot be added, subtracted, or compared. "+e(u),"`@"+u+"` の値と単位のない数は、足したり引いたり比べたりできません。"+j(u)]);
a("단위 차원이 다릅니다: (\\S+) vs (\\S+)",(u,v)=>["`@"+u+"` and `@"+v+"` measure different things, so they cannot be added, subtracted, or compared.","`@"+u+"` と `@"+v+"` は違うものを測る単位なので、足したり引いたり比べたりできません。"]);
a("핀=(.+?) 기대=\\S+ 실제=\\S+ .*?에는 (\\S+) 단위가 필요합니다\\. 입력한 (\\S+) 단위를",(n,u,v)=>[(n==="차림 원소"?"The values in this list need":"`"+n+"` needs")+" the unit `@"+u+"`, but this value has `@"+v+"`.",(n==="차림 원소"?"この並びの値":"`"+n+"`")+"には単位 `@"+u+"` が必要ですが、この値の単位は `@"+v+"` です。"]);
a("핀=(.+?) 기대=\\S+ 실제=\\S+ .*?의 단위가 빠졌습니다\\. 값 뒤에 @(\\S+?)[을를] 붙이세요",(n,u)=>[(n==="차림 원소"?"A value in this list":"The value for `"+n+"`")+" is missing its unit. "+(x(u)?e(u):"It needs `@"+u+"`."),(n==="차림 원소"?"この並びの値":"`"+n+"` に入れる値")+"に単位がありません。"+(x(u)?j(u):"`@"+u+"` の値を入れてください。")]);
a("단위 '([^']+)'(?:을|를) 알 수 없습니다",u=>["The unit `"+u+"` is not known. Check its spelling. For things without a unit, such as money or a count, leave out `@"+u+"`.","`"+u+"` という単位はありません。つづりを確かめてください。お金や個数のように単位のないものなら、`@"+u+"` を消してください。"]);}
/* 영어·일본어 화면에 한국어로 남던 거부 안내(982). 앞의 표에서 못 찾은 것만 여기까지 온다. 백틱 안의 또니랑 글은 엔진이 적은 그대로 둔다 */
{const P="^(?:파싱 실패: )?(?:\\[?E_[A-Z0-9_]+\\]?:? )?(?:E_[A-Z0-9_]+(?: \\[\\d+\\.\\.\\d+\\])?: )?(?:이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: )?(?:E_[A-Z0-9_]+: )?",Z="(?: \\(\\d+:\\d+\\))?$",a=(s,c)=>m.push([new RegExp(P+s,"u"),(...x)=>{const [e,j]=c(...x);return [e,j.replace(/） /gu,"）")]}]),
W={"바른수":["integer","整数"],"나눔수":["fraction","分数"],"정확수":["exact number","正確な数"],"셈수":["approximate number","近似の数"],"8셈수":["approximate number","近似の数"],"글":["text","文字列"],"수":["number","数"],"참거짓":["true/false","真偽"],"없음":["nothing","値なし"]},
k=(w,i)=>W[w]?(i?"`"+w+"`（"+W[w][1]+"）":"`"+w+"` ("+W[w][0]+")"):"`"+w+"`",F={"움직씨":["action","動作"],"셈씨":["function","関数"],"알림씨":["signal","知らせ"]};
/* 처음 적을 때 */
a("실행할 문장이 없습니다",()=>["There is nothing to run. Call something you defined, or write `보여주기`.","実行する文がありません。定義したものを呼び出すか、`보여주기` を書いてください。"]);
a("(움직씨|셈씨|알림씨)를 처음 정의할 때는 `:=`",w=>["Write `:=`, not `=`, when you first define this "+F[w][0]+" (`"+w+"`).",F[w][1]+"（`"+w+"`）を初めて定義するときは、`=` ではなく `:=` と書きます。"]);
a(":="+Z,()=>["`:=` is expected here. When you make something new, write `:=` after its name and kind.","ここには `:=` が必要です。新しく作るときは、名前と種類のあとに `:=` を書いてください。"]);
a(":"+Z,()=>["`:` is expected here.","ここには `:` が必要です。"]);
a("\\}"+Z,()=>["A closing curly bracket } is expected here. Check that every { has its }.","ここには閉じる波かっこ } が必要です。{ と } の数が合っているか確かめてください。"]);
a("선언 이름"+Z,()=>["A name is expected here. Write the name first, as in `점수 := 0.`","ここには名前が必要です。`점수 := 0.` のように、先に名前を書いてください。"]);
a("필드"+Z,()=>["The name of a part is expected here.","ここには中の項目の名前が必要です。"]);
a("@ 뒤 단위",()=>["Write the name of a unit after `@`, as in `3@m`.","`@` のあとには `3@m` のように単位の名前を書いてください。"]);
a("결과 타입이 있는 (?:셈씨|선언)",()=>["The end of this heading is not right. Write `셈씨` or `움직씨` last, and then what to do inside { }, as in `(ㄱ:바른수) 둘배:바른수:셈씨 := { … }.`","見出しの終わりが正しくありません。最後に `셈씨` か `움직씨` と書き、することを { } の中に書いてください。例: `(ㄱ:바른수) 둘배:바른수:셈씨 := { … }.`"]);
a("받는 자리는 `(.+?)`(?:으로|로) 적습니다",e=>["Write each input as `"+e+"`: its name, `:`, and its kind.","受け取る値は `"+e+"` のように、名前、`:`、種類の順に書きます。"]);
a("반드시 받을 값은 기본값이",()=>["Put the inputs that must be given before the inputs that have a default value.","必ず受け取る値は、初めの値が決まっている入力より前に書いてください。"]);
a("한 줄 셈씨는 이름부터 적으세요\\. 예: `(.+?)`",e=>["A one-line function starts with its name, as in `"+e+"`","一行で書く関数は名前から書きます。例: `"+e+"`"]);
a("조사를 둘 다 받으려면 빗금 대신 물결표를 쓰세요\\. 예: `(.+?)`",e=>["To accept both particles, use ~ instead of a slash, as in `"+e+"`","二つの助詞を両方受け取るには、斜線ではなく ~ を使います。例: `"+e+"`"]);
a("`([^`]+)`(?:은|는) 없는 이름입니다\\. `셈수`나 `8셈수`로",t=>["There is no kind called `"+t+"`. Write `셈수` or `8셈수`.","`"+t+"` という種類はありません。`셈수` か `8셈수` と書いてください。"]);
a("`_`만으로는 이름이",()=>["`_` alone cannot be a name. Choose a name with a meaning, such as `값`. A name may start with an underscore, as in `_값`.","`_` だけでは名前になりません。`값` のように意味の分かる名前にしてください。`_값` のように下線で始まる名前は使えます。"]);
a("`없음`은 값이라서",()=>["`없음` is a value, so it cannot be used as a name.","`없음` は値なので、名前には使えません。"]);
a("`없으면`은 값을 찾지 못했을 때",()=>["`없으면` is a word for when a value is not found, so it cannot be a name. Choose another name, as in `대신값 := 3.`","`없으면` は値が見つからないときに使う言葉なので、名前には使えません。`대신값 := 3.` のように別の名前にしてください。"]);
a("작거나 같은지 볼 때는 `<=`",()=>["For \"less than or equal to\", write `<=`. The < comes first.","「以下」は `<=` と書きます。< を先に書いてください。"]);
a("같은지 물을 때는 `=`가 아니라",()=>["To ask whether two values are equal, write `==`. Change this `=` to `==`.","等しいかどうかを調べるときは `==` と書きます。この `=` を `==` に変えてください。"]);
a("「(.+?)」は日本語の基本語として登録されていません。「(.+?)」を使ってください",(x,y)=>["In source that starts with `#!日本語`, write `"+y+"` instead of `"+x+"`.","日本語のソースでは「"+x+"」は使えません。「"+y+"」と書いてください。"]);
a("정의되지 않은 변수: \\S+ \\(.*`([^`]+)`(?:은|는) `([^`]+)`(?:으)?로 바뀌었습니다",(x,y)=>["`"+x+"` is no longer used. Write `"+y+"` instead.","`"+x+"` は使えなくなりました。`"+y+"` と書いてください。"]);
a("정의되지 않은 변수: (\\S+)",t=>["Name not found: `"+t+"`. Check the spelling, and that it is made before this line.","名前が見つかりません: `"+t+"`。つづりと、この行より前で作ってあるかを確かめてください。"]);
/* 채비와 때 */
a("채비 항목은 `(.+?)` 또는 `(.+?)` 형태",(x,y)=>["Inside `채비`, write each line as `"+x+"` or `"+y+"`","`채비` の中は、一つずつ `"+x+"` か `"+y+"` の形で書きます。"]);
a("`채비 \\{\\}`는 되풀이하거나",()=>["`채비 { … }` cannot be inside a loop or a block that runs at a set time. Put it outside everything else.","`채비 { … }` は、くり返しや、決まった時にする仕事の中には書けません。いちばん外側に書いてください。"]);
a("`붙박이마련:`는 더 이상",()=>["`붙박이마련:` is no longer used. Prepare names in `채비 { … }.`","`붙박이마련:` は使えなくなりました。名前は `채비 { … }.` で用意してください。"]);
a("설정에서 마디수 뒤에 쌍점",()=>["Put `=` after `마디수`, as in `마디수=3.`","`마디수` のあとに `=` を入れてください。例: `마디수=3.`"]);
a("(\\S.*?) 안에 `\\(매마디\\)마다`나 `이 될때` 같은 훅",t=>["A block such as `(매마디)마다` or `이 될때` is inside "+t+". Move it outside everything else, or directly into the starting action of the project.",t+" の中に `(매마디)마다` や `이 될때` があります。いちばん外側か、作品の最初の動作のすぐ中に移してください。"]);
a("`([^`]+)` 안에 `([^`]+)`(?:으)?로 시작하는 일이 있습니다",(x,y)=>["`"+y+"` is inside `"+x+"`. Work that runs at a set time goes outside everything else, or directly into the starting action of the project. "+(/이면$/u.test(x)?"Put the condition inside it instead: `"+y+" { (조건)이면 { … }. }.`":"Write the two side by side."),"`"+x+"` の中に `"+y+"` があります。決まった時にする仕事は、いちばん外側か、作品の最初の動作のすぐ中に書きます。"+(/이면$/u.test(x)?"条件はその中に入れてください: `"+y+" { (조건)이면 { … }. }.`":"二つを並べて書いてください。")]);
a("한 마디에 함께 참이 된 `이 될때` 둘이 같은 이름을 바꾸려고 합니다: `([^`]+)`\\. 부딪힌 것은 `([^`]+)`(?:과|와) `([^`]+)`",(n,x,y)=>["Two `이 될때` blocks became true in the same step and both tried to change `"+n+"`: `"+x+"` and `"+y+"`. Put the changes to `"+n+"` in a single `될때`.","同じステップで二つの `이 될때` が真になり、どちらも `"+n+"` を変えようとしました: `"+x+"` と `"+y+"`。`"+n+"` を変えるのは一つの `될때` にまとめてください。"]);
a("신호를 받아 하는 두 일이 같은 이름의 값을 바꾸려고 했습니다: ([^.\\s]+)",n=>["Two blocks that receive a signal tried to change the same name, `"+n+"`. Change it in only one of them.","知らせを受けてする二つの仕事が、同じ名前 `"+n+"` を変えようとしました。変えるのは一つだけにしてください。"]);
a("알림을 받고 다시 보내는 일이 너무 많아 멈췄습니다.*마지막은 `([^`]*)`에게 보낸 `([^`]*)`",(t,s)=>["Signals kept causing more signals, so the program stopped. The last one was `"+s+"`, sent to `"+t+"`. Everything done in this step was undone. Use `(조건)이면` to say when to stop sending, or send them over several steps.","知らせが次の知らせを呼び続けたので止まりました。最後は `"+t+"` に送った `"+s+"` です。このステップでしたことは元に戻りました。いつまで送るかを `(조건)이면` で決めるか、いくつかのステップに分けて送ってください。"]);
a("`([^`]*)`(?:이\\(가\\)|이|가) `([^`]*)`(?:을\\(를\\)|을|를) 받다가 물려서",(t,s)=>["`"+t+"` could not keep a promise while receiving `"+s+"`, so everything done in this step was undone. The sender had already finished. Catch this with `안되면` inside the action that receives the signal.","`"+t+"` が `"+s+"` を受け取る途中で約束を守れなかったので、このステップでしたことは元に戻りました。送った側の仕事はもう終わっています。受け取る動作の中で `안되면` を使って受け止めてください。"]);
a("이 알림씨에 반응하는 정의가 없습니다",()=>["Nothing receives this signal. Write what to do when it arrives, with `받으면`.","この知らせを受け取る相手がいません。受け取ったときにすることを `받으면` で書いてください。"]);
a("`\\(마무리\\)할때`를 조건이나 다른 묶음 밖으로 옮기세요[.] 작품의 시작 움직씨 바로 안",()=>[
  "Move `(마무리)할때` outside the condition or block. Put it directly inside the project's start procedure or at the top level.",
  "`(마무리)할때` を条件やブロックの外に移し、作品の開始手続きの直下かソースの最上位に書いてください。"
]);
a("작품이 끝날 때 할 일은 `\\(마무리\\)할때`",()=>[
  "Write `(마무리)할때` for the work to do when the project ends.",
  "作品の終わりにする仕事は `(마무리)할때` と書きます。"
]);
/* 조건과 되풀이 */
a("되풀이의 조건은 소괄호로 싸세요\\. 예: `(.+?)`",e=>["Put the condition of a loop in parentheses, as in `"+e+"`","くり返しの条件は丸かっこで囲みます。例: `"+e+"`"]);
a("되풀이는 `(.+?)`(?:으로|로) 적습니다",e=>["Write a loop as `"+e+"`","くり返しは `"+e+"` の形で書きます。"]);
a("조건에는 참거짓을 내는 식을 하나만",()=>["Write only one true-or-false expression as a condition. Join two with `그리고` (both) or `또는` (either).","条件には、真か偽になる式を一つだけ書きます。二つあるときは、`그리고`（両方）か `또는`（どちらか）でつないでください。"]);
a("조건은 참거짓이어야 합니다",()=>["A condition must be true or false. Compare something, as in `(수 > 3)`.","条件は真か偽になるものにします。`(수 > 3)` のように比べる式を書いてください。"]);
a("조건에서는 보여줄 수 없습니다",()=>["A condition only checks; it cannot show anything. Write `보여주기` outside the condition.","条件は確かめるだけなので、見せることはできません。`보여주기` は条件の外に書いてください。"]);
a("(다짐의 )?조건에서는 난수를 뽑을 수 없습니다",()=>["A condition cannot draw a random number. Put the number in a name first and use that name, as in `값 := (1, 6) 무작위정수. (값 > 3)이면 { … }.`","条件の中で乱数を引くことはできません。先に名前に入れて、その名前を条件に書いてください。例: `값 := (1, 6) 무작위정수. (값 > 3)이면 { … }.`"]);
a("멈추기는 되풀이 안에서만",()=>["`멈추기` can be used only inside a loop: directly inside `에 대해`, `인 동안` or `되풀이`.","`멈추기` は、くり返しの中だけで使えます。`에 대해`、`인 동안`、`되풀이` のすぐ中に書いてください。"]);
a("처음\\((.+?)\\)이 끝\\((.+?)\\)보다 큰데 간격을",(x,y)=>["The start ("+x+") is greater than the end ("+y+"), but no step is written. Without a step, the range goes up by 1. To go down, put a negative step in the middle, as in `5..(-1)..=3`. If a loop may run 0 times, leave out the end, as in `0..<개수`.","初め（"+x+"）が終わり（"+y+"）より大きいのに、間隔が書かれていません。間隔がなければ 1 ずつ増えます。減らすときは `5..(-1)..=3` のように、真ん中に負の間隔を書きます。0 回になることもあるくり返しは、`0..<개수` のように終わりを含めない形にしてください。"]);
a("범위(?:의)? 간격은 0(?:일|이 될) 수 없습니다",()=>["The step of a range cannot be 0.","範囲の間隔を 0 にすることはできません。"]);
a("`씩` 앞에는 음수를 적지 않습니다",()=>["Do not write a negative number before `씩`. Put a negative step in the middle, as in `6..(-2)..=0`.","`씩` の前に負の数は書けません。負の間隔は `6..(-2)..=0` のように真ん中に書いてください。"]);
/* 부르기 */
a("여기는 이름표를 받지 않습니다",()=>["Labels with `=` cannot be used here. To make a `묶음`, use `(id:3)` for one field or `(id=3, 값=4)` for two.","ここでは `=` の名札は使えません。`묶음` を作るときは、1項目なら `(id:3)`、2項目なら `(id=3, 값=4)` と書きます"]);
a("(?:위치형 값꾸러미에는 조사나|이름형 값꾸러미 필드는)",()=>["These values are written in mixed ways. Write them all in order, as in `(1, 2)`, or label them all, as in `(가로: 1, 세로: 2)`.","値の書き方が混ざっています。`(1, 2)` のように順に並べるか、`(가로: 1, 세로: 2)` のように全部に名前を付けてください。"]);
a("괄호 안 값 사이에 연산자",()=>["Something is missing between the values in the parentheses. Write a sign such as `+`, a comma, or a particle.","丸かっこの中の値と値の間に何かが抜けています。`+` などの記号、コンマ、助詞のどれかを入れてください。"]);
a("셈씨나 움직씨의 이름을 찾지 못했습니다: '([^']+)'",t=>["No function or action called `"+t+"` was found. Check the spelling.","`"+t+"` という関数や動作は見つかりません。つづりを確かめてください。"]);
a("필수 인자 '([^']+)' 누락",t=>["The value for `"+t+"` is missing. Look at the inputs in the definition and add it.","`"+t+"` に入れる値が抜けています。定義に書いた入力を見て、足してください。"]);
a("핀 '([^']+)'에 인자가 중복",t=>["`"+t+"` was given a value twice. Keep only one.","`"+t+"` に値が二度入っています。一つだけにしてください。"]);
a("핀 '([^']+)'(?:을|를) 찾을 수 없습니다",t=>["There is no input called `"+t+"`. Use the name written in the definition.","`"+t+"` という入力はありません。定義に書いた名前を使ってください。"]);
a("조사 '([^']+)'에 해당하는 핀이",t=>["No input matches the particle `"+t+"`. Check the particles in the definition.","助詞 `"+t+"` に合う入力がありません。定義に書いた助詞を確かめてください。"]);
a("`([^`]+)`에는 조사 `([^`]+)`(?:으)?로 받는 자리가 없습니다\\..*이름표로 적을 수도 있습니다: `(.+?)`"+Z,(f,p,e)=>["`"+f+"` has no input with the particle `"+p+"`. Check the particles in its definition, or use a label: `"+e+"`","`"+f+"` には助詞 `"+p+"` で受け取る入力がありません。定義の助詞を確かめるか、名札を使ってください: `"+e+"`"]);
a("`([^`]+)`에는 조사 `([^`]+)`의 받는자리가 정해져 있지 않습니다\\. `(.+?)`처럼",(f,p,e)=>["`"+f+"` does not take the particle `"+p+"`. Use the names of its inputs, as in `"+e+"`","`"+f+"` では助詞 `"+p+"` を使えません。入力の名前を使ってください。例: `"+e+"`"]);
a("`([^`]+)`(?:은|는) 조사로 부를 수 없습니다\\. 이름표로 적으세요: `(.+?)`"+Z,(f,e)=>["`"+f+"` cannot be called with particles. Use labels: `"+e+"`","`"+f+"` は助詞では呼び出せません。名札を使ってください: `"+e+"`"]);
a("`([^`]+)`(?:을\\(를\\)|을|를) 부를 때 이름표를 적은 자리\\(`([^`]+)`\\)",(f,e)=>["This call of `"+f+"` labels some values (`"+e+"`) and not others. Label them all, or write them all in order without labels.","`"+f+"` を呼び出すとき、名札のある値（`"+e+"`）とない値が混ざっています。全部に名札を付けるか、全部外して順に書いてください。"]);
a("`인`은 값을 모두 이름표로",()=>["`인` goes only with a call where every value has a label, as in `(받는자리=값)인 둘배`. Label them all, or leave out `인`.","`인` は、すべての値に名札を付けた呼び出しだけに付けます。例: `(받는자리=값)인 둘배`。全部に名札を付けるか、`인` を消してください。"]);
a("`([^`]+)` 이름은 묶음씨라 `인`을 붙이지 않습니다\\. `(.+?)` 꼴",(t,e)=>["`"+t+"` makes a set of values, so leave out `인`: `"+e+"`","`"+t+"` は値の組を作る名前なので、`인` は付けません: `"+e+"`"]);
a("안쪽 부르기를 괄호로 싸세요\\. 예: `(.+?)`"+Z,e=>["Put the inner call in parentheses, as in `"+e+"`","内側の呼び出しを丸かっこで囲んでください。例: `"+e+"`"]);
a("넘길 값을 괄호로 싸세요\\. 예: `(.+?)`"+Z,e=>["Put the value you pass in parentheses, as in `"+e+"`","渡す値を丸かっこで囲んでください。例: `"+e+"`"]);
a("'([^']+)' 대신 '([^']+)'(?:을|를) 쓰세요",(x,y)=>["Write `"+y+"` instead of `"+x+"`. If the particle does not fit, put the value in parentheses before the name, as in `(7) "+y+"`.","`"+x+"` ではなく `"+y+"` と書いてください。助詞が合わないときは、値を丸かっこに入れて名前の前に置きます。例: `(7) "+y+"`"]);
a("'([^']+)'(?:은|는) 등록된 호출 꼴이 아닙니다\\. '([^']+)'(?:을|를) 쓰세요",(x,y)=>["`"+x+"` is not a form that can be called. Write `"+y+"`.","`"+x+"` という形では呼び出せません。`"+y+"` と書いてください。"]);
a("'([^']+)'(?:은|는) 값 자리가 아닙니다\\. .*'([^']+)'처럼",(x,y)=>["`"+x+"` is not a value. To call work that takes no value, write `"+y+"`.","`"+x+"` は値ではありません。受け取る値のない仕事を呼び出すときは `"+y+"` と書いてください。"]);
a("(\\S+) 두 정의가 (?:같은|서로 다른) 종류의 값",t=>["The two definitions of `"+t+"` cannot be told apart when one is called. Give them different names.","`"+t+"` の二つの定義は、呼び出すときに区別できません。違う名前を付けてください。"]);
a("`-(\\S+)`에 바로 조사를 붙이면 빼기가[^`]*`(.+?)`, [^`]*`(.+?)`",(t,x,y)=>["With a particle right after `-"+t+"`, it is not clear what the minus sign covers. To pass the negative number, write `"+x+"`. To change the sign of the answer, write `"+y+"`.","`-"+t+"` のすぐあとに助詞を付けると、マイナスがどこまでか分かりません。負の数を渡すときは `"+x+"`、答えの符号を変えるときは `"+y+"` と書いてください。"]);
a("함수 자리에는 셈씨를 넘깁니다\\. 움직씨는 넘길 수 없습니다: (\\S+)",t=>["This place takes a function (`셈씨`). `"+t+"` is an action (`움직씨`), so it cannot be passed.","ここには関数（`셈씨`）を渡します。`"+t+"` は動作（`움직씨`）なので渡せません。"]);
a("`([^`]+도)`(?:은|는) 각도로 읽지 않습니다\\. `([^`]+)`에는 라디안",(d,f)=>["`"+d+"` is not read as an angle. `"+f+"` takes radians. For 30 degrees, write `((30 * 3.141592653589793 / 180) 셈수로) "+f+"`.","`"+d+"` は角度として読まれません。`"+f+"` にはラジアンを入れます。30 度なら `((30 * 3.141592653589793 / 180) 셈수로) "+f+"` と書いてください。"]);
/* 셈씨와 움직씨의 답 */
a("움직씨 `([^`]+)`: 답을 내지 않는 일이라",t=>["The action `"+t+"` gives no answer, so it cannot be used where a value is needed. Call it on a line of its own, then look at the changed name on the next line.","動作 `"+t+"` は答えを出さないので、値が必要な場所には書けません。呼び出しだけを一行に書き、変わった値は次の行でその名前を見てください。"]);
a("움직씨 `([^`]+)`(?:은|는) 답을 돌려주지 않습니다",t=>["The action `"+t+"` gives no answer. Do not put it in a name; just call it.","動作 `"+t+"` は答えを出しません。名前に入れずに、呼び出すだけにしてください。"]);
a("셈씨는 세계의 값을 바꿀 수 없습니다\\. 셈씨 `([^`]+)`",t=>["The function `"+t+"` tries to change a value outside it. A function (`셈씨`) only gives an answer. Remove that line, or change `셈씨` in the heading to `움직씨`.","関数 `"+t+"` が外の値を変えようとしています。関数（`셈씨`）は答えを出すだけです。その行を消すか、見出しの `셈씨` を `움직씨` に変えてください。"]);
a("셈씨 안에서는 보여주기를",()=>["A function (`셈씨`) cannot show anything, even through another call. Give the answer, and write `보여주기` where you call it.","関数（`셈씨`）の中では、ほかの呼び出しを通しても見せることはできません。答えを出して、呼び出したところで `보여주기` と書いてください。"]);
a("이 셈씨에서 바깥 실행값 '([^']+)'",t=>["A function (`셈씨`) cannot read `"+t+"` from outside. Make it inside the function, or receive it as an input.","関数（`셈씨`）は外の `"+t+"` を直接読めません。関数の中で作るか、入力として受け取ってください。"]);
a("이 경로는 '([^']+)' 결과 자리를 채우지 않고",t=>["`"+t+"` can end without an answer. Write `"+t+" <- …` in every branch, also for when a condition is false.","`"+t+"` は答えを入れないまま終わることがあります。条件が偽のときも含めて、どの場合にも `"+t+" <- …` を書いてください。"]);
a("'([^']+)' 결과 자리는 쓰기 전용",t=>["`"+t+"` is where the answer goes, so it cannot be read here. Use another name while you calculate, and put the answer in `"+t+"` at the end.","`"+t+"` は答えを入れる場所なので、ここでは読めません。途中の計算には別の名前を使い、最後に `"+t+"` へ入れてください。"]);
a("자기 결과 자리 이름을 지역 결속으로",()=>["The answer goes into the name of the function itself, so do not make that name again with `:=`. Write `<-`.","答えは関数と同じ名前に入れます。その名前を `:=` で作り直さずに、`<-` と書いてください。"]);
a("결과씨 없는 호출에는 결과 자리가 없습니다.*예: `(.+?)`"+Z,e=>["This call gives no answer. If it should, write the kind of the answer after its name, as in `"+e+"`","この呼び出しは答えを出しません。答えを出す関数なら、名前のあとに答えの種類を書いてください。例: `"+e+"`"]);
a("마침은 이름 있는 셈씨·움직씨",()=>["`마침.` can be used only inside a named function (`셈씨`) or action (`움직씨`). To skip the rest elsewhere, put it in `(조건)이면 { … }.`","`마침.` は、名前のある関数（`셈씨`）か動作（`움직씨`）の中だけで使えます。ほかの場所で残りを飛ばすときは、`(조건)이면 { … }.` で囲んでください。"]);
/* 약속과 물림 */
a("약속은 셈씨·움직씨·매마디의 맨 앞에만",()=>["A promise goes only at the very start of a `셈씨`, a `움직씨` or a `(매마디)마다`. For work at the start, for `될때` and for received signals, put the promise in an ordinary action and call it.","約束は、`셈씨`・`움직씨`・`(매마디)마다` のいちばん初めだけに書けます。始まりの仕事、`될때`、知らせを受ける仕事では、約束を入れたふつうの動作を呼び出してください。"]);
a("이제 `안되면 \\{ … \\}`",()=>["Write `안되면 { … }` now. Inside it you can read `까닭` directly.","今は `안되면 { … }` と書きます。その中では `까닭` をそのまま読めます。"]);
a("값을 유지하려면 `(.+?)`(?:으로|로) 적으세요",e=>["To keep the old value, write `"+e+"`","前の値をそのまま残すには `"+e+"` と書いてください。"]);
a("값을 넣는 문장 뒤에 `안되면 \\{ … \\}`을 붙일 수",()=>["`안되면 { … }` cannot follow a line that puts a value in a name. To keep the old value on failure, write `이름 <- 부름 안되면 그대로둠.` To see why it failed, write the call by itself: `부름 안되면 { 까닭 보여주기. }.`","値を名前に入れる文のあとに `안되면 { … }` は付けられません。だめなときに前の値を残すには `이름 <- 부름 안되면 그대로둠.` と書きます。理由を見るには、呼び出しだけを書いてください: `부름 안되면 { 까닭 보여주기. }.`"]);
a("안되면에는 맺음 씨의 값이나",()=>["`안되면` must follow a call of an action, or a value that says whether something worked (`맺음`).","`안되면` の前には、動作の呼び出しか、うまくいったかどうかを表す値（`맺음`）が必要です。"]);
a("같은 호출에는 꼭과 안되면을",()=>["`꼭` and `안되면` cannot be used in the same call. Choose one.","一つの呼び出しに `꼭` と `안되면` を両方使うことはできません。どちらかにしてください。"]);
a("부른 일이 안됨을 돌려주어",()=>["The work you called did not succeed, so the changes that had not been sent out yet were undone.","呼び出した仕事がうまくいかなかったので、まだ外に出していない変更を元に戻しました。"]);
a("물림: (?!(?:먼저|마치면|내내) \\()(.+?)"+Z,t=>["The work was undone and the program stopped because a promise was not kept: `"+t+"`. Check the values you gave it. To go on instead of stopping, write what to do then where you call it, as in `(값) 이름 안되면 { … }.`","約束が守られなかったので、仕事を元に戻して止まりました: `"+t+"`。入れた値を確かめてください。止めずに続けるには、呼び出すところに `(값) 이름 안되면 { … }.` のように、そのときすることを書きます。"]);
a("물림: ",()=>["A promise was not kept, so the work was undone and the program stopped. Check the values you gave it. To go on instead of stopping, write what to do then where you call it, as in `(값) 이름 안되면 { … }.`","約束が守られなかったので、仕事を元に戻して止まりました。入れた値が約束に合っているか確かめてください。止めずに続けるには、呼び出すところに `(값) 이름 안되면 { … }.` のように、そのときすることを書きます。"]);
a("물림의 갈래 앞에 고름씨 이름을 적으세요\\. 예: ([^\\s].*?)"+Z,e=>["Write the name of the choice type before the branch, as in `"+e+"`","枝の前に`고름씨` の名前を書いてください。例: `"+e+"`"]);
/* 고르기 */
a("`아니면`이 없으면 선언된 모든 갈래",()=>["Without `아니면`, every branch must appear exactly once. Add the missing ones, or add `아니면`.","`아니면` がないときは、すべての枝を一度ずつ書きます。足りない枝か `아니면` を足してください。"]);
a("(?:`\\$갈래` 앞에는 정확한 고름씨|고름씨 소유자)",()=>["Write the name of its `고름씨` before a branch that starts with `$`, as in `고름씨이름.$있음`.","`$` で始まる枝の前には、その `고름씨` の名前を書いてください。例: `고름씨이름.$있음`"]);
a("`([^`]+)` 갈래가 선언되지 않았습니다",t=>["There is no branch `"+t+"`. Check the branch names in its `고름씨`.","`"+t+"` という枝はありません。`고름씨` に書いた枝の名前を確かめてください。"]);
a("`([^`]+)`에서 `([^`]+)`(?:을|를) 받을 수 없습니다\\. 받을 수 있는 이름: (.+?)"+Z,(x,y,z)=>["The branch `"+x+"` has no `"+y+"`. Names you can use: `"+z+"`","枝 `"+x+"` に `"+y+"` はありません。使える名前: `"+z+"`"]);
a("Gate0: '\\$' 뒤에는",()=>["Write the name of a branch after `$`.","`$` のあとには枝の名前を書いてください。"]);
a("값을 고르는 식의 두 값은 씨가 같아야",()=>["Both values in a choice must be of the same kind.","値を選ぶ式では、二つの値を同じ種類にしてください。"]);
/* 차림·짝맞춤·묶음·글 */
a("빈 `차림\\[\\]`은 `(.+?)`처럼",e=>["An empty list needs the kind of its items, as in `"+e+"`","空の列には、中に入れる値の種類が必要です。例: `"+e+"`"]);
a("`묶음`만으로는 빈 차림의 원소 씨.*예: `(.+?)`"+Z,e=>["`묶음` alone does not say what an empty list will hold. Start with the first one, as in `"+e+"`","`묶음` だけでは、空の列に何を入れるか決まりません。初めの一つを入れて始めてください。例: `"+e+"`"]);
a("한 차림에 글과 수를 함께",()=>["One list cannot hold both text and numbers. Use a separate list for each.","一つの列に文字列と数を一緒に入れることはできません。別々の列に入れてください。"]);
a("수 차림에는 글을 추가할 수 없습니다",()=>["Text cannot be added to a list of numbers. Add a number, or keep the text separately.","数の列に文字列は足せません。数を入れるか、文字列は別にしてください。"]);
a("바른수 차림에 나눔수를 추가할 수",()=>["A fraction (`나눔수`) cannot be added to a list of integers (`바른수`). Make it a list of `나눔수`.","整数（`바른수`）の列に分数（`나눔수`）は足せません。`나눔수` の列にしてください。"]);
a("토막내기 범위가 차림을",()=>["This part goes past the ends of the list, or its start and end are the wrong way round.","切り取る範囲が列からはみ出しているか、初めと終わりが逆になっています。"]);
a("CHARIM_INDEX_OUT_OF_RANGE: .*?위치 (-?\\d+)",n=>["There is no place ["+n+"] in this list. The first place is [0].","この列に ["+n+"] 番目の場所はありません。最初の場所は [0] です。"]);
a("범위 교체로 차림 길이를",()=>["When you replace part of a list, the number of items must stay the same.","列の一部を入れかえるときは、値の数を変えられません。"]);
a("짝맞춤에 선택한 열쇠가 없습니다",()=>["This key is not in the `짝맞춤`. If it may be missing, use `((짝맞춤, 열쇠) 찾기)`.","この `짝맞춤` にそのキーはありません。ないかもしれないときは `((짝맞춤, 열쇠) 찾기)` を使ってください。"]);
a("짝맞춤에 `(.+?)` 열쇠가 없습니다",t=>["The key `"+t+"` is not in the `짝맞춤`.","`짝맞춤` にキー `"+t+"` はありません。"]);
a("짝맞춤에 같은 열쇠가 두 번 나왔습니다\\. 열쇠는 ‘(.+?)’",t=>["The key `"+t+"` appears twice in the `짝맞춤`. Write one value for each key.","`짝맞춤` にキー `"+t+"` が二度あります。一つのキーには値を一つだけ書いてください。"]);
a("묶음에 `([^`]+)` 필드가 없습니다",t=>["This `묶음` has nothing named `"+t+"`. Check the spelling.","この `묶음` に `"+t+"` という項目はありません。つづりを確かめてください。"]);
a("묶음 키 '([^']+)'(?:이|가) 중복",t=>["`"+t+"` appears twice in this `묶음`. Keep only one.","この `묶음` に `"+t+"` が二度あります。一つだけにしてください。"]);
a("`([^`]+)`의 모든 필드를 명시",t=>["Give a value to every part of `"+t+"`.","`"+t+"` の項目には、すべて値を入れてください。"]);
a("묶음이나 이름씨로 만든 값은 칸 하나만",()=>["You cannot change just one part of this value. Make a new value with every part written, and put it in the name again.","この値は、項目を一つだけ変えることはできません。すべての項目を書いて新しい値を作り、もう一度名前に入れてください。"]);
a("이름씨의 값을 만들 때는 '(.+?)'으로",e=>["To make this value, write `"+e+"`","この値を作るときは `"+e+"` と書いてください。"]);
a("모음은 이름에 먼저 담으세요",()=>["Put a `모음` in a name first, as in `수들 := 모음{3, 1}.` In a loop, use that name: `(값) 수들에 대해 { 값 보여주기. }.`","`모음` は先に名前に入れてください。例: `수들 := 모음{3, 1}.` くり返しではその名前を使います: `(값) 수들에 대해 { 값 보여주기. }.`"]);
a("길이는 차림/글에만",()=>["Only a list or text has a length (`길이`).","長さ（`길이`）を調べられるのは、列と文字列だけです。"]);
a("글바꾸기에서 (-?\\d+)번 글자가 없습니다",n=>["There is no character number "+n+". The first character is number 0. Use a number smaller than the length of the text.",n+" 番の文字はありません。最初の文字は 0 番です。文字列の長さより小さい番号を使ってください。"]);
a("글 위치가 글자 수 범위를",()=>["There is no character at this place. The first character is number 0.","この場所に文字はありません。最初の文字は 0 番です。"]);
a("채우기: 주입 키가 누락되었습니다: (\\S+)",t=>["No value was given for `"+t+"` in the text.","文字列の中の `"+t+"` に入れる値がありません。"]);
/* 수의 씨와 셈 */
a("정확수를 바른수나 나눔수로 쓰려면",()=>["An exact number (`정확수`) does not turn into an integer (`바른수`) or a fraction (`나눔수`) by itself. Write the change, as in `(값) 나눔수로`.","正確な数（`정확수`）は、自動では整数（`바른수`）や分数（`나눔수`）になりません。`(값) 나눔수로` のように変えてください。"]);
a("나눔수를 바른수로 암묵",()=>["A fraction (`나눔수`) does not turn into an integer (`바른수`) by itself. Use `내림`, `올림` or `반올림`, or make the name a `나눔수`.","分数（`나눔수`）は、自動では整数（`바른수`）になりません。`내림`・`올림`・`반올림` を使うか、名前の種類を `나눔수` にしてください。"]);
a("셈수를 담으려면",()=>["Declare the name as approximate from its first value. Example: 물:셈수 := (3) 셈수로.", "初めから近似数として定義してください。例: 물:셈수 := (3) 셈수로."]);
a("첫번째·마지막의 답은 없음일 수 있습니다",()=>["The first or last value may be absent. Check that the list is nonempty and select by index.", "先頭や末尾の値がない場合があります。空でないことを確認して番号で取り出してください。"]);
a("거르기에는 한 값만 받는 셈씨",()=>["Use a one-argument function for filtering. Compare with an outside value inside a loop.", "絞り込みには引数を一つ取る関数を使ってください。外側の値との比較は繰り返しの中で行ってください。"]);
a("셈수로 계산할 때는 함께 쓰는 수도",()=>["When calculating with an approximate number, convert the other number too. For example, `((5/3) 셈수로)`.","近似数の計算では、相手の数も近似数にしてください。例: (値) 셈수로"]);
a("이 식의 값을 쓰는 곳이 없습니다",()=>["The value of this expression is unused. Assign it to a name or write `보여주기` after the expression.","式の値が使われていません。名前に入れるか、式の後に「表示」を書いてください。"]);
a("(?:모형 풀기는 한 번의 명시 실행만|모형은 한 번만 풉니다)",()=>["Solve the model once. Run it with `--마디수 1`. Set the calculation interval and end time in the program.","モデルを解くのは1回だけです。--마디수 1 で実行してください。計算の間隔と終わりの時刻はプログラムの中に書きます。"]);
a("(최솟값|최댓값)에는 글 대신 수를 넣으세요",name=>["Use numbers, not text, to find the "+(name==="최솟값"?"minimum":"maximum")+".",""+(name==="최솟값"?"最小値":"最大値")+"を求めるには、文字列ではなく数を使ってください。"]);
a("(?:이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: )?도 단위의 삼각함수 값은 식으로 남을 수 있습니다",()=>["The trigonometric value may remain an exact expression. For an approximation, convert the angle from degrees to radians and use `셈수로`.","三角関数の値は式のまま残ることがあります。近似値が必要なときは、角度を度からラジアンに変換して `셈수로` を使ってください。"]);
a("이미 셈수로 바꾼 값입니다",()=>["This value is already approximate. Check the type of the name you are assigning it to.","すでに近似値に変換されています。代入先の型を確認してください。"]);
a("어림한 수로 쓰려면 수 뒤에 셈수로를",()=>["To use this as an approximate number, write `셈수로` after it, as in `(0.5 셈수로)`.","近似の数として使うには、数のあとに `셈수로` を付けます。例: `(0.5 셈수로)`"]);
a("(\\S+?)에는 셈수가 필요합니다\\. `(.+?)`처럼 쓰세요",(f,e)=>["`"+f+"` needs an approximate number (`셈수`). Write it as in `"+e+"`","`"+f+"` には近似の数（`셈수`）が必要です。例: `"+e+"`"]);
a("(\\S+?)(?:과|와) (\\S+?)(?:은|는) 자동 변환 없이 바로 비교할 수 없습니다",(x,y)=>[k(x,0)+" and "+k(y,0)+" cannot be compared directly. Make them the same kind, as in `(크기 < (1 셈수로))`.",k(x,1)+" と "+k(y,1)+" は、そのままでは比べられません。同じ種類にそろえてください。例: `(크기 < (1 셈수로))`"]);
a("(\\S+) 비교의 왼쪽은 Named\\(\"(.+?)\"\\), 오른쪽은 Named\\(\"(.+?)\"\\)",(o,x,y)=>["The left side of `"+o+"` is "+k(x,0)+" and the right side is "+k(y,0)+". Make them the same kind.","`"+o+"` の左は "+k(x,1)+"、右は "+k(y,1)+" です。同じ種類にそろえてください。"]);
a("8셈수와 다른 수의 씨를 함께",()=>["An approximate number and another kind of number cannot be used together. Write `셈수로` after the other one, as in `(1 셈수로)`.","近似の数と、ほかの種類の数は一緒に計算できません。もう一方に `셈수로` を付けてください。例: `(1 셈수로)`"]);
a("(?:서로 다른 정적 수/값 씨입니다|선택 결과의 원후보 씨가)",()=>["The values here are of different kinds. Make them the same kind.","ここにある値の種類が違います。同じ種類にそろえてください。"]);
a("두 값으로 어떤 셈을 할 수 있는지",()=>["The kinds of these two values are not known, so they cannot be calculated together. If a value came out of a table or another result, write `나눔수로` after it, as in `(행.가격 나눔수로) * 2`. When you make a name, you can write its kind, as in `수:바른수 := 0.`","二つの値の種類が分からないので、一緒に計算できません。表やほかの結果から取り出した値なら、`(행.가격 나눔수로) * 2` のように `나눔수로` を付けてください。名前を作るときは、`수:바른수 := 0.` のように種類を書けます。"]);
a("`([^`]+)`의 답은 없음일 수 있습니다",t=>["The answer of `"+t+"` may be nothing (`없음`). Check that there is a value first. If it is a number, change it with `(값) 나눔수로` before you calculate.","`"+t+"` の答えは「なし」（`없음`）かもしれません。先に値があるか確かめてください。数なら、`(값) 나눔수로` で変えてから計算します。"]);
a("(?:수 값이 필요합니다|수치가 필요합니다)"+Z,()=>["A number is needed here. Check the value.","ここには数が必要です。値を確かめてください。"]);
a("정수 값이 필요합니다"+Z,()=>["An integer (`바른수`) is needed here.","ここには整数（`바른수`）が必要です。"]);
a("더하기의 (왼|오른)쪽에는 수 값이 필요한데",s=>["The value on the "+(s==="왼"?"left":"right")+" of `+` was not found. A number is needed there.","`+` の"+(s==="왼"?"左":"右")+"の値が見つかりません。そこには数が必要です。"]);
a("(\\S+)의 재결속 형식이 맞지 않습니다: 기대 (\\S+), 실제 (\\S+?)"+Z,(n,x,y)=>["`"+n+"` holds "+k(x,0)+", so "+k(y,0)+" cannot be put in it.","`"+n+"` は "+k(x,1)+" を入れる名前なので、"+k(y,1)+" は入れられません。"]);
a("받는자리 '([^']+)'의 기대 이름씨는 '([^']+)'이지만 '([^']+)'",(p,x,y)=>["The input `"+p+"` takes `"+x+"`, but `"+y+"` was given.","入力 `"+p+"` には `"+x+"` を入れますが、`"+y+"` が渡されました。"]);
a("나머지 연산은 정수형",()=>["The remainder works only with integers (`바른수`).","余りの計算は整数（`바른수`）だけでできます。"]);
a("음수의 실수 제곱근",()=>["A negative number has no square root here.","負の数の平方根は求められません。"]);
a("제곱근이 든 정확한 수에 다시",()=>["You cannot take the square root of an exact number that already has a root in it. To go on with an approximate number, write `(값 셈수로)`, and start the name with one too, as in `(2) 셈수로`.","根号の入った正確な数の平方根は、もう一度求められません。近似の数で続けるには `(값 셈수로)` と書き、名前の初めの値も `(2) 셈수로` のようにしてください。"]);
a("현재 저장 형식에는 이 복합 정확식을",()=>["This exact number is too complex to put in a name. To store it as an approximate number, write `(값 셈수로)`, and start the name with one too, as in `(0) 셈수로`.","この正確な数は複雑なので、名前に入れられません。近似の数として入れるには `(값 셈수로)` と書き、名前の初めの値も `(0) 셈수로` のようにしてください。"]);
a("이 정확수는 바른수로 나타낼 수",()=>["This number is not an integer, so it cannot become a `바른수`.","この数は整数ではないので、`바른수` に変えられません。"]);
a("무작위정수의 최소/최대",()=>["The smallest number for `무작위정수` must not be greater than the largest.","`무작위정수` では、最小の数を最大の数より大きくできません。"]);
/* 단위 */
a("분수 전체에 단위를 붙이려면 `(.+?)`처럼.*?나누려면 `(.+?)`처럼",(x,y)=>["To put a unit on a whole fraction, use parentheses, as in `"+x+"`. To divide by a number with a unit, write `"+y+"`.","分数全体に単位を付けるには、`"+x+"` のように丸かっこで囲みます。単位のある数で割るときは `"+y+"` と書いてください。"]);
a("단위가 붙은 수는 어느 단위의 정수로 맞출지 알 수 없어 `([^`]+)`.*예: `(.+?)`"+Z,(f,e)=>["`"+f+"` cannot be used on a number with a unit. Divide by the unit first and multiply again after, as in `"+e+"`","単位の付いた数に `"+f+"` は使えません。先に単位で割り、あとでもう一度かけてください。例: `"+e+"`"]);
a("단위는 수치에만",()=>["A unit can be put only on a number.","単位を付けられるのは数だけです。"]);
a("이미 단위가 있는 값에는",()=>["This value already has a unit, so another one cannot be added.","この値にはすでに単位があるので、もう一つは付けられません。"]);
a("정확한 단위량과 근삿값은",()=>["An exact value with a unit and an approximate number cannot be calculated together. Make them the same kind first.","単位のある正確な値と近似の数は、そのままでは一緒に計算できません。先に同じ種類にそろえてください。"]);
/* 보임과 누른 키 */
a("`보임 \\{\\}` 블록은 제거|공개 관찰 선언은 `\\(필드들\\) 내보임",()=>["`보임 { … }` is no longer used. Write `(이름=값, …) 내보임.`","`보임 { … }` は使えなくなりました。`(이름=값, …) 내보임.` と書いてください。"]);
a("(?:여러 공개 관찰 필드는 모두|공개 관찰 식에는) `이름: 식`",()=>["Give each value you send out a name, as in `(점수=점수) 내보임.`","外に見せる値には、一つずつ名前を付けてください。例: `(점수=점수) 내보임.`"]);
a("눌렸나와 막눌렸나가 읽지 못하는 키 이름입니다: (\"[^\"]*\")",t=>["`눌렸나` and `막눌렸나` cannot read the key `"+t+"`. They read ArrowUp, ArrowDown, ArrowLeft, ArrowRight, w, a, s, d and Space. For other keys, `() 입력키` gives the name of the last key pressed.","`눌렸나` と `막눌렸나` は、キー `"+t+"` を読めません。読めるのは ArrowUp、ArrowDown、ArrowLeft、ArrowRight、w、a、s、d、Space です。ほかのキーは、最後に押したキーの名前を出す `() 입력키` で読んでください。"]);
a("입력키!를 평가했지만",()=>["`입력키!` was used, but no key is pressed now.","`입력키!` を使いましたが、今は何も押されていません。"]);
a("그림에 글을 넣을 때는 위치 다음에",()=>["To put text in a picture, write the text after its place. Change a number to text with `((3) 글로)`.","絵に文字を入れるときは、場所のあとに文字列を書きます。数は `((3) 글로)` のように文字列に変えてください。"]);
a("매김의 `범위:`에는 아직",()=>["`..<` cannot be used in `범위` yet. Write `..`, as in `범위=0..40`.","`범위` では、まだ `..<` を使えません。`범위=0..40` のように `..` と書いてください。"]);
/* 옛 꼴과 그 밖 */
a("이전 실행정책 블록은",()=>["This block belongs to an older version and is not used now. If the usual way of running is fine for you, delete it.","このまとまりは古い版のもので、今は使いません。ふつうの動かし方でよければ消してください。"]);
a("(?:이 정규식 표기는|옛 함수 리터럴은)",()=>["This way of writing belongs to an older version and cannot be used here.","この書き方は古い版のもので、ここでは使えません。"]);
a("또니정규 무늬는",()=>["This kind of text pattern is not ready yet and cannot be used in this version.","この種類の文字列のパターンは準備中で、この版では使えません。"]);
a("글 패턴 찾기는",()=>["Finding text with a pattern cannot be used in this version.","パターンで文字列を探すことは、この版ではできません。"]);
a("V25에서는 이전 brace형",()=>["`쓰임 { … }` and `드러냄 { … }` are no longer used. Write `(이름=값) 쓰임.` or `(이름=값) 드러냄.`","`쓰임 { … }` と `드러냄 { … }` は使えなくなりました。`(이름=값) 쓰임.` か `(이름=값) 드러냄.` と書いてください。"]);
a("`그릇채비:`는 더 이상",()=>["`그릇채비:` is no longer used. Prepare names in `채비 { … }.`","`그릇채비:` は使えなくなりました。名前は `채비 { … }.` で用意してください。"]);
a("'([^']+)'(?:은|는) 바른수에 통합",t=>["`"+t+"` is now part of `바른수`. Write `바른수` instead.","`"+t+"` は `바른수` にまとめられました。`바른수` と書いてください。"]);
a("모형을 정의할 때는 = 대신",()=>["Write `:=`, not `=`, when you make a model, as in `계산 := 모형 { … }.`","モデルを作るときは、`=` ではなく `:=` と書きます。例: `계산 := 모형 { … }.`"]);
a("'([^']+)'(?:을|를) 처음 만들 때는 :=",t=>["Write `:=` when you first make `"+t+"`.","`"+t+"` を初めて作るときは `:=` と書いてください。"]);
a("FATAL:FORMULA_BODY_NONASCII",()=>["Inside `수식{ }`, only English letters, numbers and signs can be used. Use a letter such as `x`.","`수식{ }` の中で使えるのは、英字、数字、記号だけです。`x` のような文字を使ってください。"]);
a("단위 '([^']+)'(?:을|를) 알 수 없습니다",u=>["The unit `"+u+"` is not known. Check its spelling. For things without a unit, such as money or a count, leave out `@"+u+"`.","`"+u+"` という単位はありません。つづりを確かめてください。お金や個数のように単位のないものなら、`@"+u+"` を消してください。"]);
a("고름씨 값 이름",()=>["Write the name that receives the value inside the parentheses after the branch.","枝のあとの丸かっこの中に、値を受け取る名前を書いてください。"]);
a("대입 대상은 이름",()=>["Only a name, or a place in a list such as `점수들[0]`, can be given a new value here.","ここで新しい値を入れられるのは、名前か、`점수들[0]` のような列の場所だけです。"]);
a("주입은 이름=값",()=>["Write each value here as `이름=값`.","ここの値は、一つずつ `이름=값` の形で書いてください。"]);
a("`([^`]+)` 앞의 값은 이름형 값꾸러미가 아닙니다",t=>["The value before `."+t+"` has no named parts, so `"+t+"` cannot be taken from it.","`."+t+"` の前の値には名前の付いた項目がないので、`"+t+"` を取り出せません。"]);
a("막대에는 열들·단위·이름",()=>["`막대` needs all three: `열들`, `단위` and `이름`.","`막대` には、`열들`・`단위`・`이름` の三つがすべて必要です。"]);
a("시간선에는 열들·단위",()=>["`시간선` needs both `열들` and `단위`.","`시간선` には、`열들` と `단위` の両方が必要です。"]);
a("가로와 세로 축이 각각",()=>["Write one `가로` axis and one `세로` axis.","`가로` と `세로` の軸を一つずつ書いてください。"]);
a("공개 관측 선언이 없거나",()=>["There is no single `(이름=값, …) 내보임.` for this picture to use. Write exactly one.","この絵が使う `(이름=값, …) 내보임.` がないか、二つ以上あります。一つだけ書いてください。"]);
a("보기나 보개짜임이 여러 개",()=>["There is more than one view. Write the one to show first in `보개 시작`.","見せるものが二つ以上あります。初めに見せる一つを `보개 시작` に書いてください。"]);
a("조건별 구간 검사: 정의역을 덮지",()=>["Some values are not covered by any of the conditions. Add the missing part.","どの条件にも入らない値があります。足りない部分を足してください。"]);
a("조건별 구간 검사: 값이 같아도",()=>["Two of the conditions overlap. Change them so that each value fits only one.","二つの条件が重なっています。一つの値が一つの条件だけに入るようにしてください。"]);
a("조건별 계산: 입력이 정의역",()=>["This value is outside the range the conditions cover.","この値は、条件が扱う範囲の外にあります。"]);
a("구성할 필드 이름을 명시",()=>["Write the name of each part, as in `(가로=1, 세로=2)`.","項目の名前を `(가로=1, 세로=2)` のように書いてください。"]);
a("(?:두 값이 0 이상 정수이고|바닥 기준값이 줄지)",()=>["When work calls itself, the value that decides when to stop must be an integer, 0 or more, and get smaller each time. Check the value you pass.","自分自身を呼び出すときは、止まる時を決める値を 0 以上の整数にして、毎回小さくします。渡す値を確かめてください。"]);
a("대해"+Z,()=>["`에 대해` is expected here, as in `(값) 점수들에 대해 { … }.`","ここには `에 대해` が必要です。例: `(값) 점수들에 대해 { … }.`"]);
a("반복 본문"+Z,()=>["Write what to repeat inside { }.","くり返すことを { } の中に書いてください。"]);
a("물림"+Z,()=>["`물림` is expected here, as in `먼저 (수 > 0) 아니면 물림.`","ここには `물림` が必要です。例: `먼저 (수 > 0) 아니면 물림.`"]);
a("`(참|거짓)`(?:은|는) 값이라서",t=>["`"+t+"` is a value, so it cannot be used as a name.","`"+t+"` は値なので、名前には使えません。"]);
a("축 `([^`]+)`의 대상이 다른 축 이름 `([^`]+)`",(x,y)=>["`"+x+"` depends on `"+y+"`, so they cannot share one heading. Put one loop inside the other: `("+y+") … 에 대해 { ("+x+") … 에 대해 { … } }`","`"+x+"` は `"+y+"` を使うので、一つの見出しには並べられません。くり返しを重ねて書いてください: `("+y+") … 에 대해 { ("+x+") … 에 대해 { … } }`"]);
a("\\(N마디\\)마다에서 N은",()=>["In `(N마디)마다`, N must be an integer, 1 or more.","`(N마디)마다` の N は 1 以上の整数にしてください。"]);
a("견줌은 한 번에 둘씩만 합니다\\. `(.+?)`처럼",e=>["Compare only two values at a time, as in `"+e+"`. To compare two true/false values, put each in parentheses.","一度に比べられるのは二つだけです。`"+e+"` のように分けて書いてください。真偽どうしを比べるときは、丸かっこで囲みます。"]);
a("([^\\s:]+): '([^']+)' 받는자리가 없습니다",(f,p)=>["`"+f+"` has no input called `"+p+"`. Check the names of its inputs.","`"+f+"` に `"+p+"` という入力はありません。入力の名前を確かめてください。"]);
a("구할 값 '([^']+)'(?:을\\(를\\)|을|를) 한쪽에",t=>["Leave `"+t+"` alone on one side, as in `"+t+" =:= …`. The relation is not solved backwards.","`"+t+"` を `"+t+" =:= …` のように、片方に一つだけ置いてください。式を逆に解くことはしません。"]);
a("들임 '([^']+)' 값이 없습니다",t=>["No value was given for the input `"+t+"`.","入力 `"+t+"` に値がありません。"]);
a("분위수 p는",()=>["The number that tells `분위수` where to look must be from 0 to 1.","`분위수` で場所を表す数は、0 から 1 までにしてください。"]);
a("이 수 연산 제약을",()=>["These kinds of numbers cannot be calculated together. Make them the same kind.","この種類の数どうしは一緒に計算できません。同じ種類にそろえてください。"]);
a("핀=꺼냄 기대=(\\S+) 실제=없음",x=>["There is nothing to take out here (`없음`). Check that there is a value first.","取り出す値がありません（`없음`）。先に値があるか確かめてください。"]);
/* 드물게 나오는 것 */
a("방정식 관계의 (오른|왼)쪽은 수식값",s=>["Both sides of `=:=` must be a `수식{ }`. For a plain number, write it as in `수식{15000}`.","`=:=` の両側は `수식{ }` で書きます。数だけのときも `수식{15000}` のように書いてください。"]);
a("(그리고|또는)의 피연산자는 참거짓",w=>["Both sides of `"+w+"` must be true or false, as in `(수 > 3 "+w+" 수 < 9)`.","`"+w+"` の両側は、真か偽になる式にします。例: `(수 > 3 "+w+" 수 < 9)`"]);
a("만약 조건은 참거짓",()=>["A condition must be true or false. Compare something, as in `(수 > 3)`.","条件は真か偽になるものにします。`(수 > 3)` のように比べる式を書いてください。"]);
a("(\\S+)에서 (\\S+?)\\(으\\)로 가는데 간격이 (\\S+?)입니다",(x,y,z)=>["The range goes from "+x+" to "+y+", but the step is "+z+". Change the sign of the step.","範囲は "+x+" から "+y+" なのに、間隔が "+z+" です。間隔の符号を変えてください。"]);
a("값을 고르는 식을 잇달아",()=>["Put the inner choice in its own parentheses: `((조건)이면 값1 아니면 값2)`.","内側の選ぶ式は、別の丸かっこで囲んでください: `((조건)이면 값1 아니면 값2)`"]);
a("값을 고르는 식에서 어림한 수와",()=>["A choice cannot mix an approximate number with an exact one. Write `셈수로` after both values, as in `(값 셈수로)`.","値を選ぶ式で、近似の数と正確な数は混ぜられません。両方の値に `(값 셈수로)` のように `셈수로` を付けてください。"]);
a("이미 값이 들어 있는 이름에 새 값을",()=>["`그대로둠` can be used only when you put a new value in a name that already has one.","`그대로둠` は、すでに値のある名前に新しい値を入れるときだけ使えます。"]);
a("칸 하나만 바꾸는 꼴은 아직",()=>["You cannot change just one part of this value yet. Write every part and put the value in the name again. If this is a new sentence, put a space after the period.","この値は、まだ項目を一つだけ変えることはできません。すべての項目を書いて入れ直してください。別の文なら、「.」のあとに空白を入れてください。"]);
a("내보일 칸은 `=`가 아니라 `:`으로 적으세요\\. 예: `(.+?)`",e=>["Write `:`, not `=`, for the values you send out, as in `"+e+"`","外に見せる値は、`=` ではなく `:` で書きます。例: `"+e+"`"]);
a("건너뛰기는 되풀이 안에서만",()=>["`건너뛰기` can be used only inside a loop: directly inside `에 대해`, `인 동안` or `되풀이`.","`건너뛰기` は、くり返しの中だけで使えます。`에 대해`、`인 동안`、`되풀이` のすぐ中に書いてください。"]);
a("(고름씨|임자|씨앗|이름과 씨)를 처음 (?:정의할|정할) 때는 `:=`",()=>["Write `:=`, not `=`, when you make this for the first time.","初めて作るときは、`=` ではなく `:=` と書きます。"]);
a("순회 대상은 차림",()=>["A loop with `에 대해` needs something with several values, such as a list.","`에 대해` のくり返しには、列のように値がいくつもあるものが必要です。"]);
a("인덱스는 0 이상",()=>["A place in a list must be 0 or more. The first place is [0].","列の場所は 0 以上にします。最初の場所は [0] です。"]);
a("0의 0제곱",()=>["0 to the power of 0 has no answer.","0 の 0 乗は計算できません。"]);
a("셈수로 담을 수 있는 크기를",()=>["This number is too large to be an approximate number (`셈수`).","この数は大きすぎて、近似の数（`셈수`）にできません。"]);
a("마침표 앞에 값이나",()=>["Write a value or a calculation before the period.","「.」の前に値か式を書いてください。"]);
a("`보여주기`는 값을 보이는 말",()=>["`보여주기` is the word that shows a value, so it cannot be a name. Choose another name.","`보여주기` は値を見せる言葉なので、名前には使えません。別の名前にしてください。"]);
a("붙박이는 재대입할 수 없습니다: (\\S+)",t=>["`"+t+"` cannot be changed. Put the new value in another name.","`"+t+"` は変えられません。新しい値は別の名前に入れてください。"]);
a("단위를 적는 씨 `([^`]+)`(?:은|는) `([^`]+)`처럼",(x,y)=>["Write a kind with a unit as `"+y+"`, not `"+x+"`.","単位のある種類は、`"+x+"` ではなく `"+y+"` と書きます。"]);
a("`([^`]+)`에는 조사 `([^`]+)`(?:으로|로) 받는 자리가 둘입니다.*이름표로 적으세요: `(.+?)`"+Z,(f,p,e)=>["`"+f+"` has two inputs with the particle `"+p+"`, so it is not clear which value goes where. Use labels: `"+e+"`","`"+f+"` には助詞 `"+p+"` で受け取る入力が二つあり、どちらの値か分かりません。名札を使ってください: `"+e+"`"]);
a("(\\S+)의 정의 형식이 맞지 않습니다: 기대 (\\S+), 실제 (\\S+?)"+Z,(n,x,y)=>["`"+n+"` was made for "+k(x,0)+", but this value is "+k(y,0)+".","`"+n+"` は "+k(x,1)+" の名前ですが、この値は "+k(y,1)+" です。"]);
a("핀=차림 원소 기대=([^=@]+?) 실제=([^=@]+?)"+Z,(x,y)=>["This list holds "+k(x,0)+", but this value is "+k(y,0)+".","この列に入れられるのは "+k(x,1)+" ですが、この値は "+k(y,1)+" です。"]);
a("핀=([^=]+?) 결과 기대=([^=@]+?) 실제=([^=@]+?)"+Z,(n,x,y)=>["The answer of `"+n+"` should be "+k(x,0)+", but it is "+k(y,0)+".","`"+n+"` の答えは "+k(x,1)+" のはずですが、"+k(y,1)+" になっています。"]);
a("(?:핀|필드)=([^=]+?) 기대=([^=@]+?) 실제=([^=@]+?)(?: 선언 `[^`]*`)?"+Z,(n,x,y)=>["`"+n+"` takes "+k(x,0)+", but this value is "+k(y,0)+".","`"+n+"` に入れられるのは "+k(x,1)+" ですが、この値は "+k(y,1)+" です。"]);
a("^async send outside owner context requires an explicit sender",()=>["Write who sends the signal before `~>`, as in `(문)의 (() 문열림) ~> 종.`","`~>` の前に、知らせを送る側を書いてください。例: `(문)의 (() 문열림) ~> 종.`"]);
a("E_ORDINARY_CALLABLE_NO_MATCH: effective_set=(\\S+)",t=>["No definition of `"+t+"` accepts the value you gave it. Check the kind and the number of values. If it is a value with parts, choose one part, as in `값.칸`.","渡した値を受け取れる `"+t+"` の定義がありません。値の種類と数を確かめてください。いくつかの項目を持つ値なら、`값.칸` のように項目を一つ選んでください。"]);
/* 작품 폴더 */
a("`드러냄`에 적은 `([^`]+)`(?:을\\(를\\)|을|를) 이 모듬에서 찾지",t=>["`"+t+"` is written in `드러냄`, but it was not found in this module. Check the spelling, and that a file of this module makes that name.","`드러냄` に書いた `"+t+"` が、このモジュールに見つかりません。つづりと、このモジュールのファイルでその名前を作ったかを確かめてください。"]);
a("`쓰임`에 적은 모듬 `([^`]+)`(?:을\\(를\\)|을|를) 찾지",t=>["The module `"+t+"` in `쓰임` was not found. Check that it is in `모듬` in the project header, with the same name.","`쓰임` に書いたモジュール `"+t+"` が見つかりません。作品の見出しの `모듬` にあるか、名前が同じかを確かめてください。"]);
a("파일을 찾지 못했습니다: `([^`]+)`\\. 작품머리에 적은 이름",t=>["File not found: `"+t+"`. Check that the name in the project header is the same as the name of the file in the folder.","ファイルが見つかりません: `"+t+"`。作品の見出しに書いた名前と、フォルダーの中のファイルの名前が同じか確かめてください。"]);
a("작품머리 파일을 찾지 못했습니다: `([^`]+)`",t=>["Project header file not found: `"+t+"`. Check the name of the file.","作品の見出しのファイルが見つかりません: `"+t+"`。ファイルの名前を確かめてください。"]);
a("`([^`]+)`: 폴더입니다",t=>["`"+t+"` is a folder. Write the path to the project header file inside it.","`"+t+"` はフォルダーです。中にある作品の見出しのファイルまで書いてください。"]);
a("`쓰임`은 작품으로 돌릴 때만",()=>["`쓰임` works only when you run a whole project, not a single file.","`쓰임` は作品として動かすときだけ使えます。ファイル一つだけでは使えません。"]);
/* 묶음13에서 남은 안내 (1007) */
a("빈 `(?:차림|列)\\[\\]`을 첫 값으로 쓸 때는.*?예: `(.+?)`",e=>["To start with an empty list, write what it will hold after the name, as in `"+e+"`","空の列で始めるときは、何を入れるかを名前のあとに書いてください。例: `"+e+"`"]);
a("짝맞춤은 `:` 없이 열쇠와 값을.*?예: `(.+?)`"+Z,e=>["A map has no `:`. Write each key and its value in turn, separated by commas, as in `"+e+"`","マップには `:` を使わず、キーと値をコンマで順に並べます。例: `"+e+"`"]);
a("빈 차림이라 고를 칸이",()=>["This list is empty, so there is nothing to choose. Put a value in it first.","空の列なので、選べる値がありません。先に値を入れてください。"]);
a("칸이 (\\d+)개라 범위의 끝에는.*?예: `(.+?)`"+Z,(n,e)=>["The end of a range can be at most "+n+" here, because the list has "+n+(n==="1"?" value":" values")+". The start cannot be greater than the end. For example: `"+e+"`","値が "+n+" 個なので、範囲の終わりに書けるのは "+n+" までです。始まりは終わりより大きくできません。例: `"+e+"`"]);
a("소수점 앞과 뒤에 모두 숫자가",()=>["A number needs digits both before and after the point, as in `1.0` or `0.5`.","小数点の前と後ろの両方に数字が必要です。例: `1.0`、`0.5`"]);
a("직접 만든 셈씨\\(‘([^’]+)’\\)는 .*?예: `(.+?)`"+Z,(f,e)=>["Use your own function `"+f+"` like this: `"+e+"`","自分で作った関数 `"+f+"` は、次のように使ってください: `"+e+"`"]);}
