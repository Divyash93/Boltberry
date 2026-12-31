# Boltberry

A very fast 2D game engine written in Rust, with its own fast and simple script language.
It is built so 3D can be added later.

Made by **Divyash**. The goal: the fastest game engine, with the fastest and easiest script language.

**Website: https://divyash93.github.io/Boltberry/** with a user guide, all script commands, every feature and
what comes next.

![The Boltberry editor](docs/pics/editor.webp)

## Download it

[Download Boltberry for Windows](https://github.com/Divyash93/Boltberry/releases/latest), unpack the whole
.zip and double-click `Boltberry.exe`. Windows may warn you, because the program is new and not signed: click
"More info", then "Run anyway".

## Build it yourself

You need [Rust](https://rustup.rs). Open a terminal in this folder.

Play Catch, a tiny game written in it. Move with the arrow keys or A and D,
catch the gold coins and stay away from the red rocks:

    cargo run --release -p bolt -- games/catch

Open the editor to change it, or to make your own game (see "The editor" below):

    cargo run --release -p bolt -- edit

While a game runs, open `games/catch/player.berry`, change a number and save. The game changes at once.

Make one .exe file out of a game, to give to friends. In the editor, "Build" at the top right does this and all of the following:

    cargo run --release -p bolt -- export games/catch

Or make a web page out of it. Everybody can play it from a link, without a download:

    python tools/make_web.py
    cargo run --release -p bolt -- web games/catch

The first line is only needed once, and after changes of the engine. It makes the player for browsers and says
what is missing for it.

Or make an app for Android phones:

    python tools/make_android.py
    cargo run --release -p bolt -- android games/hills

With the word `google` at the end, it makes the file for Google Play instead. Here too the first line is only needed once. It needs Android Studio and Java, and the web player from above. Making
apps with a finished Boltberry needs neither.

Watch 50,000 berries bounce, in 30 lines of script:

    cargo run --release -p bolt -- games/storm

Watch 50,000 moving sprites (close the window to stop):

    cargo run --release -p speedtest -- 50000

Run the full speed test, about 30 seconds (keep the window visible and do not use the computer):

    cargo run --release -p speedtest

The first run takes a few minutes because everything is being built. After that it is quick.
Extra words: `size=8` makes smaller sprites, `cutout` gives them hard edges, and `world=5` spreads them over
a world that is 5 screens wide and high.

Moving berries outside of the picture are not sent to the graphics card. With 1,000,000 of them in such a
world, one picture took 18.1 ms before and 8.5 ms now, on the laptop of the tests below. When all of them can be seen it
makes no difference.

## Speed so far

Measured 27 December 2026 on an Intel i7-8565U laptop with built-in Intel UHD 620 graphics.
Window 1280 x 720, sprites 16 x 16 pixels with soft edges, all moving and turning, screen sync off.
Two full runs. The laptop was also running other programs, so results move up and down.

| Moving sprites | Average FPS, run 1 | Average FPS, run 2 |
|---:|---:|---:|
| 10,000 | 656 | 433 |
| 50,000 | 212 | 148 |
| 100,000 | 116 | 78 |
| 250,000 | 40 | 32 |
| 500,000 | 22 | 18 |
| 1,000,000 | 12 | 7 |

Most of each frame is spent waiting for the graphics chip to paint pixels, not in our code.
With tiny 2 pixel sprites, 1,000,000 ran at 61 and 77 FPS in two shorter tests.

Whole script games, where every berry moves, turns and jumps back at the sides by its own `every frame` lines
(31 December 2026, same laptop and window, average of two rounds). All are on the screen:

| Berries | One kind | Spread over 50 kinds | With a picture animation |
|---:|---:|---:|---:|
| 10,000 | 694 FPS | 783 FPS | 786 FPS |
| 25,000 | 375 FPS | 428 FPS | 417 FPS |
| 50,000 | 208 FPS | 237 FPS | 204 FPS |
| 100,000 | 112 FPS | 132 FPS | 106 FPS |
| 250,000 | 50 FPS | 56 FPS | 42 FPS |

The rounds are up to a third apart, so small differences between the columns mean nothing. With 100,000 of one
kind, our own code takes about 1 ms of each frame, and the graphics chip 6 to 12 ms, more when it is hot. With
animations our own code takes 6 ms. A small game needs about 220 MB of memory, half of it for the graphics chip.

The same 100,000 berries in bigger pictures, middle of three rounds. They stay 16 pixels big, all can be seen, and
they are one draw call. The pictures were painted in memory and not shown, because the screen has only 1920 x 1080:

| Picture | FPS | Slowest 1% | Our code | Graphics chip | Graphics memory |
|---|---:|---:|---:|---:|---:|
| 1280 x 720 | 86 | 40 | 1.3 ms | 9.5 ms | 186 MB |
| 1920 x 1080 | 86 | 43 | 1.5 ms | 9.9 ms | 186 MB |
| 2560 x 1440 | 79 | 37 | 1.7 ms | 10.3 ms | 189 MB |
| 3840 x 2160 | 66 | 30 | 2.2 ms | 13.7 ms | 323 MB |

So a bigger picture alone costs little. What counts is how many pixels the berries paint: when they grow with the
picture, the graphics chip needs 8 ms at 1280 x 720, and 67 ms at 3840 x 2160.

The first table was measured before berries were added. Berries did not make drawing slower: 4.89 ms per
frame at 50,000 sprites, 4.86 ms before. Giving every value its own list then made moving 1,000,000
sprites about 19% faster (4.6 ms instead of 5.7 ms).

Finding every pair of touching berries, same laptop, one CPU core:

| Berries | Touching pairs | Time |
|---:|---:|---:|
| 1,000 | 981 | 0.04 ms |
| 10,000 | 9,961 | 0.6 ms |
| 50,000 | 49,942 | 2.9 ms |
| 100,000 | 99,929 | 6.3 ms |
| 250,000 | 250,824 | 17.9 ms |

A game at 60 FPS has 16.7 ms for each frame. Measure it yourself, about 5 seconds:

    cargo run --release -p boltberry --example touch_speed

Physics, same laptop, on all CPU cores. This is the usual (middle) time for one frame, middle of three
rounds. Things that lie still fall asleep and cost nearly nothing: those in the first column stand in
towers of ten. "Wild pile" is thrown on one big pile just now, which is the most work:

| Things that move | Boxes that stand still | Boxes that fall | Balls in a wild pile | Boxes in a wild pile |
|---:|---:|---:|---:|---:|
| 1,000 | 0.03 ms | 0.3 ms | 0.5 ms | 0.7 ms |
| 10,000 | 0.3 ms | 1.8 ms | 3.3 ms | 3.4 ms |
| 30,000 | 1.1 ms | 7.8 ms | 12.3 ms | 14.3 ms |

So 10,000 fit well into a game at 60 FPS, and 30,000 in a pile only just. When other programs are busy it can
take twice as long. All cores are used from 1,500 moving things on.

Things with `turns`, slopes, ropes and kinds that ignore each other are more work. So with them, all
cores are used from 400 moving things on. With `turns`, one frame takes:

| Things that roll and tip over | Boxes that stand still | Balls in a wild pile | Boxes in a wild pile |
|---:|---:|---:|---:|
| 1,000 | 0.06 ms | 0.8 ms | 1.2 ms |
| 10,000 | 0.4 ms | 6.2 ms | 8.5 ms |
| 30,000 | 1.7 ms | 24.9 ms | 34.8 ms |

A very big pile needs long until all of it sleeps: 20 seconds after 10,000 boxes with `turns` were thrown
on one pile, a frame still takes 9.1 ms. Without sleeping it was 12.2 ms.

A whole script game, where every ball also runs its own `every frame` lines (without drawing), takes
1.2 ms for each frame with 2,000 balls and 5.9 ms with 10,000. With one core it was 2.8 and 12.3 ms.

Measure it yourself, about half a minute:

    cargo run --release -p boltberry --example physics_speed

Particles, lights and screen effects, same laptop, window 1280 x 720, screen sync off. This is the
usual time for one whole frame, middle of four rounds:

| What is shown | Time | FPS |
|---|---:|---:|
| An empty window | 0.8 ms | 1210 |
| 100,000 particles, 8 pixels big | 3.1 ms | 327 |
| 20,000 particles, 24 pixels big | 3.9 ms | 257 |
| Darkness with 50 lights | 1.0 ms | 1051 |
| Vignette and scanlines | 0.8 ms | 1193 |
| All of light and color | 2.0 ms | 503 |
| The widest bloom | 1.6 ms | 633 |
| Sharpen | 1.9 ms | 517 |
| Noise | 2.3 ms | 443 |
| Round blur | 2.9 ms | 347 |
| Light, color, bloom, sharpen, noise and blur at once | 3.7 ms | 274 |

A game that uses none of them is as fast as before.

    cargo run --release -p boltberry --example effect_speed

States and lists in scripts, same laptop, without drawing, the middle of 200 to 400 frames:

| What a script does in each frame | Time |
|---|---:|
| 10,000 berries with a state machine of 3 states | 0.03 ms |
| 100,000 of them | 0.22 ms |
| `for each` over a list with 100,000 values, adding them up | 0.25 ms |
| `sum( )` of the same list | 0.09 ms |
| 100,000 berries that each read one value of a list | 0.07 ms |
| `shuffle` and `sort` 100,000 values | 3.6 ms |

    cargo test --release -p bolt -- --ignored --nocapture speed_of_states
    cargo test --release -p bolt -- --ignored --nocapture speed_of_lists

Not compared with other engines yet.

The editor with 10,000 berries in one scene and the list "In the scene" open, on the same laptop. The numbers are
our work for one picture, without waiting for the screen. For 60 pictures in a second it has to stay under 16.7 ms:

| | Before | Now |
|---|---|---|
| Moving the mouse, scrolling the list | 130 to 190 ms | 3 to 5 ms |
| Dragging one berry | 107 to 216 ms | 5 to 6 ms |
| Letting go of it, the one longest picture | 150 to 390 ms | 5 to 10 ms |
| All 10,000 are chosen, moving the mouse | 139 to 189 ms | 8 to 11 ms |
| Dragging all 10,000 | 190 to 400 ms | 8 to 12 ms |
| Letting go of all, the one longest picture | 470 to 500 ms | 11 to 17 ms |
| The automatic save after it | 7 to 20 ms more | not noticed any more |
| Starting to play | 0.46 to 0.85 s | 0.07 to 0.14 s |

The list asked for each berry if any other one is its child, which is 100 million questions for each picture. Now it
knows, and it only looks at the lines that can be seen. After moving a berry, only that line of the script and only
that berry change; nothing is read again. Many `make` lines in a row are a list that is read, and not machine code.
Ctrl+Z still takes 0.14 to 0.2 s in such a scene, because the whole game is put together again.

## The editor

Pick a game or make a new one:

    cargo run --release -p bolt -- edit

Or open one game right away:

    cargo run --release -p bolt -- games/catch edit

The first page is the home page. On the left are New game, Open folder, Import project
and the folder with your games.
In the middle you choose how to begin: an empty game, or a small game that works already and that you
can change. Below are your recent projects with a picture of each game. The search field finds one by
its name. You can also drop a game's folder into the window. The × on a project only takes it off the
list. It never deletes the game.

**Open folder** works on a game where it is. **Import project** copies a game into your games folder, from
a .zip file or from another folder, and the one it comes from stays as it is. You can also drop a .zip into
the window. It never writes over a game that you have: a second one gets a 2 behind its name. Programs in a
.zip are left out. Projects of other engines can not be opened, but their pictures and sounds can.

You never have to leave the window. The pages are always at the top left, and Play is in the middle:

- **Scene** shows the game. The berries are on the left. Click one, then click where it should be, or
  drag it there. The right side shows everything about what you chose. Parts that you do not need can
  be folded.
- **Script** shows the scripts, with colors. While you write, the game is tried again and again. A
  mistake turns red and says what is wrong. The buttons on the right add ready lines.
- **Draw** is a small pixel editor. **Animate** opens the timeline of the chosen berry, or the bones of a character.
- **Play** starts the game in the same window. Pause and Stop show up when the mouse is at the top. Esc
  comes back.

Good to know:

- **Build the finished game**: "Build" at the top right, or Ctrl+B. Choose Windows, web page, Android or Google Play, look at
  title, icon and version, and press Build. It also says what is still missing, like buttons for fingers.
- **Search everything**: press Ctrl+K and write what you want, like "gravity", "coin" or "jump". Enter
  goes there, and the setting lights up.
- **The scene** has rulers at the edges, a grid, and two lines through the middle of the world: red goes
  sideways, green goes up. The small row at its top left has the tools and the zoom.
- **The grid**: its button (G) hides the thin lines, and only the two lines through the middle stay. The
  magnet next to it (Shift+G) makes berries line up in steps of 10, 20 or 50, also without the lines.
- **Suggestions**: while you write a script, a list shows the words that fit, and what they do. Tab writes the first
  one, the arrow keys choose another one, and Ctrl+Space asks for the list. It also knows the names in your game.
- **Older versions**: the editor keeps the scripts of a game while you work. "Older versions" at the end of the
  Project settings shows them, and one click goes back. Pictures and sounds are not kept.
- **Settings of the editor**: the gear at the top right, or Ctrl+comma. How big everything is, how big the
  letters of the scripts are, if it starts with your last game, where your games are kept, the grid and the
  rulers, and all keys. They count for every game.
- **Your own keys**: in the settings under Keys, click a key and press the new one. If two things have the same
  key, it says so. "All as usual" brings the first ones back.
- **Tools**: Choose (Q), Move (W), Turn (E), Scale (R) and Shear (Y). Red handles go sideways, green ones go
  up and down, and the blue ring turns. The red arrows over and under a berry slant it. They change only the berries that you chose. With Shift they go
  in steps. Move, Turn, Scale and Shear work with many chosen berries at once.
- **The list on the left** sorts berries by itself: background, world, and on the screen. Find
  one by its name. The eye hides a berry while you build. In the game it is always there.
- **Choose many in the list**: Ctrl+click adds one, Shift+click takes everything in between. The right side then
  has buttons to group, hide, lock or delete all of them.
- **Your own groups**: choose berries in the list and press Ctrl+G, or the folder next to "Berries". Write a name for
  the group. You can also drag berries into it, many at once. A click folds it. With the right button you rename it, hide all
  of it, or remove only the group. In the script it is one line in each berry: `group "Enemies"`.
- **Parent and child**: "In the scene", in the list on the left, shows every berry that is placed. Drag one onto
  another one, and it sticks to it: it moves, turns and grows with it. Drag it onto the words "In the scene"
  and it is free again. Or use "Sticks to" on the right side. A lemon line in the scene shows who belongs together.
- **New berry**: the button at the bottom left. Or drop a .png file into the window.
- **At the bottom** are Files, Mistakes and Animation. Drag a picture from Files into the scene and it is
  a berry. Drag a sound there and it plays from the start. A click plays it once.
- **Tabs can be pulled out**, for example to a second screen. Switch on *Pull out tabs* in the settings of the
  editor (`Ctrl`+`,`). Then drag Berries, Settings, Files, Mistakes, Animation or States out into its own window.
  Drag its tab back into the big window, or close its window, to put it back. Switched off, all stay in place.
- **Right click** a berry to open its script, bring it to the front, copy, hide or remove it.
- **More room**: drag the edges of the sides. Tab hides them, and shows them again.
- **+ Add something**: on the right side of a berry. A light, a trail, or something to do: one click
  writes a script for you, like "Move with keys", "Follow ...", "Collect ..." or "Shoot ...". Look at the
  script afterwards to learn how it works.
- **This one or every one**: click a berry in the scene, and "Only this one" changes just that berry: its
  position, rotation, pivot, scale and shear under Transform, and its own values. The chain next to Scale keeps both
  sides together. The rest changes every berry of that kind.
- **Numbers**: drag a number sideways to change it, or click it to write. × takes a value away again.
- **Colors**: click a color to open the picker, or write it like F25C54.
- **Animations**: choose a picture that has all frames in it, then say how many are side by side.
- **Physics**: on the right side you choose if a berry is solid, a platform or falls, and its shape:
  round, box or capsule.
- **Pivot**: choose the tool Turn (E) and drag the dot in the middle to the point that the berry should turn around.
  It jumps to sides and corners, and with Shift it goes anywhere. The nine small dots next to "Pivot" under
  Transform do the same with one click.
- **Levels**: other engines call them scenes. They are at the top of the list on the left. Choose which one you see, or press + for a
  new one. Its name and its place are in "Project settings".
- **Characters with bones**: choose a berry, then "+ Add something" and "Walking person" for a ready person
  that can stand, walk and jump, or "Own bones" to draw your own. "Animate" at the top opens the
  page for it. Under **Build** you drag new bones (+ Bone) and put pictures on them. Under **Move** you
  choose a time below and turn the bones: each change is a key at this time. Drag a bone to turn it,
  its start to move it, and its end to pull it: the bone before it helps, like in an arm. "End like
  start" makes an animation that can play again and again. Everything is saved as an `.ost` file. For
  soft skin, faces and much more, open the same file in
  [Osteon 2D](https://github.com/Divyash93/Osteon2D/releases/latest). It is free.
- **Draw**: the button on the right opens a small pixel editor for the picture of a berry, or makes a new
  picture. It has a pencil, eraser, fill, line, rectangle, colour picker, selecting and a mirror. Below are
  all frames: add, copy or delete them, and make clips like "run" out of them, with their speed. The onion
  button shows the frame before. The picture is saved by itself.
- **Tiles**: the button at the top left of the scene (T) opens the painter. Choose a berry as a tile, then paint with the
  brush, a rectangle or fill. One stroke is one step for Ctrl+Z.
- **Pieces**: what many berries share. Make one at the bottom left, or make one out of a berry on the
  right side. Then click it in every berry that should use it.
- **Project settings**: at the top of the left side. Everything about this one game: its title, size and
  colors, the camera, keys, screen effects and music. Under "Window and game file" you choose if it begins
  as a window or on the whole screen, if the mouse can be seen, how many pictures it shows each second at most,
  and the icon, version and author of the
  finished .exe. F11 switches the whole screen on and off.
- **More cameras**: "Two players" and "Small map" in "Project settings" make berries that show what a camera of their
  own sees. On the right side you choose whom it follows and how close it is.
- **Keys and fonts**: in "Project settings" you give keys a name, like jump, and choose the font of all texts.
  Drop a .ttf or .otf file into the window first.
- **Light and effects**: on the right side of a berry you choose its light, what it leaves behind and its
  shader. Your own particles are in "Project settings".
- **Screen effects**: in "Project settings", in groups that open: Light, Bloom, Color, Details, Vignette, Round
  blur and Old screen. Drag a slider and the scene shows it at once. The small cross puts one number back,
  "Reset" a whole group. "Show them in the scene" can be switched off, so the scene stays plain while you build.
- **Go back in time**: press F6 while you play. The game stands still, and a bar at the top shows the last minute.
  Drag it back to before a jump, change a number in the script next to the game, and the same keys are
  played again. The grey line is the way the player went first, the green line is the way now. "Again"
  shows it as it happens, and "Go on" lets you play from that moment.
- **Why?**: click a berry in a held game. Below the script you see what changed each of its values last:
  the line of the script, or the physics, and how long ago. Click the line to open it, or the time to go
  there. Without a berry you see which ones were removed just now, and by which line.
- **Music**: drop an .mp3, .ogg or .wav file into the window, then choose it in "Project settings".
- **Volume**: also in "Project settings", for music, for all sounds, and for your own groups, like voices.
- **What takes the time?** F3 while you play lists the slowest things of your game: which berry's script, physics, animations
  or texts, and how many milliseconds each one takes.
- **If it ever crashes**: your scripts are saved safely, and a report is in the settings under About. It stays on your computer.

| Do this | And this happens |
|---|---|
| Drag a berry | Moves it. It holds on to the sides and middles of others; hold Ctrl to stop that. Hold Shift for steps of 20, or switch on the magnet (Shift+G) |
| Q, W, E, R, Y | Choose, move, turn, scale, shear. All these keys can be changed in the settings |
| T, G, F | Paint tiles, show or hide the grid, look at the chosen berry |
| Ctrl+B | Build the finished game |
| Ctrl+K | Search everything |
| Tab | Hide both sides, or show them |
| Right click | A menu for this berry or place |
| Drag a box, Ctrl+click, Shift+click, Ctrl+A | Chooses many, or all. In the list, Shift takes everything in between |
| Ctrl+G | Puts the chosen berries into a group |
| Arrow keys | Move by 1, with Shift by 10 |
| Delete, Ctrl+D | Removes, makes a second one |
| Ctrl+C, Ctrl+X, Ctrl+V | Copies berries, also into another level |
| Space, Delete | While the timeline is open: plays or stops it, removes the chosen key |
| Ctrl+Z, Ctrl+Y | Undo, and do it again. Works for everything |
| Mouse wheel, right drag, Home | Closer, look around, back to normal |
| F5, Esc | Play, back to the editor |
| F3 | While playing: how fast the game is, what takes the time, and all its values, live. Point at a berry to see its values |
| F6 | While playing: stops the time, to go back and to change the script. Once more goes on |
| F7, arrow keys | While the time stands still: go on by one picture, or back and forth. With Shift by 10 |

Everything the editor does is written into the game's own scripts, and saved by itself. You can edit
the scripts in another program at the same time: the editor shows your changes. If a change would
break the game, the editor says why and leaves everything as it was. Berries that code makes, for
example with `repeat` or `random`, only show when you play.

## The script language

A game is a folder with `.berry` files (older ones that end in `.bolt` work too). This is a whole coin:

    berry Coin
      picture "coin.png"
      size 32
      fall = 200

      every frame
        y -= fall * dt
        if y < -360
          remove me

Everything in a game is a berry: the player, a coin, a rock. The middle of the screen is
x 0, y 0, and y goes up. Lines that belong together start further to the right.

| Write | What it does |
|---|---|
| `game` | Settings (`title "My game"`, `size 960 640`, `background 28 26 38`) and values everyone can use, like `score = 0` |
| `berry Coin` | A new kind of berry |
| `picture ball`, `color 255 205 60`, `size 32`, `layer 2` | How it looks, and what is in front. `picture square` works too |
| `reach 14`, `box 40 60`, `capsule 30 60` | The shape that touches others: a circle, a box or a capsule. See "Walls and physics" |
| `picture "coin.png"` | Your own picture from the game folder. Leave out `size` to use its real size. `size 48` makes the longer side 48, and `size 60 20` stretches it. `color` tints it |
| `stands` | Whoever is lower on the screen is in front, so a player can walk behind one tree and in front of another. Write it in every berry that should take part. The feet are at its lower edge. `stands 20` puts them 20 below its middle |
| `corners 12` | For boxes and buttons: the corners of the picture keep their size, and only the middle is stretched. `corners 4 to 12` shows 4 pixels of the picture 12 big, and `corners 12 20` is for corners that are not square |
| `frames 6` | An animation: the picture has 6 frames side by side. `frames 6 4` has 4 lines of them. Then you can also change `animate = 10` (frames per second), `frame`, `row` (which line) and `flip = 1` (look the other way) |
| `pixels sharp` | Under `game`: keeps pixel art sharp instead of smooth |
| `window full` | Under `game`: how it begins. `full` is the whole screen, `big` a window as big as possible, `fixed` one that stays as big as the game, and `normal` one that the player can change. F11 always switches the whole screen |
| `pointer off` | Under `game`: hides the mouse over the game |
| `pace 60` | Under `game`: at most 60 pictures each second, to save battery. Without it there are as many as the screen shows. Always use `dt` for moving, then the game is equally fast on every screen |
| `icon "logo.png"`, `version "1.0"`, `author "Ada"` | Under `game`: the picture of the finished game, and what Windows shows in its properties. Without `icon`, a file called `icon.png` is taken |
| `bones "hero.ost"` | A character that moves with bones, made in the editor (see "Characters with bones"), with [Osteon 2D](https://github.com/Divyash93/Osteon2D/releases/latest) (free) or exported as Spine JSON. `animate "walk"` plays an animation again and again, `animate "jump" once` plays it one time and then goes back. `busy` is 1 as long as that takes. `flip = 1` looks the other way, `animate = 2` is twice as fast, and `skin "red"` chooses the clothes |
| `video "intro.mp4"` | A berry that shows a video, with its sound. `loop = 1` plays it again and again, `playing = 0` stops it for a while, `volume = 0.5` makes it quieter, and `ended` is 1 when it is over |
| `text "Score {score}"` | A berry that is a text instead of a picture. `{ }` always shows the newest value. `size 32` is its height, and `align left` or `align right` choose which end is at `x` |
| `font "round.ttf"` | The letters of this text, from a .ttf or .otf file in the game folder. Under `game` it is for all texts. If a letter is missing in it, the built in font helps out |
| `speed = 5` | A value that every berry of this kind has. All have `x`, `y` and `angle` (in degrees) |
| `start` | Runs once, for the game or for each new berry |
| `every frame`, `every 0.5 seconds` | Runs again and again |
| `touch Coin` | Runs when this berry touches a Coin. `other` is that coin: `other.speed = 0` |
| `if`, `else if`, `else`, `repeat 10` | Choices and repeats |
| `let far = x * 2` | A helper value, only for the lines around it |
| `make Coin at 100, -50` | Makes a berry at x 100, y -50. Set other values on the lines below: `speed = 5` |
| `remove me`, `remove other`, `remove all Coin` | Takes berries away |
| `play coin` | Plays a ready made sound: `coin` `jump` `hit` `shoot` `explode` `pop` `click` `win` `lose` |
| `play "my.wav"` | Plays your own sound file from the game folder: .wav, .mp3 or .ogg |
| `play music "song.mp3" volume 0.5`, `stop music` | Music, again and again until you stop it or start another song |
| `play coin volume 0.5 pitch 1.2` | Quieter and higher |
| `music.volume 0.5`, `sound.volume 0.8` | Under `game`: how loud all music and all sounds are. 0 is silent, 1 is normal. In scripts you change it like a value: `music.volume = 0`, `glide sound.volume to 0 in 1`. `slider music.volume 0 to 1` lets the player choose, and `save music.volume` keeps that |
| `voices.volume 1`, `play "hello.wav" in voices` | Your own group of sounds with its own volume. Choose any name |
| `show "Score {score}"` | Shows text in the window title |
| `Player.x` | Reads a value of the first Player |
| `key left`, `pressed space` | Is the key down? Did it go down just now? `mouse` and `rightmouse` are the mouse buttons: `pressed mouse` |
| `stick.x`, `stick.y`, `stick2.x`, `trigger.left` | Where the sticks and triggers of a gamepad are, from -1 to 1. Its buttons are `key padA`, `padB`, `padX`, `padY`, `padL1`, `padR1`, `padL2`, `padR2`, `padStart`, `padBack`. Its arrows, A and Start also count as the arrow keys, space and enter, so games for the keyboard work at once |
| `dt`, `time`, `width`, `height` | Seconds since the last frame, seconds since the start, size of the game |
| `random(1, 6)`, `clamp(x, 0, 9)`, `distance(x1, y1, x2, y2)`, `count(Coin)` | Also `min` `max` `abs` `sign` `sqrt` `floor` `ceil` `round` `sin` `cos` (degrees) |
| `toward(x, y, mouse.x, mouse.y)` | Into which direction it is from the first point to the second, in degrees: `angle = toward(x, y, mouse.x, mouse.y)` looks to the mouse |
| `time.speed = 0.3` | Slow motion for the whole game. 1 is as usual, 2 is twice as fast. `dt`, `time` and `every 1 seconds` go slower with it |
| `line to 100, 50 color 255 60 60 thick 4` | A line for this one picture, like a laser. It begins at the berry, or somewhere else: `line from 0, 0 to 100, 50`. Say it in every frame |
| `ray(x, y, x + 200, y, Wall)` | How far it is from the first point to the first Wall on the way to the second point. If nothing is in the way, it is the whole length, here 200. More kinds: `ray(x, y, x + 200, y, Wall, Crate)` |
| `# words` | A note that the game ignores |

A score on the screen is a berry with a text. Make it once under the game's `start` with `make Score`:

    berry Score
      text "Score {score}"
      align left
      size 36
      layer 10
      x = -460
      y = 290

Pictures are .png files. Save a changed picture while the game runs, and the game shows it at once.

Texts can move and be removed like every berry. See the "+1" in `games/catch/texts.berry`.
When you change the game's own `start` and save, the game starts again. Other changes keep it going.

### Scale, rotation and shear

Every berry can be bigger, turned or slanted on its own. Its picture, its text and the shape that it touches
with all change together:

    game
      start
        make Rock at -200, 0
        make Rock at 200, 0
          scale = 2
          angle = 15

    berry Rock
      picture square
      size 60
      solid
      every frame
        if clicked
          glide scale to 1.5 in 0.2 spring

| Write | What it does |
|---|---|
| `scale = 2` | Twice as big. 0.5 is half as big |
| `scalex = 2`, `scaley = 0.5` | Only wider, or only higher. -1 is a mirror |
| `shear = 20` | Leans to the right, in degrees. -20 leans to the left |
| `angle = 45` | Turned to the left, in degrees |

`size` is for every berry of a kind and stays the same while the game runs. `scale` is for one berry and can always change.
Berries that never use these words cost nothing extra.

### Pivot

A berry turns and grows around its middle. With `pivot` you choose another point, like the hinge of a door or the
handle of a sword:

    game
      start
        make Door at -80, 0

    berry Door
      picture square
      size 20 120
      pivot bottom
      every frame
        if clicked
          glide angle to 90 in 0.5

| Write | What it does |
|---|---|
| `pivot left` | Every berry of this kind turns around its left side. Also: `right`, `top`, `bottom`, `center` |
| `pivot bottom left` | Around a corner |
| `pivot -20 5` | Around a point, seen from the middle: 20 to the left and 5 up |
| `pivotx = -20`, `pivoty = 5` | The same for one berry, or while the game runs |

The place of the berry is its pivot: `make Door at -80, 0` puts the lower end of this door there, and `x` and `y` are
that point. The places of its children are seen from there too. With `physics` and `turns`, things that tip over
still turn around their middle. To hang something on a hinge that others can push, use `tie to Hook hinge`.

### Parent and child

A berry can stick to another one, its parent. Then it moves, turns and grows with it, like a hat on a head. Put
its `make` inside of the other one:

    game
      start
        make Player at 0, 0
          make Hat at 0, 30
          make Sword at 25, 0
            angle = 20

    berry Player
      health = 10
      every frame
        if key right
          x += 200 * dt
          scalex = 1
        if key left
          x -= 200 * dt
          scalex = -1

    berry Hat
      size 20

    berry Sword
      picture square
      size 30 6
      every frame
        if parent
          if parent.health < 1
            unstick

Inside of a `make`, the place is counted from the parent: `0, 30` is 30 above the Player. Everywhere else, `x`
and `y` are the place in the world, also for a child. A child can still move by itself, then it walks around
on its parent. With `scalex = -1` the parent turns around with everything on it. `flip` turns only its own picture.

| Write | What it does |
|---|---|
| `make Hat at 0, 30` inside of a `make` | The Hat sticks to the berry above it. A child can have children too |
| `stick to other` | Under `touch`: it sticks to what it touches, and stays where it is |
| `stick to Player` | It sticks to the nearest Player. Under a `make`, the new berry sticks |
| `stick to me` | Under a `make`: the new berry sticks to the one that makes it |
| `unstick`, `unstick other` | It goes its own way again |
| `parent` | 1 as long as it has a parent. For questions, like `if parent` |
| `parent.health` | A value of its parent, for example for a health bar. A child can read it, but not change it |

When the parent is removed, its children go too. Write `unstick` before, if one should stay. A berry with
`physics` does not fall and pushes nobody as long as it sticks to another one. When it is let go, it flies on as fast as
it was carried.

In the editor: choose a berry, press the button at "Sticks to" on the right side, and click its parent. Or drag it
onto its parent in the list "In the scene" on the left.

### Walls and physics

One word makes a berry solid, and one word lets it fall. This is a small jump and run game:

    game
      camera Player
      world 3000 640

      start
        make Player at 0, 0
        make Ground at 0, -200
        make Crate at 120, 0

    berry Player
      capsule 30 60
      size 30 60
      physics
      friction 0

      every frame
        vx = 0
        if key left
          vx = -250
        if key right
          vx = 250
        if pressed space and ground
          vy = 500
          play jump

    berry Ground
      picture square
      size 900 40
      solid

    berry Crate
      picture square
      size 40
      physics
      bounce 0.2
      weight 0.5

| Write | What it does |
|---|---|
| `solid` | A wall or a floor. Nothing goes through it, and nothing can push it. If the script moves it, it takes along what stands on it |
| `platform` | Solid only from above, so you can jump through it from below |
| `physics` | It falls, is pushed by others and stops at walls |
| `vx`, `vy` | The speed of a berry with physics. Change them to make it run and jump |
| `ground` | 1 while a berry with physics stands on something, and 0 in the air |
| `box 40 60` | Touches with a box: 40 wide, 60 high |
| `capsule 30 60` | A box with round ends. The best shape for a player, because it does not get stuck at edges |
| `chase Player` | It finds its way to the Player, around everything solid. How fast: `speed = 90`. Seen from above, with physics, also write `gravity 0` |
| `shape -20 -20, 20 -20, 0 30` | Touches with your own shape. Write its corners one after the other, seen from the middle: x and y |
| `reach 20` | Touches with a circle that goes 20 out from the middle |
| `bounce 0.5` | 0 stops when it lands, 1 jumps back as fast as it came |
| `friction 0.5` | 0 slides like on ice. The smoother one of two decides |
| `weight 2` | Heavier ones push lighter ones away |
| `gravity 0.5` | For a berry: falls half as fast, and 0 floats. Under `game`: how strong it is for all, normally `gravity 900` |
| `turns` | With `physics`: it tips over, rolls and spins. `spin` is how fast, in degrees per second. Without `physics`: its shape turns with `angle` |
| `ignore Coin` | They do not push each other, but `touch Coin` still works. `ignore me`: all of its own kind |
| `tie to Hook rope 80` | Ties it to the nearest Hook. They are never more than 80 apart. See "Ropes and hinges" |

Without a shape in the script, a berry with `solid` or `physics` is a box as big as its picture, and
`picture ball` is a circle. `touch Ground` also works for berries that only stand next to each other.

Without `turns`, a berry with physics stays upright: `angle` turns only its picture. That is right for
players, and it is faster. Walls and platforms stand like their `angle`, so this is a slope:

      make Ground at 300, -200
        angle = 20

Things with physics that lie still for half a second fall asleep. Then they cost nearly nothing, and
piles stay calm. You do not have to do anything for it: they wake up by themselves when something comes
near, when what they lie on goes away, or when a script changes them. Things with `gravity 0`, things on
ropes and things that a script lets walk never sleep.

### Ropes and hinges

A berry with `physics` can be tied to another berry:

    berry Lamp
      picture ball
      size 30
      physics
      start
        tie to Hook rope 80

    berry Hook
      picture ball
      size 12

| Write | What it does |
|---|---|
| `tie to Hook rope 80` | A rope: never more than 80 apart, but closer is fine |
| `tie to Hook rod 80` | A stiff rod: always 80 apart |
| `tie to Hook spring 80 strength 2` | A spring: it pulls and pushes until they are 80 apart. More `strength` is stiffer |
| `tie to Hook hinge` | They hang together at one point and can turn there. Choose the point with `hinge at x, y + 20`. It turns only so far with `hinge from -45 to 45`, in degrees counted from now |
| `tie to Hook slide 90` | It moves only along a line, here up and down, and does not turn. 0 is to the side. How far: `slide 90 from 0 to 200`. For lifts and doors |
| `tie to Hook weld` | Both are like one thing, until it breaks: `weld breaks 5` |
| `tie to other rope` | Under `touch`: ties it to what it touches. Without a number, the rope is as long as they are apart now |
| `tied` | With how many others it is tied now. 0 after its rope broke |
| `untie`, `untie other` | Cuts all its ropes and hinges, or only those to the other one |

Under `make`, the new berry is the one that is tied: `tie to me` ties it to the berry that makes it, and
`tie to last` to the one that was made before it. This makes a chain:

    start
      repeat 8
        make Link at 0, 200
          tie to last rod 20

If one of two is removed, the rope is gone too.

After the length you can write how it looks, and how much it holds:

    berry Lamp
      size 30
      physics
      start
        tie to Hook rope 80 color 170 130 90 thick 5 breaks 3

    berry Hook
      size 12

| Write | What it does |
|---|---|
| `color 170 130 90` | Now everybody sees it: a rope hangs down when it is loose, a rod is straight, a spring has its turns. A hinge is not drawn |
| `thick 5` | How thick it is. Without it, 4 |
| `breaks 3` | It breaks when it has to carry more than 3 berries with a weight of 1. A berry that falls into the rope pulls much harder than one that hangs. Also for rods, springs and hinges |

### Motors

A wheel with a `motor` turns by itself on its hinge, and drives a car:

    game
      start
        make Ground at 0, -150
        make Car at 0, 0
        make Wheel at -30, -22
          tie to Car hinge at -30, -22
        make Wheel at 30, -22
          tie to Car hinge at 30, -22

    berry Ground
      picture square
      size 900 40
      solid

    berry Car
      picture square
      size 90 24
      physics
      turns
      ignore Wheel

    berry Wheel
      picture ball
      size 28
      physics
      turns
      motor 0
      every frame
        motor = 0
        if key right
          motor = -700
        if key left
          motor = 700

| Write | What it does |
|---|---|
| `motor 360` | So many degrees each second. More than 0 turns to the left, so a wheel that drives to the right needs less than 0 |
| `power 2` | How strong the motor is. Without it, 1. `power = 0` lets the wheel roll freely, and `motor = 0` is a brake |

It needs `physics`, `turns` and a `hinge`. Doors, windmills and moving bridges work in the same way.

### Wind, magnets and doors

A fan that blows things up, a magnet, and a door that opens:

    game
      start
        make Fan at -200, -100
        make Ball at -200, 0
        make Magnet at 100, 0
        make Ball at 200, 0
        make Door at 0, -250

    berry Fan
      size 120 300
      color 172 224 60 40
      wind 1200 90

    berry Magnet
      size 30
      magnet 2500 220

    berry Ball
      size 20
      physics

    berry Door
      picture square
      size 900 20
      box 900 20
      solid
      every frame
        if pressed space
          solid = not solid
          opacity = 0.3 + solid * 0.7

| Write | What it does |
|---|---|
| `wind 1200 90` | Everything with `physics` in its box is blown to there: 0 is right, 90 is up. The wind turns with the berry. Falling is 900, so more than that lifts things. Scripts change how strong it is with `wind = 0` |
| `magnet 2500 220` | Pulls everything with `physics` that is not farther away than 220, more strongly when it is near. Less than 0 pushes away. Scripts change it with `magnet = 0` |
| `solid = 0` | Switches the body of a berry off, and `solid = 1` on again. Others go through it, and something with `physics` does not fall any more. `touch` still works |

Heavy things are moved less. Berries that have `ignore Fan` do not feel it.

### Mouse

    berry Button
      text "Play"
      fixed

      every frame
        if clicked
          play click

    berry Star
      every frame
        x = mouse.x
        y = mouse.y

| Write | What it does |
|---|---|
| `mouse.x`, `mouse.y`, `mouse.wheel` | Where the mouse is in the game, and how far its wheel was turned |
| `over`, `clicked` | Is the mouse over this berry? Was this berry clicked just now? |
| `key mouse`, `pressed mouse`, `pressed rightmouse` | The mouse buttons, anywhere |

### Camera

| Write | What it does |
|---|---|
| `camera Player` | Under `game`: the camera follows the Player smoothly. `camera Player Enemy` looks between both |
| `camera.speed 3` | How fast it follows. 8 is normal, less is softer |
| `camera.room 200 120` | The Player can walk in a place this big before the camera moves |
| `camera.ahead 0.4` | It looks to where the Player will be in 0.4 seconds |
| `camera.offset 0 80` | It looks a little higher than the Player |
| `camera.fit 100` | It goes away until all that it follows is in the picture, with 100 around them |
| `camera.screens 960 640` | It shows one screen, and moves on when the Player walks into the next one |
| `world 3000 640` | Under `game`: how big the world is. The camera shows nothing outside of it |
| `camera.x`, `camera.y`, `camera.zoom` | Move the camera yourself. `camera.zoom = 2` is twice as close |
| `camera.angle = 20` | Turns the camera |
| `glide camera.zoom to 2 in 0.5` | Goes closer softly. It works with `x`, `y` and `angle` too, and with every value of the game, like `glide blur to 0 in 1` |
| `fixed` | This berry stays at its place on the screen, like a score |
| `clear` | The screen effects do not change this berry. A score stays sharp when everything else is blurred |

### More cameras

A camera can also be a berry. With the line `camera Player`, a berry shows what a camera sees that follows the Player.
Two of them make a game for two players on one screen:

    game
      title "Two players"
      world 3000 540
      start
        make One at -300, 0
        make Two at 300, 0
        make Left
        make Right
        make Map at 0, 230
        make Mark

    berry One
      size 60
      color 120 200 255
      every frame
        x += (key d - key a) * 300 * dt

    berry Two
      size 60
      color 255 120 90
      every frame
        x += (key right - key left) * 300 * dt

    berry Left
      camera One
      fills left

    berry Right
      camera Two
      fills right

    berry Map
      camera world
      fixed top
      size 300 54
      round 8
      color 205 215 230

    berry Mark
      picture square
      color 196 240 66
      size 40 200
      seen Map
      every frame
        x = One.x

| Write | What it does |
|---|---|
| `camera Player` | In a berry: it shows what a camera sees that follows the Player. `camera One Two` looks between both |
| `camera world` | It shows the whole world, like a small map. `world 3000 540` under `game` says how big that is |
| `camera 500 0` | Its camera stands still and looks at this place |
| `fills left` | It fills the left half of the window, however big that is. Also `right`, `top`, `bottom`, `topleft`, `topright`, `bottomleft`, `bottomright` and `all` |
| `camera.zoom 0.5` | How close its camera is. 1 is like the game, 0.5 shows twice as much |
| `camera.speed`, `camera.room`, `camera.ahead` | They work like under `game`. So do `camera.offset`, `camera.fit`, `camera.screens` and `camera.angle 90` |
| `camera.hides Cloud Tree` | This camera does not show these berries |
| `camera.shows Wall Player` | This camera shows only these |
| `seen Map` | In any other berry: only the camera of the berry Map shows it, like a mark on the map |
| `camera.x = 200` | In the script of such a berry, `camera.x`, `camera.y`, `camera.zoom` and `camera.angle` are its own camera. Everywhere else they are the one of the game |

Such a berry is like any other: it has a `size`, it can be hidden, moved, turned and `round`. With `fixed` it stays on the
screen, and without it, it is a television in the world. The mouse points at what one sees there. Cameras do not show
`fixed` berries or other cameras. Each one draws the world once more, so a small one costs less than a big one.

### Backgrounds

Things that are far away move slower than things that are near. That makes a flat game look deep:

    berry Hills
      picture "hills.png"
      parallax 0.3
      endless
      layer -5

| Write | What it does |
|---|---|
| `parallax 0.3` | It moves only 0.3 as much as the world when the camera moves. 0 stands still, like the sun. More than 1 is in front of everything |
| `parallax 0.3 1` | To the sides like above, but up and down like the world |
| `endless` | It is there again and again, to the left and right, as wide as the picture is |
| `endless 1200` | The same, but the next one comes after 1200. With `endless 1200 800` also up and down |

An endless layer is one berry, or a few, however far the player walks. In the editor these are under "Body".
Such a layer is only there to look at, so it can not be solid. `games/hills` shows all of this:

    cargo run --release -p bolt -- games/hills

### Particles, light and screen effects

    game
      dark 0.8
      vignette

    berry Lamp
      light 200 255 180 80

    berry Rocket
      stream smoke

      touch Lamp
        burst explosion
        shake 12
        remove me

    effect Boom
      amount 60
      life 0.4 to 0.9
      speed 60 to 300
      size 14 to 2
      color 255 210 90 to 255 80 20
      glow

| Write | What it does |
|---|---|
| `burst sparks` | Particles where the berry is. Ready made: `sparks` `explosion` `smoke` `fire` `dust` `magic` |
| `burst sparks 50 at 100, 0 color 255 0 0` | How many, where, and in which colour. `direction 90` lets them fly up |
| `stream smoke` | This berry leaves smoke behind. `stream = 0` stops it, `stream = 2` makes twice as much |
| `effect Boom` | Your own particles, for `burst Boom`. Called `effect fire`, it begins as the ready made fire, so you only write what is different |
| `amount`, `life`, `speed`, `size`, `color` | In an `effect`: how many, seconds, how fast, how big and which colour. `size 14 to 2` is from first to last |
| `direction`, `spread`, `gravity`, `slow`, `spin`, `glow`, `picture`, `layer`, `fixed` | Also in an `effect`: where they fly to and how wide, how they fall, how the air stops them, turning, colours that add up |
| `light 200` | This berry shines 200 far. `light 200 255 180 80` has a colour, `bright 2` is stronger. Scripts can change `light` and `bright` |
| `cone 60` | The light goes only in one direction and is 60 degrees wide, like a torch or a street lamp |
| `aim -90` | Where the `cone` shines to: 0 is right, 90 is up, -90 is down. It also turns with the `angle` of the berry. Scripts can change both: `aim += 90 * dt` |
| `dark 0.8` | Under `game`: how dark it is without a light. `fixed` berries in front of the world stay bright |
| `exposure`, `brightness`, `contrast`, `shadows`, `highlights` | Under `game`: the light of the whole picture. `exposure 1` is twice as much light, `shadows 0.3` makes only the dark parts brighter |
| `bloom 1` | Bright things shine. Also `bloom.threshold` `bloom.softness` `bloom.size` and `bloom.color 80 160 255`. The old word `glow` means the same |
| `temperature`, `tint 0.2`, `vibrance`, `saturation`, `grey` | Cold or warm, green or pink, more colour where there is little, more or less of all colours, no colours |
| `shadows.color 40 90 220`, `shadows.strength 0.3` | A colour only for the dark parts. Also `midtones.` and `highlights.` |
| `sharpen 1`, `noise 0.2` | Clear edges, and dots like in an old film. Also `sharpen.size` `noise.size`, and `noise.still` for dots that do not move |
| `vignette 0.8` | Dark corners. Also `vignette.size` `vignette.softness` `vignette.roundness` `vignette.color 0 0 0`, and `vignette.x` `vignette.y` for the clear middle |
| `blur 8` | Everything around a sharp middle is blurred. Also `blur.size` `blur.softness` `blur.roundness` `blur.x` `blur.y` |
| `scanlines`, `blocky 4` | Lines like an old television, big pixels |
| `dark = 0.5`, `grey += dt`, `blur.x = x` | All of them are values that every script can change while the game runs. A colour is `bloom.red`, `bloom.green` and `bloom.blue` |
| `tint 160 170 255` | Under `game`, with three numbers: the colour of the daylight |
| `shake 12`, `shake on`, `shake off` | Shakes the camera |
| `flash 0.2 seconds`, `fade out 1 seconds`, `fade in 1 seconds` | A bright flash, and to black and back. With another colour: `flash color 255 0 0` |

### Shadows, relief, water and trails

    game
      background 110 110 140
      dark 0.8
      start
        make Lamp at -200, 100
        make Pillar at 0, 60
        make Lake at 0, -200
        make Star at 100, 200

    berry Lamp
      size 20
      light 400 255 200 120

    berry Pillar
      size 50
      shadow
      relief

    berry Lake
      size 960 200
      water
      layer 5

    berry Star
      size 14
      trail 0.5 200 246 78
      every frame
        x += 200 * dt

| Write | What it does |
|---|---|
| `shadow` | Lamps can not shine through this berry. `shadow 0.5` stops half of the light, like coloured glass. A door that opens writes `shadow = 0` |
| `sun 0.5` | Under `game`: every berry with a `shadow` throws one, all in the same direction. The number is how dark they are, from 0 to 1 |
| `sun.angle 120`, `sun.length 80` | Where the sun stands (0 is right, 90 is above, 180 is left), and how long the shadows are. For an evening: `sun.angle += dt` |
| `relief` | Lamps shine on the picture from one side, so stones and edges look round. It is made from the picture itself. `relief 2` is stronger, and `relief -1` turns it inside out |
| `relief "wall-normal.png"` | Your own normal map, as big as the picture. Green is up |
| `water` | A lake seen from the side: waves, a mirror of what is above, and rings when a berry with physics falls in. `size 960 200` is how big it is |
| `water from above` | A pond or a river in a game that is seen from above |
| `waves 5`, `reflect 0.5`, `flow 15` | For water: how high the waves are, how much it mirrors, and how fast it flows. Scripts can change all three |
| `swims` | For a berry with `physics`: water lifts it, slows it down and takes it along. `swims 2` is the usual: half of it is out of the water. `swims 4` lies higher, and less than 1 sinks slowly |
| `wet` | For a berry that swims: how much of it is in the water, from 0 to 1. A player swims up with `if wet > 0 and key up` |
| `trail 0.4` | A smooth line behind the berry that is gone after 0.4 seconds. `trail 0.4 255 180 80` has its own colour, and `trail = 0` stops it |
| `thick 12` | How wide the trail is at the berry. Without it, a bit less than the berry |

Shadows and relief need a `light` and `dark` in the game, or the `sun`. A lamp also shines into the shadows of the sun.
With `turns` too, a boat rides on the waves and a plank lies down flat. Water shows and mirrors only what is on the layers
behind it, so give it a high `layer`. The fourth number of its colour says how clear it is: `color 40 120 190 130`.

What it costs on the same laptop, in a window as big as the screen (1920 x 1009): a lake over the lower part of the picture
about 2.6 ms of each frame, and shadows and relief on almost everything about 2 ms. Working out the shadows of
1,000 shapes for 16 lamps takes 0.3 ms:

    cargo test --release -p boltberry --lib -- --ignored --nocapture speed_of_shadows

### Your own shaders

A shader works out the colour of every pixel. Write `shader "wave.wgsl"` in a berry, or under `game` for
the whole screen. This is the whole file:

    fn pixel(in: Pixel) -> vec4<f32> {
        let wave = sin(in.time * 4.0 + in.uv.y * 12.0) * in.own.x;
        return picture(in.uv + vec2(wave, 0.0)) * in.color;
    }

In a berry with a `text`, every letter gets the shader for itself: `in.uv` goes across one letter, and `in.place`
is its place in the world, for something that goes through the whole word. There is some empty room around
each letter for outlines and glow.

`shader "wave.wgsl" power` also gives it the value `power`, as `in.own.x`. Up to 4 values work. Save the
file while the game runs, and it changes at once. With a mistake in it the old one stays, and you read
in which line it is. Everything a shader knows and can use is at the top of `engine/src/shaders.rs`.

You do not have to write anything: "Shader creator" on the right side of the editor makes shaders out of
blocks that you connect with the mouse. The blocks are kept in the first line of the `.wgsl` file.

### Levels, and saving

    game
      coins = 0
      best = 0
      save best

      start
        make Score

    level Cave
      make Player at -300, 0
      make Door at 300, 0

    level Castle
      make Player at 0, 100

    berry Player
      touch Door
        next level

    berry Door
      picture square

    berry Score
      text "Level {level}, best {best}"
      fixed

| Write | What it does |
|---|---|
| `level Cave` | What is in this level. The first level begins by itself |
| `next level`, `go to Cave`, `restart level` | Changes the level. After the last one comes the first one again |
| `restart game` | Everything from the beginning. Only saved values stay |
| `level` | The number of the level, as a value |
| `save best` | Under `game`: keeps this value when the game is closed. It is in `saved.txt` in the game's folder. Delete that file to begin again |

Berries that the game's own `start` makes stay in every level. All others go when their level ends.

### Lists

A list holds many values under one name: high scores, what is in a bag, the cards of a game. Write it under `game`, and
every berry can use it:

    game
      list scores 50, 30, 10
      list bag "Sword", "Shield"
      points = 0
      save scores
      every frame
        if pressed enter
          add points to scores
          sort scores down
          if count(scores) > 10
            remove item 11 from scores
        show "Best: {scores[1]}   In the bag: {bag}"

    berry Potion
      touch Hero
        add "Potion" to bag
        remove me

    berry Hero
      physics

| Write | What it does |
|---|---|
| `list scores` | An empty list. `list bag "Sword", "Shield"` has something in it from the start. A list has numbers or words, not both, and an empty one for words is `list bag of words` |
| `scores[1]` | The first value, `scores[2]` the second one. Change it with `scores[1] = 5` or `scores[1] += 5`. A place that is not there gives 0, or no words |
| `add 5 to scores` | At the end. `add 5 to scores at 1` puts it in front |
| `remove 5 from scores` | Takes out the first 5. `remove item 2 from scores` takes out what is in the second place, `clear scores` everything |
| `for each item in bag` | Does the lines under it for every value. `for each item, place in bag` also knows its place, from 1 on |
| `count(bag)`, `has(bag, "Sword")`, `find(bag, "Sword")` | How many there are, if this is in it, and in which place, or 0 |
| `sum(scores)`, `highest(scores)`, `lowest(scores)`, `pick(bag)` | `pick` takes any one of them, by chance |
| `sort scores`, `sort scores down`, `shuffle bag` | From low to high or from A to Z, the other way round, or all mixed |
| `show "{bag}"` | Shows everything in it, with commas |

With `save scores` a list is kept when the game is closed. In the editor, lists are in the game settings below the values.

### Menus and pause

    berry Start
      picture square
      size 220 50
      color 70 74 80
      label "Start"
      fixed
      always
      choice
      every frame
        if clicked
          paused = 0
          remove me

| Write | What it does |
|---|---|
| `label "Start"` | Words on a berry, half as high as it is. `{ }` works in it too |
| `choice` | It can be chosen with the arrow keys, a gamepad or the mouse. `chosen` is 1 then, and `clicked` also works with Space, Enter and the A button |
| `paused = 1` | Everything stops, until `paused = 0`. The `game` part goes on |
| `always` | This berry goes on in a pause, like a menu |
| `fixed top left` | Like `fixed`, but it keeps its distance to this corner or edge when the window has another shape. x and y are still counted from the middle |

### Sliders, switches, bars and text fields

    game
      volume = 0.7
      music = 1
      name = ""
      save volume music name

      start
        make Volume at 0, 100
        make Music at 0, 50
        make Name at 0, 0
        make Hello at 0, -60

    berry Volume
      slider volume 0 to 1

    berry Music
      switch music

    berry Name
      field name "Your name" most 12

    berry Hello
      text "Hello {name}!"

They change a value of the game, or one of the berry itself. The mouse, the arrow keys and a gamepad all work.

| Write | What it does |
|---|---|
| `slider volume 0 to 1` | The player moves this value between the two ends. `step 0.1` at the end makes it jump. The ends can be values too: `0 to most` |
| `switch music` | Turns this value on and off: 1 and 0 |
| `bar health 0 to 100` | Shows how big a value is. The player can not change it. It can have a `label` |
| `field name "Your name"` | The player writes words into this value. The words in quotes are shown while it is empty, and `most 12` is how many letters fit in. `typing = 1` opens it, and `entered` is 1 when Enter was pressed |
| `round 12` | A box in one color with round corners, for buttons and panels. Without `picture` |
| `wide 400` | For a `text`: longer words go on in the next line. `\n` begins a new line too |
| `letters 30` | For a `text`: 30 letters come each second, one after the other. `ready` is 1 when all are there |

Values can hold words: `name = "Anna"`. They can be compared with `==` and `!=`, put together with `+`, and saved.
`length(name)` is how many letters they have.

### Lists that scroll, and echo

Here ten rows are seen only inside of a window, and the mouse wheel moves them:

    game
      hard = 2
      start
        make Window
        let i = 0
        repeat 10
          make Row at 0, 80 - i * 40
            number = i + 1
          i += 1
        make Choice at 0, -200

    berry Window
      size 220 200
      round 10
      color 44 45 52

    berry Row
      number = 0
      size 200 32
      round 6
      color 80 90 120
      label "Row {number}"
      inside Window
      layer 1
      every frame
        y -= mouse.wheel * 40
        if clicked
          play click

    berry Choice
      options hard "Easy" "Normal" "Hard"

| Write | What it does |
|---|---|
| `inside Window` | The berry is only seen in the box of this other berry, and only there it can be clicked. The box is always straight |
| `options hard "Easy" "Normal" "Hard"` | The player chooses one of these. The value is 1 for the first one |
| `echo 0.4` | Under `game`: all sounds echo like in a cave. `echo = 0` switches it off. Music does not echo |
| `muffle 0.8` | Under `game`: sounds and music as if under water or behind a door. Scripts change it with `glide muffle to 0.8 in 0.5` |

### Characters that talk

    dialog Meeting
      say "Welcome to my shop!" by "Old man"
      choose "A sword, for 15 gold?" by "Old man"
        "Yes" if gold >= 15
          gold -= 15
          say "Take good care of it!" by "Old man"
        "No"
          say "Come back soon." by "Old man"

    game
      gold = 20

      start
        make Player
        make Man at 200, 0

    berry Player
      every frame
        x += (key right - key left) * 200 * dt

    berry Man
      touch Player
        if pressed e
          talk Meeting

The box with the words comes by itself. While somebody talks, the game does not see the keys, but it goes on. To stop it,
write `paused = 1` in the dialog, and `paused = 0` at its end.

| Write | What it does |
|---|---|
| `dialog Meeting` | What is said, line by line. All other instructions work in it too, also `if` and `else` |
| `say "Hello {name}" by "Anna"` | Shows this until the player presses Space, Enter or the mouse. Without `by`, no name is shown |
| `choose "Which one?"` | Under it stand up to 8 answers in quotes, and under each answer what happens then. `"Yes" if gold > 5` shows an answer only sometimes |
| `talk Meeting` | Begins it, if nobody is talking. In a dialog it goes on with the other one |
| `stop talking` | Ends it. `talking` is 1 while somebody talks |

To change how it looks, make your own berries called `TalkBox`, `TalkName`, `TalkText`, `TalkMore` or `TalkChoice`. They know
`talk.words` and `talk.name`. Your own TalkText goes on with `talk.next = 1`, and an answer is picked with `talk.picked = 2`.

### Keys that the player can change

Give a key a name under `game`, and the player can choose another one while playing:

    game
      keys jump space w padA

    berry Player
      physics

      every frame
        if pressed jump
          vy = 500

    berry JumpButton
      picture square
      size 260 50
      choice
      label "Jump: {key jump}"

      every frame
        if clicked
          ask key jump

| Write | What it does |
|---|---|
| `keys jump space w padA` | All these keys and buttons mean `jump` |
| `key jump`, `pressed jump` | Is one of them down? Did it go down just now? |
| `ask key jump` | The next key or button is the new one. Escape stops it. A gamepad button only takes the place of the gamepad buttons, and a key only that of the keys |
| `reset keys` | All of them are again as in the script |
| `text "Press {key jump}"` | Shows the name of the key, or of the button while the player uses a gamepad. It is `...` while the game waits for a new one |
| `rumble`, `rumble 0.8 for 0.3 seconds` | The gamepad shakes: how strongly, from 0 to 1, and how long. Nothing happens without a gamepad that can do it |

What the player chose is kept when the game is closed.

### Buttons and a stick for phones

Somebody with a phone has no keys. One line puts them on the screen, and the game needs no other change:

    game
      keys jump space w padA
      phone stick jump

Only people with a touch screen see it. More than one finger works, so the player can run and jump at the
same time. `games/hills` has it too. To try it with the mouse, switch on Try it here under On a phone in Project
settings, or write `phone` behind the command:

    cargo run --release -p bolt -- games/hills phone

A berry can be such a button too, with your own picture:

    berry Fire
      picture ball
      size 80
      fixed bottom right
      press x

      every frame
        y = -200 - held * 6

| Write | What it does |
|---|---|
| `phone stick` | A stick at the lower left. It is `stick.x` and `stick.y`, and also the arrow keys |
| `phone arrows` | Two buttons there instead, for the keys left and right |
| `phone stick jump x` | Up to 6 round buttons at the lower right, each for a key or for a name from `keys`. They go away in a pause and while somebody talks |
| `press jump` | For a berry: while a finger or the mouse is on it, this key is down. People without a phone see it too. If they should not, make it with: `if phone = 1` |
| `held` | 1 while a finger is on this berry, or 0 |
| `phone` | 1 if the player uses a touch screen, or 0 |

A finger that is on none of them is the mouse with its left button.

### Smooth moves, animations and states

| Write | What it does |
|---|---|
| `glide y to 100 in 0.5` | Moves a value of this berry there in half a second. At the end, write `straight`, `bounce` or `spring` for another way. It works with every value, also `angle` |
| `clip "run" 4 to 9 speed 12` | An animation out of the frames 4 to 9, counted from 0 through all lines of the picture. `4 4 5` shows frame 4 longer |
| `track "idle" y 0 at 0, 20 at 0.5, 0 at 1 bounce` | Moves a value over time: 0 at the beginning, 20 after half a second, and back with a bounce. One line for each value: `x`, `y`, `angle`, `scale`, `scalex`, `scaley`, `shear`, `opacity`, `red`, `green`, `blue`, or your own. The timeline of the editor writes these lines. All tracks and the clip with the same name play together |
| `soft`, `straight`, `faster`, `slower`, `bounce`, `spring`, `jump` | The way to a key, at the end of it. `glide` knows them too. Without a word it is `soft` |
| `autoplay "idle"`, `autoplay off` | Which animation plays when the berry is made. Without this line it is the first one |
| `animate "open" stay`, `stop animation` | Plays once and stays at its end. The other one ends every animation |
| `opacity = 0.5`, `red = 255` | How see-through this one berry is, from 0 to 1, and its color: `red`, `green` and `blue` from 0 to 255. Also `glide opacity to 0 in 1` |
| `animate "run"`, `animate "jump" once` | Plays a clip, or an animation of `bones`. The first clip plays by itself. `busy` is 1 while something plays once |
| `animate "run" in 0.4`, `blend 0.3` | Only with `bones`: how many seconds it takes to get softly from one animation into the next. `blend` is for the whole berry, `in` for this one change, and 0 changes at once. Without them it is 0.2 |
| `states idle run jump` | Names for what a berry is doing: `state = run`, `if state == jump`. `lasted` is how many seconds it is in this state |
| `play coin here` | The sound comes from the place of the berry: from the left or right, and quieter far away |

### State machines

A berry is in one state at a time. Each state says what happens in it, and when it goes on to another one:

    berry Hero
      physics

      state idle
        vx = 0
        go to run if key left or key right
        go to jump if pressed space

      state run
        every frame
          vx = (key right - key left) * 260
        go to idle if not key left and not key right
        go to jump if pressed space

      state jump
        vy = 620
        play jump
        go to idle after 0.2 if ground

| Write | What it does |
|---|---|
| `state run` | Lines under it happen once, when it begins. The first state of a berry is the one it starts in |
| `go to run if key right` | A way to another state. The first one in the script that is open is taken, still in the same frame |
| `go to idle after 0.5` | Goes there after half a second. `after 0.5 if ground` needs both |
| `every frame`, `touch Coin`, `end` | In a state: only while it is in it, and once when it ends |
| `any state` | Ways that work from every state, like `go to dead if health < 1` |

`go to hurt` also works in every other line of the berry, for example under `touch Enemy`. With `animate "run"` in a state, each
one has its own animation. Pieces can have states too, and a berry can add its own to them.

**States inside states.** What is the same in some states stands once, in a state around them:

    berry Hero
      physics

      state floor
        go to air if pressed space

        state idle
          vx = 0
          go to run if key left or key right

        state run
          every frame
            vx = (key right - key left) * 260
          go to idle if not key left and not key right

      state air
        vy = 620
        go to floor after 0.2 if ground

Here the hero can jump out of `idle` and out of `run`, with one line. The ways of the outer state count first. `state == floor` is true
in both. `go to floor` begins with the first state inside it. The lines, `every frame` and `end` of the outer state do not
begin again when it only changes inside, and its `after` counts the time in all of them together. `lasted` is the time in the inner one.

In the editor, the tab **States** at the bottom shows them as boxes and arrows: pull from one state to another to make a way. Click a
state and then **Inside** to put it into another one, or **State in it** for a new one. In a
held game (F6), click a berry to see in which state it was at that moment, and which way it took. States become the same
machine code as all other lines.

### Endless worlds

    game
      camera Player
      every area 800 600
        repeat 5
          make Tree at area.x + random(-400, 400), area.y + random(-300, 300)
      start
        make Player

    berry Player
      every frame
        if key right
          x += 300 * dt

    berry Tree
      size 60

`every area` runs once for each part of the world that the camera comes near to. `area.x` and `area.y` are its
middle. What is far away is taken away again, so the game stays fast however far you go. When you come back,
the same things are there again, also a coin that was already collected.

### Other languages

    language German
      "Points: {points}" = "Punkte: {points}"
      "Start" = "Los"

Write the words as they are in the game, and then the new ones. `language = German` changes all texts at once,
and `language = 0` goes back. Words that are missing stay as they are. `save language` under `game` remembers it.

### Tile maps, and pieces

    game
      tile "#" Ground
      tile "o" Coin

    level Cave
      map 32 at -160, 0
        ".o..o."
        "##..##"
        "######"

    piece Item
      size 32
      worth = 1

    berry Ground
      picture square
      size 32
      solid

    berry Coin
      use Item
      worth = 5

    berry Gem
      use Item

    berry Player
      points = 0
      touch Item
        points += other.worth
        remove other

| Write | What it does |
|---|---|
| `tile "#" Ground` | Under `game`: in every map, the letter # is a Ground |
| `tile "#" Ground 3` | It always shows frame 3 of its picture, counted from 0. `3 1` is frame 3 in line 1 |
| `tile "#" Ground edges` | The picture is chosen by the tiles next to it. It needs `frames 4 4`: left end, middle, right end, alone, and the same from top to bottom |
| `map 32 at -160, 0` | In a level or a `start`: a map with squares of 32. The place is its top left corner. Each line below is one row of tiles, and `.` is empty |
| `piece Item` | Settings, values and blocks that many berries share. It is not a berry itself |
| `use Item` | This berry gets everything from the piece. What the berry says itself counts more |
| `touch Item`, `count(Item)`, `remove all Item` | Means every berry that uses this piece |

Every tile is a normal berry, so it can be solid, be touched and be removed. A map with 100,000 tiles is
ready in about 0.02 seconds, or 0.04 when they are solid. While playing, tiles that do nothing cost
almost no time in the game itself: 0.0001 ms for each frame, and 0.25 ms when they are solid and a
player with physics touches them. Drawing them comes on top.

### Aseprite and Tiled

Boltberry reads the files of these two programs directly. There is nothing to export: save the file in
Aseprite or Tiled, and the running game changes.

    game
      size 960 640

    level Cave
      map "cave.tmx" 32 at -480, 200

    berry Ground
      solid

    berry Coin
      touch Hero
        remove me

    berry Hero
      picture "hero.aseprite"
      physics
      speed = 100
      every frame
        if key right
          animate "run"
        else
          animate "idle"

| Write | What it does |
|---|---|
| `picture "hero.aseprite"` | Also `.ase`. All frames are there, and every tag in Aseprite is a `clip` with its own speed. The first one plays by itself |
| `animate "run"` | Plays the tag "run" |
| `map "cave.tmx" at -480, 200` | In a level or a `start`: a map from Tiled. The place is its top left corner |
| `map "cave.tmx" 32 at -480, 200` | The same, with squares of 32. Everything in the map grows with them |

How a map from Tiled becomes a game:

- **A tile layer** is the berry with the same name: the layer "Ground" is `berry Ground`, with the
  picture from Tiled. Say `solid` there, and all its tiles are walls. A layer without a berry is only
  something to look at.
- **A tile with a class** is the berry with this name. Give the coin tile the class "Coin", and every
  coin in the map is a `berry Coin`.
- **An object** with the name or class of a berry is made there, and its custom properties are the
  berry's values: "speed" with 180 is `speed = 180`.
- **Layers above the first object layer** in Tiled are in front of the berries, the others behind them.
  The property `layer` on a layer says it exactly. The properties `solid` and `platform` work too.
- Opacity, tint, parallax, image layers, groups, turned tiles, several tilesets and endless maps work.

What does not work yet: maps that are not made of straight squares (isometric, hexagon), tiles that move,
collision shapes of single tiles, templates, and tile objects with another size than their picture. A map
must be saved as `.tmx`, with CSV or zlib as its tile layer format. In Aseprite, slices are left out.

In the editor, drop the file into the window. A map brings its tilesets and pictures along. A map with
383,000 tiles, 183,000 of them solid, needs 0.6 ms for each frame of the game, with a hero who walks on it (Intel i7-8565U).

Look for mistakes without playing, and see how each part runs:

    cargo run --release -p bolt -- games/catch check

### Why it is fast

Scripts are turned into real machine code when the game starts, in about 1.4 ms for a small script.
When berries only change themselves, 4 of them are updated at the same time. Nobody has to ask for it.

Milliseconds to update all berries once, on one CPU core, against the same work written by hand in Rust:

| Work | Berries | Script | Rust |
|---|---:|---:|---:|
| Fall, remove at the bottom | 50,000 | 0.02 | 0.04 |
| Fall, remove at the bottom | 1,000,000 | 0.44 | 0.74 |
| Move and bounce off walls | 50,000 | 0.07 | 0.07 |
| Move and bounce off walls | 1,000,000 | 1.66 | 1.88 |
| Turn and move with sin and cos | 50,000 | 0.19 | 0.98 |
| Turn and move with sin and cos | 1,000,000 | 3.48 | 16.65 |

With only 1,000 berries, Rust won the first two (0.0009 against 0.0014 ms, and 0.0014 against 0.0015 ms).
Rust was built with its normal release settings. Its sin and cos are more exact than those of the script, which
is part of why they are slower. Run the race yourself, about 15 seconds:

    cargo run --release -p boltberry-script --example race

When there is enough to do, such parts run on all CPU cores too. Nobody has to ask for that either, and
what comes out is always exactly the same, so going back in time still works. Same laptop, one frame of
a part with three times `sin` or `cos`:

| Berries | One core | All cores |
|---:|---:|---:|
| 1,000 | 0.02 ms | 0.02 ms |
| 10,000 | 0.17 ms | 0.04 ms |
| 100,000 | 1.5 ms | 0.3 ms |
| 1,000,000 | 19.2 ms | 4.4 ms |

A very short part gains less: 2.7 times as fast with 100,000 berries, and nothing with 10,000. Measure it
yourself:

    cargo test --release -p bolt -- --ignored --nocapture speed_of_scripts

Parts that make berries, use `random`, change shared values like `score`, or react to touch run one
berry at a time. That is still machine code. Not compared with other script languages yet.

### In a browser

A game becomes one .html file of about 4 MB, with everything inside. A double click plays it, and you can put it on
any web page as it is, for example on itch.io or GitHub Pages.
[Play Catch](https://divyash93.github.io/Boltberry/play/catch.html) or
[watch 50,000 berries](https://divyash93.github.io/Boltberry/play/storm.html).

- **Scripts** become machine code there too: the game makes its own WebAssembly when it starts.
- **Drawing** uses WebGPU, or WebGL2 where that is missing.
- **Keys, mouse, gamepad, sound and `save`** work like on Windows. Sound begins with the first click, key or
  touch, because browsers want it that way. On a phone, a finger is the left mouse button, and
  [buttons on the screen](#buttons-and-a-stick-for-phones) are the keys: [play Hills](https://divyash93.github.io/Boltberry/play/hills.html).
- **Not there**: videos stay black, and only one CPU core is used.
- Tested in Edge and Chrome on Windows. Not yet in Firefox, Safari or on real phones.

### On Android

"Android" in the Build window (Ctrl+B) makes one file for Android phones and tablets. Send it to a phone and
open it there. Android asks once if it may install apps from this place.

- **It is your game**: with its title, icon and version from "Project settings". A wide game is shown wide, a tall one tall.
- **It asks for nothing**: the app has no permissions, not even for the internet.
- **For fingers**, choose [buttons on the screen](#buttons-and-a-stick-for-phones), like in Hills.
- **Newer versions** take the place of the old one, and saved values stay, as long as title and author stay the same.
- **Keep your key**: all your apps are signed with a key that is made once. It is `android.key` in the folder
  `%APPDATA%\Boltberry`. Make a copy of it and give it to nobody. Without it, phones do not take newer versions of your games.
- It plays what a browser plays, inside of an app: one CPU core, and videos stay black. It needs Android 7 or newer, with an
  up to date "Android System WebView".

**For Google Play**, choose "Google Play" in the same window. It makes an .aab file, which you upload in the Google Play Console.
Google makes the apps for all phones out of it.

- Every upload needs a higher version than the one before, like 1.1 after 1.0.
- This file has another key, `google-play.key` in the same folder. It proves that you are the one who uploads. Keep a copy of it too.
- Google signs its apps with a key of its own. So an app from Google Play can not take the place of one from your .apk, or the
  other way round: the player removes the old one first.
- You need a developer account at Google, which costs money once, and Google has more questions about each app.

Tested on a virtual phone with Android 17, not yet on a real one. The .aab was checked with Google's own bundletool, but none was
uploaded to Google Play yet.

### Not there yet

What professional 2D engines have and Boltberry does not have yet:

- **Physics**: high piles of things that turn still
  tremble a little.
- **Looks**: shadows of the sun fall on everything behind, also on the sky, and you can not choose what a lamp shines on. `inside` cuts with straight boxes only. Particles do not feel wind.
- **Playing**: gestures with two fingers like a pinch, phones that shake, games for several players over the internet.
- **States**: a berry has one state machine, not two that run side by side. Animations with bones blend by time,
  not yet by a value like the speed.
- **Making games**: apps for iPhones, Mac and Linux. In a browser and on Android a game uses one CPU core, and videos stay black.
- **Speed**: finding what touches, and physics with things that turn, slopes or ropes, use one CPU core.
- **3D** comes after 2D is complete.

## What is where

- `games/` has games written in Boltberry script. Start with `games/catch/`.
- `script/` is the script language: it reads scripts and turns them into machine code.
- `bolt/` plays games, updates them while you edit, and has the editor.
- `engine/` is the engine: window, keyboard, mouse, camera, berries, touching, physics, drawing, text and sound.
- `catch/` is the coin game written directly in Rust, to compare.
- `docs/` is the website. After changing this file, `python tools/make_site.py` makes its pages new.
- `speedtest/` is the speed test. `cargo run --release -p boltberry --example effect_speed` measures
  particles, lights and screen effects.

## Thanks

Text is written in DejaVu Sans Bold, and scripts in the editor in DejaVu Sans Mono, two free fonts
(https://dejavu-fonts.github.io, see its License page).
On Windows the editor uses the fonts that Windows has: Segoe UI and Consolas.

## Licence

Boltberry is free under the [MIT licence](LICENSE). You may use, change and sell it and the games you make
with it. Keep the licence text with copies of Boltberry. The libraries it uses have their own free licences.
All texts are in [LICENCES.txt](LICENCES.txt). They are also inside every finished game: start it with the word
`licences` to read them. After changing a library, run `python tools/make_licences.py`.

`python tools/make_release.py` makes the .zip for the download page.
