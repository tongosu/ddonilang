export const cards = [
  {
    "id": 1,
    "ko": {
      "words": [
        "평균"
      ],
      "text": "값을 모두 더해 개수로 나눕니다.",
      "code": "((차림[2,4,6]) 평균) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "4/1"
      ]
    },
    "en": {
      "words": [
        "average",
        "mean"
      ],
      "text": "Divide the total by the count.",
      "code": "((차림[2,4,6]) 평균) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "4/1"
      ]
    },
    "ja": {
      "words": [
        "平均"
      ],
      "text": "合計を個数で割ります。",
      "code": "#!日本語\n((列[2,4,6]) 平均) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "4"
      ]
    }
  },
  {
    "id": 2,
    "ko": {
      "words": [
        "퍼센트",
        "%"
      ],
      "text": "20%는 20을 100으로 나눠 곱합니다. %는 나머지 기호입니다.",
      "code": "(3000 * 20 / 100) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "600/1"
      ]
    },
    "en": {
      "words": [
        "percent",
        "percentage",
        "%"
      ],
      "text": "For 20 percent, multiply by 20 and divide by 100. % gives a remainder.",
      "code": "(3000 * 20 / 100) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "600/1"
      ]
    },
    "ja": {
      "words": [
        "パーセント",
        "割合",
        "%"
      ],
      "text": "20%は20を掛けて100で割ります。%は余りを求める記号です。",
      "code": "#!日本語\n(3000 * 20 / 100) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "600"
      ]
    }
  },
  {
    "id": 3,
    "ko": {
      "words": [
        "나머지"
      ],
      "text": "17을 5로 나눈 나머지입니다.",
      "code": "(17 % 5) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "2"
      ]
    },
    "en": {
      "words": [
        "remainder",
        "modulo"
      ],
      "text": "Find the remainder when 17 is divided by 5.",
      "code": "(17 % 5) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "2"
      ]
    },
    "ja": {
      "words": [
        "余り"
      ],
      "text": "17を5で割った余りです。",
      "code": "#!日本語\n(17 % 5) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "2"
      ]
    }
  },
  {
    "id": 4,
    "ko": {
      "words": [
        "제곱"
      ],
      "text": "3을 두 번 곱합니다.",
      "code": "(3^2) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "9/1"
      ]
    },
    "en": {
      "words": [
        "square",
        "power"
      ],
      "text": "Multiply 3 by itself.",
      "code": "(3^2) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "9/1"
      ]
    },
    "ja": {
      "words": [
        "二乗",
        "2乗"
      ],
      "text": "3を2回掛けます。",
      "code": "#!日本語\n(3^2) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "9"
      ]
    }
  },
  {
    "id": 5,
    "ko": {
      "words": [
        "파이",
        "원주율"
      ],
      "text": "반지름 3인 원의 넓이를 3.14159로 어림합니다.",
      "code": "(3.14159 * 3^2) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "2827431/100000"
      ]
    },
    "en": {
      "words": [
        "pi",
        "circle",
        "area"
      ],
      "text": "Estimate the area of a circle of radius 3 using 3.14159.",
      "code": "(3.14159 * 3^2) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "2827431/100000"
      ]
    },
    "ja": {
      "words": [
        "円周率",
        "パイ"
      ],
      "text": "半径3の円の面積を3.14159で近似します。",
      "code": "#!日本語\n(3.14159 * 3^2) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "2827431/100000"
      ]
    }
  },
  {
    "id": 6,
    "ko": {
      "words": [
        "더하기"
      ],
      "text": "두 수를 더합니다.",
      "code": "(3 + 4) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "7"
      ]
    },
    "en": {
      "words": [
        "add",
        "addition",
        "sum"
      ],
      "text": "Add two numbers.",
      "code": "(3 + 4) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "7"
      ]
    },
    "ja": {
      "words": [
        "足し算",
        "加算"
      ],
      "text": "二つの数を足します。",
      "code": "#!日本語\n(3 + 4) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "7"
      ]
    }
  },
  {
    "id": 7,
    "ko": {
      "words": [
        "돈"
      ],
      "text": "1,000원에서 300원을 씁니다.",
      "code": "돈 := 1000. (돈 - 300) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "700"
      ]
    },
    "en": {
      "words": [
        "money",
        "balance"
      ],
      "text": "Spend 300 out of 1,000.",
      "code": "돈 := 1000. (돈 - 300) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "700"
      ]
    },
    "ja": {
      "words": [
        "お金",
        "残高"
      ],
      "text": "1000から300を引きます。",
      "code": "#!日本語\nお金 := 1000. (お金 - 300) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "700"
      ]
    }
  },
  {
    "id": 8,
    "ko": {
      "words": [
        "만약"
      ],
      "text": "조건이 참일 때만 문장을 실행합니다.",
      "code": "(3 > 2)이면 { \"큼\" 보여주기. }.",
      "profile": "v1-core-v25",
      "result": [
        "큼"
      ]
    },
    "en": {
      "words": [
        "if",
        "condition"
      ],
      "text": "Run the statement only if the condition is true.",
      "code": "(3 > 2)이면 { \"큼\" 보여주기. }.",
      "profile": "v1-core-v25",
      "result": [
        "큼"
      ]
    },
    "ja": {
      "words": [
        "もし",
        "条件"
      ],
      "text": "条件が成り立つときだけ実行します。",
      "code": "#!日本語\n(3 > 2)なら { \"大きい\" 表示. }.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "大きい"
      ]
    }
  },
  {
    "id": 9,
    "ko": {
      "words": [
        "목록",
        "차림"
      ],
      "text": "첫 칸은 0입니다. [1]은 둘째 칸입니다.",
      "code": "목록 := 차림[3,5,7]. 목록[1] 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "5"
      ]
    },
    "en": {
      "words": [
        "list",
        "array"
      ],
      "text": "Index 0 is the first item. Index 1 is the second.",
      "code": "목록 := 차림[3,5,7]. 목록[1] 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "5"
      ]
    },
    "ja": {
      "words": [
        "リスト",
        "列"
      ],
      "text": "最初は番号0です。[1]は二番目です。",
      "code": "#!日本語\n一覧 := 列[3,5,7]. 一覧[1] 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "5"
      ]
    }
  },
  {
    "id": 10,
    "ko": {
      "words": [
        "그래프",
        "꺾은선그래프",
        "꺾은선"
      ],
      "text": "날마다 온도를 기록하고 점을 잇습니다.",
      "code": "(날) 0..=2에 대해 { (날:날, 온도:20 + 날) 내보임. (20 + 날) 보여주기. }.\n보기 := (가로=관찰.날, 세로=관찰.온도) 표준보기.좌표선.",
      "profile": "v1-core-v25",
      "result": [
        "20",
        "21",
        "22"
      ]
    },
    "en": {
      "words": [
        "graph",
        "line",
        "chart",
        "plot"
      ],
      "text": "Record daily temperatures and connect the points.",
      "code": "(날) 0..=2에 대해 { (날:날, 온도:20 + 날) 내보임. (20 + 날) 보여주기. }.\n보기 := (가로=관찰.날, 세로=관찰.온도) 표준보기.좌표선.",
      "profile": "v1-core-v25",
      "result": [
        "20",
        "21",
        "22"
      ]
    },
    "ja": {
      "words": [
        "グラフ",
        "折れ線グラフ"
      ],
      "text": "日本語のグラフ例は未確認です。韓国語の例で点を結びます。",
      "code": "(날) 0..=2에 대해 { (날:날, 온도:20 + 날) 내보임. (20 + 날) 보여주기. }.\n보기 := (가로=관찰.날, 세로=관찰.온도) 표준보기.좌표선.",
      "profile": "v1-core-v25",
      "result": [
        "20",
        "21",
        "22"
      ]
    }
  },
  {
    "id": 11,
    "ko": {
      "words": [
        "점그래프",
        "산점도"
      ],
      "text": "두 수를 한 쌍으로 기록해 점으로 찍습니다.",
      "code": "(날) 0..=2에 대해 { (날:날, 온도:20 + 날) 내보임. (20 + 날) 보여주기. }.\n보기 := (가로=관찰.날, 세로=관찰.온도) 표준보기.흩어진점.",
      "profile": "v1-core-v25",
      "result": [
        "20",
        "21",
        "22"
      ]
    },
    "en": {
      "words": [
        "scatter",
        "plot",
        "dots"
      ],
      "text": "Plot each pair as a point.",
      "code": "(날) 0..=2에 대해 { (날:날, 온도:20 + 날) 내보임. (20 + 날) 보여주기. }.\n보기 := (가로=관찰.날, 세로=관찰.온도) 표준보기.흩어진점.",
      "profile": "v1-core-v25",
      "result": [
        "20",
        "21",
        "22"
      ]
    },
    "ja": {
      "words": [
        "散布図",
        "点グラフ"
      ],
      "text": "日本語の散布図は未確認です。韓国語の例で点を描きます。",
      "code": "(날) 0..=2에 대해 { (날:날, 온도:20 + 날) 내보임. (20 + 날) 보여주기. }.\n보기 := (가로=관찰.날, 세로=관찰.온도) 표준보기.흩어진점.",
      "profile": "v1-core-v25",
      "result": [
        "20",
        "21",
        "22"
      ]
    }
  },
  {
    "id": 12,
    "ko": {
      "words": [
        "되풀이",
        "반복"
      ],
      "text": "1부터 3까지 한 번씩 실행합니다.",
      "code": "(날) 1..=3에 대해 { 날 보여주기. }.",
      "profile": "v1-core-v25",
      "result": [
        "1",
        "2",
        "3"
      ]
    },
    "en": {
      "words": [
        "repeat",
        "loop"
      ],
      "text": "Repeat once for each number from 1 to 3.",
      "code": "(날) 1..=3에 대해 { 날 보여주기. }.",
      "profile": "v1-core-v25",
      "result": [
        "1",
        "2",
        "3"
      ]
    },
    "ja": {
      "words": [
        "繰り返す",
        "繰り返し"
      ],
      "text": "1から3まで一度ずつ実行します。",
      "code": "#!日本語\n(番号) 1..=3 について: { 番号 表示. }.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "1",
        "2",
        "3"
      ]
    }
  },
  {
    "id": 13,
    "ko": {
      "words": [
        "소수"
      ],
      "text": "소수점은 반각 마침표입니다.",
      "code": "(2.5 + 0.5) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "3/1"
      ]
    },
    "en": {
      "words": [
        "decimal",
        "decimals"
      ],
      "text": "Use a period as the decimal point.",
      "code": "(2.5 + 0.5) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "3/1"
      ]
    },
    "ja": {
      "words": [
        "小数"
      ],
      "text": "小数点には半角のピリオドを使います。",
      "code": "#!日本語\n(2.5 + 0.5) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "3"
      ]
    }
  },
  {
    "id": 14,
    "ko": {
      "words": [
        "최댓값",
        "최대값"
      ],
      "text": "세 값 중 가장 큰 수를 찾습니다.",
      "code": "((차림[3,9,2]) 최댓값) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "9"
      ]
    },
    "en": {
      "words": [
        "maximum",
        "max"
      ],
      "text": "Find the largest of three numbers.",
      "code": "((차림[3,9,2]) 최댓값) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "9"
      ]
    },
    "ja": {
      "words": [
        "最大値"
      ],
      "text": "三つの数から最大値を求めます。",
      "code": "#!日本語\n((列[3,9,2]) 最大値) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "9"
      ]
    }
  },
  {
    "id": 15,
    "ko": {
      "words": [
        "온도"
      ],
      "text": "20도에서 매번 1도씩 올립니다.",
      "code": "(날) 0..=2에 대해 { (20 + 날) 보여주기. }.",
      "profile": "v1-core-v25",
      "result": [
        "20",
        "21",
        "22"
      ]
    },
    "en": {
      "words": [
        "temperature"
      ],
      "text": "Start at 20 degrees and increase by one each time.",
      "code": "(날) 0..=2에 대해 { (20 + 날) 보여주기. }.",
      "profile": "v1-core-v25",
      "result": [
        "20",
        "21",
        "22"
      ]
    },
    "ja": {
      "words": [
        "温度",
        "気温"
      ],
      "text": "20度から1度ずつ増やします。",
      "code": "#!日本語\n(日) 0..=2 について: { (20 + 日) 表示. }.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "20",
        "21",
        "22"
      ]
    }
  },
  {
    "id": 16,
    "ko": {
      "words": [
        "글로",
        "숫자를",
        "글로"
      ],
      "text": "숫자를 글로 바꾼 뒤 이어 붙입니다.",
      "code": "(\"나이 \" + ((3) 글로)) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "나이 3"
      ]
    },
    "en": {
      "words": [
        "number",
        "to",
        "text",
        "string"
      ],
      "text": "Convert the number to text before joining it.",
      "code": "(\"나이 \" + ((3) 글로)) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "나이 3"
      ]
    },
    "ja": {
      "words": [
        "文字列にする",
        "数を文字列に"
      ],
      "text": "数を文字列にしてからつなぎます。",
      "code": "#!日本語\n(\"年齢 \" + ((3) 文字列にする)) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "年齢 3"
      ]
    }
  },
  {
    "id": 17,
    "ko": {
      "words": [
        "용돈"
      ],
      "text": "받은 돈을 잔액에 더합니다.",
      "code": "가진돈 := 3000. 받은돈 := 500. (가진돈 + 받은돈) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "3500"
      ]
    },
    "en": {
      "words": [
        "allowance",
        "pocket",
        "money"
      ],
      "text": "Add the allowance to the balance.",
      "code": "가진돈 := 3000. 받은돈 := 500. (가진돈 + 받은돈) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "3500"
      ]
    },
    "ja": {
      "words": [
        "お小遣い"
      ],
      "text": "お小遣いを残高に足します。",
      "code": "#!日本語\nお金 := 3000. (お金 + 500) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "3500"
      ]
    }
  },
  {
    "id": 18,
    "ko": {
      "words": [
        "날짜",
        "달력",
        "요일",
        "생일"
      ],
      "text": "날짜와 요일을 직접 계산할 수 없습니다. 2027년 1월 1일부터 3월 15일까지는 달마다 날 수를 따로 더합니다.",
      "code": "(31 + 28 + 14) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "73"
      ]
    },
    "en": {
      "words": [
        "date",
        "calendar",
        "weekday",
        "birthday"
      ],
      "text": "There is no direct date or weekday calculation here. Add the days from January 1 to March 15, 2027 by hand.",
      "code": "(31 + 28 + 14) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "73"
      ]
    },
    "ja": {
      "words": [
        "日付",
        "カレンダー",
        "曜日",
        "誕生日"
      ],
      "text": "日付や曜日を直接計算できません。2027年1月1日から3月15日までの日数を月ごとに足します。",
      "code": "#!日本語\n(31 + 28 + 14) 表示.",
      "profile": "v1-core-v25-ja-base-r1",
      "result": [
        "73"
      ]
    }
  },
  {
    "id": 19,
    "ko": {
      "words": [
        "난수",
        "무작위",
        "제비"
      ],
      "text": "1부터 6까지 정수 하나를 뽑습니다.",
      "code": "((1,6) 무작위정수) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "3"
      ]
    },
    "en": {
      "words": [
        "random",
        "draw",
        "dice"
      ],
      "text": "Draw one integer from 1 to 6.",
      "code": "((1,6) 무작위정수) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "3"
      ]
    },
    "ja": {
      "words": [
        "乱数",
        "無作為",
        "くじ"
      ],
      "text": "乱数と無作為は使えません。韓国語の例では1から6までの整数を一つ選びます。",
      "code": "((1,6) 무작위정수) 보여주기.",
      "profile": "v1-core-v25",
      "result": [
        "3"
      ]
    }
  }
];

export function findExamples(word, language = "ko") {
  const key = word.normalize("NFKC").toLowerCase().replace(/\s+/gu, "");
  if (!key) return [];
  const lang = ["ko", "en", "ja"].includes(language) ? language : "ko";
  return cards.map(card => card[lang]).filter(card =>
    card.words.some(term => term.normalize("NFKC").replace(/\s+/gu, "").includes(key)) ||
    card.words.join("").includes(key));
}

export function appendExamples(container, word, language) {
  for (const card of findExamples(word, language)) {
    const section = document.createElement("section");
    section.className = "sg-card";
    const title = document.createElement("strong");
    title.textContent = card.words[0];
    const hint = document.createElement("p");
    hint.textContent = card.text;
    const code = document.createElement("pre");
    code.textContent = card.code;
    section.append(title, hint, code);
    container.append(section);
  }
}
