# Ddonilang v1.12.0

## What’s new

- After beginner chapter 14, try the ten-part waterkeeper story, 여울마을의 물길지기. On page 4 of chapter 1, choose Run and press → to open the gate. Guide water to the fields and grow a village.
- Play 벽돌 깨기 through to the end. The game now registers the first arrow key you press after selecting Run.
- English and Japanese bookshelves show brief explanations under Korean book titles.
- You can now resume more saved runs that use decimals read from text in a list in 채비. Tested examples include using a named value and mixing it with an integer, and nesting lists twice.

## How to fix your code

- Change `첫 점수 := 3.` to `첫점수 := 3.` to remove the space in the name. For multiplication, change `3 x 4 보여주기.` to `3 * 4 보여주기.`. Both errors stop execution.
- Opening source text and resuming a saved run are different. Keep the original and test a copy.

## Known issues · v1.12.0

- You can still open your programs and notebooks in a new version. You can’t resume a saved run in a different version. Your saved file stays unchanged. In the new version, run the program from the beginning.

- An older save may fail to resume if you changed a slider and the table did not record its value. You can still open the source.

- A standalone program with rational numbers in a list in 채비 may fail to reopen its saved state. Code saved in Semglim runs from the beginning.

- If you assign a decimal read from text to a variable that held an integer read from text, the program may stop before the comparison. Use a new variable for the decimal and compare that value instead.

- `ㄱ := (글="2") 숫자로.` `새값 := ("0.5") 숫자로.` `ㄴ := (글="2") 숫자로.` `(새값 < ㄴ) 보여주기.`

- A saved state may also fail to reopen when 채비 holds a list returned by 이동평균, 부딪힘 or 차분.

- If an integer grows beyond 2,147,483,647 during repeated steps, reopening a saved state or updating a list element may fail. Keep the source and run it from the beginning.

- Reading an outer value inside a function can incorrectly trigger a message about filtering. Pass the value through a parameter, as the v1.11 message advised.

- Inside 매마디, convert both numbers to rational numbers before comparing a number read from text with an integer such as 2 or an integer from 채비. For example, use (((셈) 나눔수로) > ((끝) 나눔수로)).


- Some saved runs fail to reopen. Examples include lists in 채비 with only directly written decimals or fractions, such as `차림[1.5, 2]` or `차림[1/2]`, or a fraction mixed with a decimal read from text. Appending, changing the length, changing another entry, or assigning two different values in one step can also prevent reopening. Start again from a copy of the source.
- After reopening a saved run, a fraction such as 1/2 reassigned at each step may appear as 0.5. The value is unchanged.

- After reopening a saved run, a decimal with a unit in a list may appear as a fraction. For example, `차림[293.65@K]` may appear as `차림[5873/20@K]`. The value is unchanged.
- On page 16 of 跳ねるボール, the same answer can appear as 9 on the web and 9/1 on Windows.
