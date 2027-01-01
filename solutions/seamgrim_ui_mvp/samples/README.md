# seamgrim_ui_mvp samples

이 폴더는 셈그림 current-line exemplar sample rail을 담는다.

## canonical first-run path

- 처음 시작은 hello -> 움직임 -> slider -> replay/거울 순서로 본다.
- 이 README와 `onboarding.json`은 같은 canonical first-run path를 가리킨다.

1. hello
   - `06_console_grid_scalar_show.ddn`
   - 가장 짧은 one-shot console-grid 시작점
2. 움직임
   - `09_moyang_pendulum_working.ddn`
   - 진자의 좌우 움직임을 살펴본다.
3. slider
   - `onboarding.json`
   - `매김` 기반 조절 path
4. replay/거울
   - `onboarding.json`
   - 마지막 step에서 replay/거울 읽기 rail

## 실험 샘플

- `15_console_grid_maze_probe.ddn`
  - P의 위치를 마디마다 따라간다.
- `16_space2d_bounce_probe.ddn`
  - 공이 벽에 닿을 때 방향이 바뀌는지 살펴본다.
- `grid2d_v0/maze_probe.grid.detjson`
  - 작업실 DDN 샘플이 아니라 네이티브 grid2d 타일/actor 렌더러 fixture다. 현재 작업실 주보개가 grid2d DDN을 직접 받는다고 주장하지 않는다.

## notes

- `index.json`은 sample inventory 스키마를 유지한다.
- `06_console_grid_scalar_show`, `09_moyang_pendulum_working`에는 `first_run_path` / `tags`가 붙어 canonical first-run entry를 함께 가리킨다.
- canonical first-run path는 이 README와 `onboarding.json`을 함께 읽는 기준으로 둔다.
- 직선과 포물선은 01번과 02번의 export 예제에서 확인한다.
- full polished onboarding UI를 주장하지 않는다.

## 움직이는 보기

- 09_moyang_pendulum_working.ddn · 진자가 좌우로 흔들려요. / Watch the pendulum swing. / 振り子が左右に揺れます。
- 10_console_grid_mini_tetris.ddn · 두 칸짜리 블록이 내려와요. / Watch the two-cell block fall. / 2マスのブロックが落ちます。
- 15_console_grid_maze_probe.ddn · P가 목표 G 주위를 돌아요. / Follow P around the goal G. / Pが目標Gの周りを回ります。
