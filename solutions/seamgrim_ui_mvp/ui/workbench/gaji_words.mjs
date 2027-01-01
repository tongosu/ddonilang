// Only descriptions are translated. Names, examples and package data are never rewritten.
const descriptions = {
  예산: [
    'Check whether a purchase is affordable. No money is transferred.',
    '購入できるかを調べます。お金は移動しません。',
    {
      살수있나:['True if you can afford this quantity. Negative quantities give false.','所持金でその個数を買えれば真です。負の個数は偽です。'],
      살수있는수:['Maximum quantity you can buy. A nonpositive price gives zero.','購入できる最大個数。価格が0以下なら0です。'],
      치르고남는돈:['Returns the balance or the reason payment cannot be made. No money moves.','支払い後の残額、または支払えない理由を返します。送金はしません。']
    }
  ],
  요청장부: [
    'Track requests by number. Process each once and keep unknown replies marked as unknown.',
    '番号で依頼を管理します。同じ依頼は一度だけ処理し、返答が未確認なら不明のままにします。',
    {
      요청적기:['Repeating the same request changes nothing. Use a new number for different content.','同じ依頼の再登録は変化なし。内容が違う場合は新しい番号を使います。'],
      보냄적기:['Record just before sending. Reaching the send limit leaves the result unknown, not rejected.','送信直前に記録します。上限に達しても不明のままで、拒否とはしません。'],
      답받기:['Keep identical replies. Report a conflict without replacing the first reply.','同じ返答なら変更せず、違う返答なら最初の返答を残して知らせます。'],
      요청모습:['Return the request state or 없음 if missing.','依頼の状態を返します。なければ 없음 です。'],
      모르는요청들:['Indices of sent requests with unknown replies.','送信済みで返答が不明な依頼の位置です。'],
      처리살핌:['Process only new requests. Resend a previous reply for duplicates; ignore conflicting content.','新しい依頼だけを処理します。重複なら前の返答を送り、内容が違えば処理しません。'],
      처리적기:['Record refusals too, so a later copy cannot be processed.','後から届く複製を処理しないよう、拒否も記録します。'],
      지난답:['Returns the state and reply as a pair.','状態と返答の組を返します。']
    }
  ],
  자료요약: [
    'Summarize a data set exactly. If there is not enough data, return a reason instead of zero.',
    'データを正確な数で要約します。不足している場合は0ではなく理由を返します。',
    {
      온평균:['Sum divided by count. Empty data has no mean.','合計を個数で割ります。空のデータに平均はありません。'],
      가운데값:['Middle of the sorted values. For an even count, average the middle two.','昇順の中央の値。偶数個なら中央の二つの平均です。'],
      양끝:['The smallest and largest values.','最小値と最大値です。'],
      흩어짐:['Sum of squared deviations divided by count minus one. Requires at least two values.','偏差の二乗和を個数から1を引いた数で割ります。2個以上必要です。'],
      벌어짐:['Square root of 흩어짐, kept as a radical when necessary.','흩어짐 の平方根です。必要なら根号のままにします。'],
      몫:['Part divided by total. A zero total gives no defined result.','部分を全体で割ります。全体が0なら定まりません。']
    }
  ],
  자료표: [
    'Read comma-separated data by column name and type. Keep unreadable rows and their reasons.',
    'コンマ区切りのデータを列名と型で読みます。読めない行とその理由も残します。',
    {
      자료읽기:['Read comma-separated text using column names and types.','列名と型に従ってコンマ区切りの文字列を読みます。'],
      탈글:['List all read errors, or return empty text if none.','読み取りエラーを列挙します。なければ空文字列です。'],
      열합:['Sum a column only if every row was read and every cell is filled.','全行を読み取れ、空欄がない場合だけ列を合計します。'],
      빼고열합:['Sum after excluding unreadable rows and empty cells. Return excluded rows in that order.','読めない行と空欄の行を除いて合計し、除いた行をこの順で返します。'],
      줄찾기:['Return the zero-based index for a unique key. Report possible matches in unreadable rows.','キーが一意なら0からの位置を返し、読めない行に候補があれば知らせます。'],
      글찾기:['Read a cell as text from the row found by key.','キーで見つけた行の値を文字列で返します。'],
      수찾기:['Read a cell as an integer from the row found by key.','キーで見つけた行の値を整数で返します。'],
      열쇠로더하기:['Add to a number in a uniquely matched row and return a new table. Otherwise leave it unchanged.','キーが一意なら該当行の数に加算した新しい表を返します。失敗時は変更しません。']
    }
  ],
  정확평면: [
    'Exact plane geometry with points, vectors and matrices. Values cannot be kept as state across steps.',
    '点・ベクトル・行列を正確に計算します。値を複数ステップにわたり状態として保持できません。',
    {
      벡터:['Create a two-component vector.','二つの成分でベクトルを作ります。'],
      더하기:['Add components.','成分ごとに足します。'],
      빼기:['Subtract the right vector from the left.','左のベクトルから右のベクトルを引きます。'],
      늘리기:['Scale both components by a dimensionless number.','両成分に単位のない数を掛けます。'],
      내적:['Sum the component products. Zero indicates perpendicular vectors.','対応する成分の積の和です。0なら直交します。'],
      엇곱:['Signed parallelogram area. Positive for a left turn and zero for parallel vectors.','平行四辺形の符号付き面積。左回りなら正、平行なら0です。'],
      길이제곱:['Squared length.','長さの二乗です。'],
      길이:['Length.','長さです。'],
      방향:['Unit vector in the same direction. Not defined for a zero vector.','同じ向きの単位ベクトル。零ベクトルでは定まりません。'],
      점:['Create a point from two coordinates. Points and vectors have distinct fields.','二つの座標で点を作ります。点とベクトルの欄は異なります。'],
      옮기기:['Move a point by a vector.','点をベクトルの分だけ移動します。'],
      사이:['Vector from the first point to the second.','最初の点から次の点へのベクトルです。'],
      빠르기:['Create a velocity from two components. Multiply by time before adding to a position.','二つの成分で速度を作ります。位置に足すには時間を掛けます。'],
      빠르기더하기:['Add velocities.','速度を足します。'],
      시간곱하기:['Multiply velocity by time to get displacement.','速度に時間を掛けて変位を求めます。'],
      행렬:['Rows are 가가, 가세 and 세가, 세세. The first letter gives the output, the second the input.','行は 가가、가세 と 세가、세세 です。最初の文字は出力、次は入力です。'],
      걸기:['Apply a matrix to a vector.','行列をベクトルに作用させます。'],
      행렬곱:['Compose the first transformation followed by the second. Order matters.','最初の変換の後に二つ目を適用します。順序が重要です。'],
      행렬식:['Signed area scale. Zero means the transformation cannot be reversed.','面積の符号付き倍率です。0なら逆変換はできません。'],
      맞바꾸기:['Transpose rows and columns.','行と列を入れ替えます。'],
      역행렬:['Inverse transformation. Undefined for a zero determinant.','逆変換の行列です。行列式が0なら定まりません。'],
      쌍선형값:['Use a matrix to measure two vectors and return a scalar.','行列を使って二つのベクトルを測り、数を返します。'],
      형식축바꾸기:['Express the form in a new basis: PᵀGP. The columns of P are the new axes.','新しい基底で形式を表します。PᵀGP の P の列が新しい軸です。'],
      축바꾸기:['Express the vector in the new basis: P⁻¹v.','新しい基底でベクトルを表します。P⁻¹v です。'],
      돌림행렬:['Counterclockwise rotation with exact sine and cosine.','反時計回りの回転です。正弦と余弦は正確な値です。']
    }
  ]
};
export function gajiWords(item, lang) {
  const index = ['en', 'ja'].indexOf(lang), entry = descriptions[item.name];
  if (index < 0 || !entry || !item.words.every(word => entry[2][word.name])) return item;
  return {...item, does:entry[index], more:'', words:item.words.map(word => ({...word, means:entry[2][word.name][index]}))};
}
