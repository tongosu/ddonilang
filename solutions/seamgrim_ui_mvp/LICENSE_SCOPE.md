# 또니랑 v1.13.0 이용 범위

tongosu / 또니랑 프로젝트 · [v1.13.0 원문과 수정 내역](https://github.com/tongosu/ddonilang/tree/v1.13.0)

공책의 설명과 실행 원문은 한 권 안에서도 적용 조건이 다릅니다. 프로젝트가 작성한 교재 설명·일반 안내·번역·공개 언어 설명은 CC BY 4.0입니다. 표시 이름과 원문 위치, 수정 여부를 함께 적습니다. 프로젝트의 실행 원문·예제·컴파일러·실행기·표준 공급·도구·화면 코드는 Apache-2.0입니다.

교과 자료·그림·시험 자료와 외부 구성요소는 자료별 출처와 이용 조건을 따릅니다. 기존 개별 고지와 허락문은 유지합니다. 공책을 다시 실을 때에는 설명과 실행 쪽의 조건을 각각 확인하세요.

v1.13.0에는 공책 116권과 교과 공책 277권이 있습니다. 공책은 v1.12.0의 76권에 영어·일본어 초급 시험판 각 14권, 고급 게임·경제·물리 8권과 큰 작품 4권을 더했습니다. 교과 공책은 기존 237권에 새 주제 40권을 더했습니다. 영어 시험판은 설명을 영어로 읽고 프로그램은 한국어로 씁니다. 일본어 초급 시험판은 설명과 프로그램을 일본어로 읽습니다.

공책은 이 묶음의 공책/에 있습니다. 소스에서는 solutions/seamgrim_ui_mvp/공책/, Windows에서는 workbench/공책/입니다. 교과 공책은 웹의 ui/workbench/subject_books.json에 있습니다. 기존 개별 고지와 허락문은 유지합니다.

## 작성 기록과 확인 범위

또니랑은 바이브 코딩으로 만듭니다. 코드와 글은 AI가 쓰고, 또니가 방향을 정하고 살펴봅니다. 이번 판에서 고친 장 끝 안내와 교과 설명은 해당 공책에 반영했습니다. 교과 내용에 참고한 자료는 각 공책에 적힌 출처를 따릅니다. 외부 구성요소와 개별 고지가 붙은 자료는 각 고지를 따릅니다.

개별 자료의 저작자 표시와 제삼자 이용 조건을 유지합니다. 교과 자료·그림·시험 자료는 각 자료에 붙은 출처와 고지를 따릅니다. 원래 MIT 고지가 있는 바깥 꾸러미는 해당 고지를 유지합니다. lang은 v1.5부터 Apache-2.0이며 v1.4.0까지의 MIT OR Apache-2.0 선택은 해당 판에 남습니다.

허락 전문은 LICENSES/에 있습니다. 소스와 Windows의 제삼자 허락 원문은 최상위 publish/releases/rc1/THIRD_PARTY_LICENSES/에 있습니다. 소스의 경로 목록은 LICENSE_PATH_INVENTORY.json입니다. 실제 수록 범위는 각 묶음의 파일 목록을 따릅니다.

## 이전 판의 출처 기록

누리집의 영어·일본어 안내는 solutions/seamgrim_ui_mvp/ 아래 같은 이름의 한국어 안내를 옮기고 다듬었습니다. en/와 ja/의 sources/ 원문은 한국어 원문 그대로입니다. 작은 상징 그림은 publish/assets/ddonirang_wordmark.png의 여백을 줄인 그림으로, 기존 공개 로고의 표시를 따릅니다.

### 교재 실행 원문

또니랑 프로젝트의 반복합계·포물선 관찰·미로 검수 예제입니다. v1.7 웹의 글에서 되풀이 조건의 괄호를 고쳤습니다. 기존 교재에 붙은 개별 조건과 제삼자 고지는 해당 원문과 함께 유지합니다.

- post-v1/intermediate/중급03/반복합계_기초04/반복합계.또니 → solutions/seamgrim_ui_mvp/first_steps_rc1/반복합계_기초04/반복합계.또니
- post-v1/intermediate/중급09/물리_포물선건너읽기.또니 → solutions/seamgrim_ui_mvp/learn/sources/중급09/관찰간격/물리_포물선건너읽기.또니
- post-v1/intermediate/중급12/게임_벽옮기고검수.또니 → solutions/seamgrim_ui_mvp/learn/sources/중급12/미로검수/게임_벽옮기고검수.또니

### 셈그림 예제

또니랑 프로젝트의 셈그림 예제입니다. v1.7 웹에서 쓰던 예제를 바탕으로 되풀이 조건과 비교식의 괄호를 고쳤습니다. 예제마다 확인된 작성자와 출처, 이용 조건은 해당 예제의 고지에 따릅니다.

- samples/alpha2_linear_composition.ddn
- samples/alpha2_logical_tetris.ddn
- samples/alpha2_parabola_composition.ddn
- samples/alpha2_pendulum_composition.ddn
- samples/alpha3_double_pendulum_lab.ddn
- samples/alpha3_function_lab.ddn
- samples/alpha3_market_lab.ddn
- samples/alpha4_drawing_common.ddn
- samples/alpha4_lrl_lab.ddn
- samples/beta1_logical_tetris/main.ddn

### 이전 주소의 파일

이전 화면이 쓰던 주소를 유지하기 위해 v1.7 웹 파일을 원래 내용 그대로 보관합니다. 압축본은 그때의 화면 파일에 대응합니다. 요청장부와 자료요약의 이전 판은 각 가지의 NOTICE.txt와 LICENSE.txt를 따릅니다.


## 허락 원문

[제삼자 허락 전문](https://github.com/tongosu/ddonilang/tree/v1.12.0/publish/releases/rc1/THIRD_PARTY_LICENSES) · [프로젝트 허락 전문](https://github.com/tongosu/ddonilang/tree/v1.12.0/LICENSES) · [Rust 표준 라이브러리 고지](https://github.com/tongosu/ddonilang/blob/v1.12.0/LICENSES/Rust/COPYRIGHT-library.html)
