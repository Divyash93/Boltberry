"""The words of the website. make_site.py turns them into pages."""
import re

from make_site import REPO, README, VERSION, berry, h2, markdown, name, page, part, picture, plain, table, words

DOWNLOAD = REPO + "/releases/latest"
OSTEON = "https://github.com/Divyash93/Osteon2D/releases/latest"

FIRST_GAME = '''
game
  title "My first game"
  size 960 640
  background 34 37 42
  score = 0

  start
    make Player at 0, -260
    make Score

  every 0.7 seconds
    make Coin at random(-440, 440), 340

berry Player
  picture square
  size 90 24
  color 196 240 66
  speed = 420

  every frame
    if key left
      x -= speed * dt
    if key right
      x += speed * dt
    x = clamp(x, -430, 430)

  touch Coin
    score += 1
    play coin
    burst sparks
    remove other

berry Coin
  size 32
  color 255 205 60
  fall = 220

  every frame
    y -= fall * dt
    if y < -360
      remove me

berry Score
  text "Score {score}"
  size 32
  align left
  x = -460
  y = 290
'''

COIN = '''
berry Coin
  picture "coin.png"
  size 32
  fall = 200

  every frame
    y -= fall * dt
    if y < -360
      remove me
'''


def rows_of(title):
    return [l for l in part(title).split("\n") if l.startswith("|")]


def home():
    return f"""
<section class="hero">
<div>
<h1>Make 2D games with a mouse and a few lines</h1>
<p>Boltberry is a 2D game engine with its own editor and its own small script language. Scripts become real
machine code, and a change in a script shows in the running game at once. Your friends play it on Windows, or from a link in their browser.</p>
<a class="go" href="{DOWNLOAD}">Download {VERSION} for Windows</a> <a href="play/catch.html">Play a game right here</a> <a href="guide.html">Read the user guide</a>
</div>
{picture("cave", "A dark cave with torches, glowing coins, crates and a green player", "Tiles, lights, fire, physics and a lamp on a rope. This whole game is about 95 lines of script.", True)}
</section>

{h2("New in 0.3.2")}
<div class="pair">
<ul>
<li><strong>More cameras:</strong> two players on one screen, a small map, or a television in the world. Each is one berry with two lines. <a href="script.html#more-cameras">See how</a></li>
<li><strong>Softer animations:</strong> characters with bones go from one move to the next as slowly as you like.</li>
<li><strong>States inside states:</strong> jump and fall are both in the air, so what they share is written once.</li>
<li><strong>Repaired:</strong> games in the browser and on Android find pictures and sounds that are in folders.</li>
</ul>
{picture("cameras", "Two halves of one window, each with its own player, and a small map at the top", "Two players on one screen, and a small map of the whole world.")}
</div>

{h2("Also new, since 0.3.1")}
<div class="pair">
<ul>
<li><strong>Timeline:</strong> keys for position, scale, rotation, shear, opacity, color and more. <a href="features.html#timeline">See it</a></li>
<li><strong>Build window:</strong> Windows, web page, and Android apps with the file that Google Play wants.</li>
<li><strong>Parent and child, and pivots:</strong> one berry sticks to another, and turns around the point you choose.</li>
<li><strong>Light and physics:</strong> sun with shadows, lamps with one direction, water to swim in, motors, lifts, wind, magnets and ropes that break.</li>
<li><strong>Editor:</strong> tabs that you can pull out, for example to a second screen, your own groups and keys, older versions of a game, and suggestions while you write.</li>
</ul>
{picture("timeline", "The timeline with keys at the bottom of the editor", "The timeline. <a href='guide.html'>Read the user guide</a>")}
</div>

{h2("A whole coin")}
<div class="pair">
{berry(COIN)}
<div>
<p>Everything in a game is a berry: the player, a coin, a wall. You say how it looks, which values it has and
what happens.</p>
<p>This coin falls 200 pixels each second. When it is below the screen, it is removed. There is no
class, no bracket and nothing to import.</p>
<p><a href="script.html">All script commands</a></p>
</div>
</div>

{h2("What you get")}
<div class="shots">
{picture("time", "A held game with an old and a new jump as lines, next to its script", "<strong>Go back in time.</strong> A jump missed? Go back, change a number, and see the same keys again.")}
{picture("hills", "A player in front of hills, clouds and the sun", "<strong>Backgrounds.</strong> Layers that move slower far away and have no end, and a camera that looks ahead.")}
{picture("editor", "The editor with the game Catch", "<strong>Editor.</strong> Put berries in the scene, change them on the right, and press Play in the same window.")}
{picture("physics", "Crates sliding down a slope, a chain and a ball on a rope", "<strong>Physics.</strong> Things tip over, roll and slide. Ropes, rods, springs and hinges tie them together.")}
{picture("shader", "Blocks connected with lines, and a small preview", "<strong>Shader creator.</strong> Connect blocks and see the result while you work.")}
{picture("draw", "A pixel berry with a face in the pixel editor", "<strong>Draw.</strong> A pixel editor with frames and clips.")}
{picture("bones", "A person with bones and a timeline", "<strong>Bones.</strong> A ready person that stands, walks and jumps, or your own.")}
{picture("tiles", "The tile painter with a cave", "<strong>Tile maps.</strong> Paint levels with a brush.")}
</div>
<p><a href="features.html">Every feature, one by one</a></p>

{h2("How fast is it?")}
<p>Measured on a laptop with an Intel i7-8565U and its built-in graphics, at 1280 x 720:</p>
{table(["| What | Result |", "| 10,000 moving sprites | 433 to 656 FPS |", "| 50,000 moving sprites | 148 to 212 FPS |", "| 10,000 balls with physics, in towers | 2.0 ms for each frame |", "| Updating 1,000,000 falling berries in a script | 0.44 ms on one core (by hand in Rust: 0.74 ms) |"], kind="plain")}
<p>A game at 60 FPS has 16.7 ms for each frame. Boltberry has not been compared with other engines yet.
<a href="features.html#speed">All measurements</a></p>

{h2("Where it runs")}
<p>The editor runs on Windows. Games run on Windows and in a browser: play <a href="play/catch.html">Catch</a> or
<a href="play/hills.html">Hills</a>, also on a phone, or watch
<a href="play/storm.html">50,000 berries bounce</a>. Apps for iPhones, Mac and Linux are not there yet. See
<a href="future.html">what comes next</a>.</p>
"""


def guide():
    side = ["Install", "The home page", "Your first game", "The editor window", "Bring in pictures and music", "Shortcuts",
            "Find out what is wrong", "Give your game to friends"]


    return side, f"""
<h1>User guide</h1>
<p>From nothing to your own game as an .exe file. You do not need to know how to program.</p>

{h2(side[0])}
<p>You need Windows 10 or 11.</p>
<ol>
<li>Open the <a href="{DOWNLOAD}">download page</a> and take the file that ends in <code>-windows.zip</code>.</li>
<li>Unpack the whole .zip: right click, then Extract All.</li>
<li>Double-click <strong>Boltberry.exe</strong>. The editor opens. Your games are in the folder <code>games</code> next to it.</li>
</ol>
<p class="note">Windows may say "Windows protected your PC", because Boltberry is new and not signed. If you got the file from the page above,
click More info, then Run anyway.</p>
<h3>Or build it yourself</h3>
<ol>
<li>Install Rust from <a href="https://rustup.rs">rustup.rs</a>. If it asks for the Visual Studio C++ build tools, say yes.</li>
<li>Get Boltberry. With <a href="https://git-scm.com">Git</a>, write this in a terminal:
{plain("git clone https://github.com/Divyash93/Boltberry")}
Without Git, open <a href="{REPO}">the GitHub page</a>, choose Code, then Download ZIP, and unpack it.</li>
<li>Open a terminal in the Boltberry folder and start the editor:
{plain("cargo run --release -p bolt -- edit")}</li>
</ol>
<p>The first start takes a few minutes, because everything is being built. After that it is quick.</p>

{h2(side[1])}
{picture("home", "The home page with new games and recent projects")}
<p>Under New game you choose how to begin. Empty has nothing in it. Player, Jump and run, Space shooter, Pop the
balls and Toy box are small games that work already, and you can change everything in them. Give it a name and
press Create.</p>
<p><strong>Open folder</strong> works on a game where it is. <strong>Import project</strong> copies a game into your games folder,
from a .zip file or another folder. The one it comes from stays as it is. You can also drop a .zip into the window.</p>
<p>Your recent projects are below. The × only takes a project off this list. It never deletes the game.</p>

{h2(side[2])}
<h3>With the mouse</h3>
<ol>
<li>On the home page choose Empty, write a name and press Create.</li>
<li>Press <strong>New berry</strong> at the bottom left. Click in the scene to put the berry there. <kbd>Esc</kbd> stops placing.</li>
<li>On the right, call it Player and choose a color and a size.</li>
<li>Press <strong>+ Add something</strong>, then <strong>Move with keys</strong>.</li>
<li>Make a second berry called Coin and place a few of them.</li>
<li>Click Player on the left again, press <strong>+ Add something</strong>, <strong>Collect ...</strong> and choose Coin.</li>
<li>Press <strong>Play</strong> or <kbd>F5</kbd>. Move with the arrow keys. <kbd>Esc</kbd> comes back.</li>
</ol>
<p>Now open the <strong>Script</strong> page. The editor wrote a script for every click, and reading it is a good way to learn.</p>
<h3>With a script</h3>
<p>This is a whole game: catch the falling coins. Make an empty game, open the Script page, replace everything in
<code>game.berry</code> with this and press Play.</p>
{berry(FIRST_GAME)}
<p>Change <code>fall = 220</code> to 500 and play again. Lines that belong together start further to the right, by two spaces.</p>

{h2(side[3])}
{picture("editor", "The editor with the game Catch")}
<ul>
<li><strong>Left:</strong> Project settings, levels, and all berries. A level is what other engines call a scene. The eye hides a berry while you build, and the lock lets clicks go through it, good for a background. <kbd>Ctrl</kbd>+click and <kbd>Shift</kbd>+click choose many, and <kbd>Ctrl</kbd>+<kbd>G</kbd> puts them into your own group. You can also drag berries into it. "In the scene" shows every berry that is placed: drag one onto another one, and it sticks to it and moves with it.</li>
<li><strong>Middle:</strong> the scene with its rulers and the grid. The red and the green line cross in the middle of the world. At the top left are the tools: choose, move, turn, scale, shear, tiles and the grid. With the tool for turning, drag the dot in the middle to the point that the berry should turn around, like the hinge of a door.</li>
<li><strong>Right:</strong> everything about what you chose. Click one coin in the scene, and "Only this one" changes just that coin: its position, rotation, pivot, scale, shear, opacity and color. The rest changes every coin. With many chosen, <strong>Line up</strong> brings them into one line or puts the same room between them. <strong>+ Add something</strong> has everything else.</li>
<li><strong>Bottom:</strong> Files, Mistakes, Animation and States. <a href="features.html#timeline">Animation</a> is the timeline. Drag a picture from Files into the scene.</li>
<li><strong>Two screens:</strong> switch on <em>Pull out tabs</em> in the settings of the editor. Then drag a tab out into its own window, and drag it back or close its window to put it back.</li>
<li><strong>Top:</strong> the pages Scene, Script, Draw and Animate, undo, Play in the middle, and the search: <kbd>Ctrl</kbd>+<kbd>K</kbd> finds every setting.</li>
</ul>
{picture("script", "The Script page with colored words and ready lines on the right", "The Script page. While you write, the game is tried again and again. A mistake turns red and says what is wrong. A click on the right adds ready lines.")}
<p>Everything is saved by itself, into the scripts of the game. You can edit them in another program at the same time.</p>

<h3>Two kinds of settings</h3>
<p><strong>Project settings</strong>, at the top of the left side, belong to one game: title, size, camera, keys, screen effects, music, and how
the finished game looks in Windows. <strong>Settings</strong>, the gear at the top right, belong to the editor and count for every game: how big
everything is, how big the scripts are written, if it starts with your last game, where your games are kept, and all keys. Click a key there and press another one to change it.</p>
{picture("settings", "The settings of the editor")}
<p>The grid button at the top left of the scene, or <kbd>G</kbd>, hides the thin lines. Only the two lines through the middle stay. The magnet next to it
makes berries line up in steps.</p>
{h2(side[4])}
<ul>
<li>Drop a .png file into the window: it becomes a new berry.</li>
<li>Drop an .mp3, .ogg or .wav file into the window, then choose it in Project settings as music, or play it in a script: <code>play "my.wav"</code>.</li>
<li>Put a video in the game's folder and write <code>video "intro.mp4"</code> in a berry.</li>
<li>No picture yet? Press <strong>Draw</strong> and make one.</li>
</ul>

{h2(side[5])}
{table([l for l in rows_of("The editor") if not re.match(r"\|[-:|]+$", l)])}

{h2(side[6])}
<ul>
<li><strong>A line is red:</strong> read the message, also under Mistakes at the bottom. It says what is wrong and often how to write it.</li>
<li><strong>Something happened too fast:</strong> <kbd>F6</kbd> stops the time. Drag the bar at the top to go back and see it again. More under <a href="features.html#go-back-in-time">Go back in time</a>.</li>
<li><strong>A berry does something strange:</strong> <kbd>F6</kbd>, then click it. You see which line changed it. More under <a href="features.html#why-did-that-happen">Why did that happen?</a></li>
<li><strong>A value is not what you think:</strong> <kbd>F3</kbd> shows all values live. Point at a berry to see its values.</li>
<li><strong>The game is slow:</strong> <kbd>F3</kbd> also lists what takes the most time.</li>
<li><strong>You want yesterday's game back:</strong> Older versions, at the end of the Project settings.</li>
<li><strong>Something was changed by mistake:</strong> <kbd>Ctrl</kbd>+<kbd>Z</kbd>.</li>
<li><strong>Check a game without playing it</strong> (if you built Boltberry yourself):{plain("cargo run --release -p bolt -- games/catch check")}</li>
</ul>

{h2(side[7])}
<p>Press <strong>Build</strong> at the top right, or Ctrl+B. Choose <strong>Windows</strong> and press the lemon Build button. You get one file with the whole game in it. Your friends need
Windows and nothing else. Under Window and game file, also in Project settings, you choose its icon, its version, your name,
and if it begins on the whole screen. A picture called <code>icon.png</code> in the game's folder becomes the icon by itself.</p>
<p>Or choose <strong>Web page</strong>. You get one file too, and your friends need only a browser. A double click
plays it, and <strong>Try it</strong> next to the button opens it. To give your friends a link, put the file on a web site:</p>
<ul>
<li><strong>itch.io:</strong> make a new project of the kind HTML, upload the file, and tick "This file will be played in the browser".</li>
<li><strong>GitHub Pages:</strong> put the file into your repository and switch on Pages in its settings.</li>
</ul>
<p>Sound begins with the first click, key or touch, and videos stay black in a browser. On a phone, a finger is the left mouse
button. For a game with keys, open <strong>On a phone</strong> in Project settings: choose a stick or two arrows, and write which
buttons you need, like <code>jump</code>. Only people with a touch screen see them. <strong>Try it here</strong> shows them when you press
Play, and the mouse is the finger. <a href="script.html#buttons-and-a-stick-for-phones">More about it</a>.</p>
<p>Or choose <strong>Android</strong>. Send the file to an Android phone and open it there. It has your title and icon, and
needs no permissions. It is new and tested only on a virtual phone. For Google Play, choose <strong>Google Play</strong> and upload that file in the Google Play Console.
Keep a copy of <code>android.key</code> and <code>google-play.key</code> from <code>%APPDATA%\\Boltberry</code>: newer versions of your apps need the same key.</p>
<p>Try <a href="play/catch.html">Catch</a> or <a href="play/hills.html">Hills</a> in your browser, or on your phone.</p>
<p>You may sell your game. The free libraries in it want their licence texts to come along, and they are already inside the file.
To read them, start the game with the word <code>licences</code>, or click Licences on the home page of the editor.</p>
"""


# The first table of the README is long, so it is shown in groups. Every row must have a place.
GROUPS = [
    ("Berries and looks", ["`game`", "`berry Coin`", "`picture ball`", '`picture "coin.png"`', "`stands`", "`corners 12`", "`frames 6`", "`pixels sharp`", "`window full`", "`pointer off`", "`pace 60`", "`line to", '`icon "logo.png"`', '`text "Score', '`font "round.ttf"`', "`bones ", "`video "]),
    ("When things happen", ["`start`", "`every frame`", "`touch Coin`", "`if`", "`make Coin", "`remove me`"]),
    ("Values and numbers", ["`speed = 5`", "`let far", "`Player.x`", "`dt`", "`time.speed", "`random(", "`toward(", "`ray(", "`# words`"]),
    ("Keys and gamepad", ["`key left`", "`stick.x`"]),
    ("Sounds and messages", ["`play coin`", '`play "my.wav"`', "`play music", "`play coin volume", "`music.volume", "`voices.volume", "`show "]),
]


def script():
    rows = [r for r in rows_of("The script language") if not re.match(r"\|[-:|]+$", r)][1:]
    left, groups = list(rows), []
    for title, starts in GROUPS:
        mine = [r for s in starts for r in left if r.startswith("| " + s)]
        for r in mine:
            if r in left:
                left.remove(r)
        groups.append((title, list(dict.fromkeys(mine))))
    walls = [r for r in left if r.startswith("| `reach 14`")]
    left = [r for r in left if r not in walls]
    assert not left, f"these rows need a group in site_pages.py: {left}"
    head = "| Write | What it does |"
    out = [f"""
<h1>Script commands</h1>
<p>A game is a folder with <code>.berry</code> files. The middle of the screen is x 0, y 0, and y goes up. Lines that
belong together start further to the right.</p>
<label for="find">Find a command</label><br>
<input class="find" id="find" type="search" placeholder="jump, light, touch ..." autocomplete="off">
<p class="none" id="none" hidden>No command has these words.</p>
"""]
    side = []
    for title, mine in groups:
        side.append(title)
        out.append(h2(title) + table([head] + mine))
        if title == "Berries and looks":
            out.append("<p>A whole berry:</p>" + berry(COIN))
    from_readme = ["Scale, rotation and shear", "Pivot", "Parent and child", "Walls and physics", "Ropes and hinges", "Motors", "Wind, magnets and doors", "Mouse", "Camera", "More cameras", "Backgrounds", "Particles, light and screen effects", "Shadows, relief, water and trails", "Your own shaders",
                   "Levels, and saving", "Lists", "Menus and pause", "Sliders, switches, bars and text fields", "Lists that scroll, and echo", "Characters that talk", "Keys that the player can change", "Buttons and a stick for phones", "Smooth moves, animations and states", "State machines", "Endless worlds", "Other languages", "Tile maps, and pieces", "Aseprite and Tiled"]
    for title in from_readme:
        side.append(title)
        text = part(title)
        if title == "Aseprite and Tiled":
            text = text.split("Look for mistakes without playing")[0]
        text = text.replace("Everything a shader knows and can use is at the top of `engine/src/shaders.rs`",
                            f"Everything a shader knows and can use is at the top of [engine/src/shaders.rs]({REPO}/blob/main/engine/src/shaders.rs)")
        out.append(h2(title) + markdown(text))
    # Nothing of the language may be missing here.
    language = README.split("## The script language")[1].split("### Why it is fast")[0]
    assert re.findall(r"^### (.*)$", language, re.M) == from_readme, "README.md has a new part"
    out.append("""<script>
const find = document.getElementById("find"), rows = [...document.querySelectorAll("table.cmd tbody tr")];
find.addEventListener("input", () => {
  const asked = find.value.toLowerCase().split(/\\s+/).filter(Boolean);
  let any = false;
  for (const row of rows) {
    const text = row.textContent.toLowerCase(), fits = asked.every(word => text.includes(word));
    row.hidden = !fits;
    any ||= fits;
  }
  // While looking for something, only the tables that have it are shown.
  for (const part of document.querySelectorAll("main > h2, main > p:not(#none), main > pre, main > .scroll"))
    part.hidden = asked.length > 0 && !(part.matches(".scroll") && part.querySelector("tbody tr:not([hidden])"));
  document.getElementById("none").hidden = any;
});
</script>""")
    return side, "\n".join(out)


def features():
    side = ["Scene and pieces", "Tile maps", "Draw", "Shader creator", "Characters with bones", "Physics", "Light and effects", "Levels and saving",
            "Menus and gamepad", "Sound and video", "Big worlds and enemies", "Languages", "Speed", "Go back in time", "Why did that happen?", "Backgrounds and camera"]
    more = lambda title, text="The commands": f'<p><a href="script.html#{name(title)}">{text}</a></p>'

    tables = markdown(part("Speed so far").replace("Not compared with other engines yet.", ""))
    return [side[13], side[14], "In a browser and on phones", "Standing, corners, fonts and keys", "Shadows, relief, water and trails", "State machines", "Lists", "Menus and dialogs", "Aseprite and Tiled", *side[:7], side[15], *side[7:13]], f"""
<h1>Features</h1>
<p>What Boltberry can do, and how to use it. Everything here works with the mouse in the editor, in a script, or both.</p>

{h2(side[13])}
{picture("time", "A held game with a grey line for the old jump and a green line for the new one, next to its script", "The grey line is the jump that missed. With 600 in the script and the same keys, the player lands on the orange step.")}
<p>Your player misses a jump. Do not play all of it again. Go back:</p>
<ol>
<li>Press <kbd>F6</kbd> while you play. The time stands still, and the script opens next to the game.</li>
<li>Drag the bar at the top back to before the jump. The last minute is there.</li>
<li>Change a number in the script. The same keys are played again at once, and a green line shows where the player goes now.</li>
<li>Press <strong>Again</strong> to watch it, or <strong>Go on</strong> to play from that moment.</li>
</ol>
<p>The arrow keys go back and forth by one picture, with <kbd>Shift</kbd> by 10. It works with everything in a game: physics, particles, bones,
levels and chance. The same things happen again exactly, to the last bit.</p>
<p>It costs little: a copy of 200,000 berries takes 2 ms, twice in each second, and only while you play in the editor.
Very big games keep less than a minute.</p>

{h2(side[14])}
{picture("why", "A held game with a frame around the player, and below the script the lines that changed it", "The player falls because of the physics, and it jumped because of line 93.")}
<p>A berry is somewhere it should not be, or it is gone. You do not have to guess:</p>
<ol>
<li>Press <kbd>F6</kbd> while you play, then click the berry.</li>
<li>Below the script you see what changed each of its values last: the line of the script, or the physics, and how long ago.</li>
<li>Click the line to open it. Click the time to go to that moment.</li>
</ol>
<p>When you click where nothing is, you see which berries were removed just now, where that was, and by which line.
Nothing is written down while you play, so your game does not get slower. The last seconds are played again only when you ask.</p>

{h2("In a browser and on phones")}
{picture("phone", "The game Hills with two arrow buttons on the left and a jump button on the right", "One finger runs, the other one jumps.")}
<p>Press <strong>Build</strong> at the top right and choose <strong>Web page</strong>. The whole game is in one file, and it plays in a browser without a
download. Your scripts become machine code there too.</p>
<ul>
<li>For phones, open <strong>On a phone</strong> in Project settings. Choose a stick or two arrows, and which buttons you need.</li>
<li>In a script it is one line: <code>phone stick jump</code>. With <code>press jump</code>, a berry with your own picture is a button.</li>
<li><strong>Try it here</strong> shows the buttons when you press Play in the editor, and the mouse is the finger.</li>
</ul>
<p>Play <a href="play/catch.html">Catch</a>, <a href="play/hills.html">Hills</a> or <a href="play/storm.html">50,000 berries</a>.</p>
<p class="note">Tested in Edge and Chrome on Windows, not yet in Firefox, in Safari or on a real phone. Videos stay black in a browser.</p>
{more("Buttons and a stick for phones")}<p><a href="guide.html#give-your-game-to-friends">How to give your friends a link</a></p>

{h2("Standing, corners, fonts and keys")}
{picture("small", "Yellow players in front of and behind trees, a title with rainbow colours, and a box with clean corners", "Who is lower is in front. The title has a shader, and the box keeps its corners.")}
<ul>
<li><strong>Stands</strong>: a player can be behind one tree and in front of another. Choose it under "Add something" for the player and for the trees.</li>
<li><strong>Corners</strong>: a small picture becomes a box or button of any size, and its corners stay clean.</li>
<li><strong>Font</strong>: drop a .ttf or .otf file into the window. Then choose it for one text, or in Project settings for all.</li>
<li><strong>Shader</strong>: texts can have one too, for outlines, rainbow colours or waves.</li>
<li><strong>Keys</strong>: give them a name in Project settings. With <code>ask key jump</code> the player chooses another one, and it is still there next time.
<code>rumble</code> shakes the gamepad.</li>
</ul>
<p class="note">Rumble has not been tried with a real gamepad yet.</p>
{more("Berries and looks")}{more("Keys that the player can change", "Keys")}

{h2("Shadows, relief, water and trails")}
{picture("looks", "A lake in the evening with a brick house, two lamps, dark shadows behind stones, and a green star with a long trail", "Lamps throw shadows, the lake mirrors the house, and the star has a trail.")}
<p>Choose a berry, click "Add something", and choose one of these:</p>
<ul>
<li><strong>Shadow</strong>: lamps and the sun can not shine through it.</li>
<li><strong>Light</strong>: a lamp. With <strong>Only in one direction</strong> it is a torch or a street lamp, and you choose how wide it is and where it shines to.</li>
<li><strong>Relief</strong>: lamps shine on its picture from one side, so bricks and stones do not look flat. It is made from your picture. You can also choose your own normal map.</li>
<li><strong>Water</strong>: a lake from the side, or a pond from above. It mirrors what is behind it, and who falls in makes rings.</li>
<li><strong>Trail</strong>: a smooth line behind it, like behind a sword.</li>
</ul>
<p>The <strong>Sun</strong> is in the Project settings, under Screen effects: how dark its shadows are, where it stands and how long they are.
A script can let it wander, from morning to evening.</p>
<p><strong>Wind</strong> blows things away or lifts them, a <strong>magnet</strong> pulls or pushes them. With <code>tie to</code> there are ropes, rods, springs, hinges, slides and welds.</p>
<p><strong>Swims in water</strong> is a switch for every berry that falls. Boats ride on the waves, planks lie down flat, and heavy things sink.</p>
{picture("sun", "A red car on a hill, a boat and a crate that swim in a lake, a lamp that shines down, a rope, a rod and a spring, all with shadows of the sun", "Shadows from the sun, a lamp with one direction, a car with motors, ropes and a spring, and things that swim.")}
<p>You see water in the scene. Shadows, relief and trails are there when you press Play.</p>
{more("Shadows, relief, water and trails")}

{h2("State machines")}
{picture("states", "A held game: the hero jumps, and the arrow from run to jump is lit")}
<p>Stand, run, jump, hurt: a berry is in one state at a time, and each state says what happens in it and when it goes on. There is no
extra file for it. It is written in the script, and the editor draws it as boxes and arrows.</p>
<ul>
<li>Choose a berry, press <strong>+ Add something</strong> and then <strong>States</strong>, or open the tab <strong>States</strong> at the bottom.</li>
<li>Pull from one state to another to make a way. Click its words to say when it is open.</li>
<li>States can have states inside. What stand and run have in common, like the jump, is written once in the state around them.</li>
<li>Press F6 in a running game and click a berry. You see in which state it is and which way it took. Go back in time, and the picture goes back too.</li>
</ul>
{more("State machines")}

{h2("Lists")}
<p>High scores, what is in a bag, the cards of a game: a list holds many values under one name. <code>add "Key" to bag</code>,
<code>remove "Key" from bag</code>, <code>bag[1]</code>, <code>for each item in bag</code>, <code>sort scores down</code> and
<code>shuffle cards</code> read like normal sentences, and become machine code like everything else.</p>
<ul>
<li>Make one in the game settings, under <strong>Values for everyone</strong>, with <strong>+ List</strong>.</li>
<li>One click saves it, so high scores are still there tomorrow.</li>
<li>F3 shows what is in every list while the game runs, and going back in time brings the old values back.</li>
</ul>
{more("Lists")}

{h2("Menus and dialogs")}
{picture("talk", "An old man offers a sword for 15 gold, with three answers to choose from")}
<p>Under <strong>Dialogs</strong> on the left, press <strong>+</strong>. A dialog is written like a play: who says what, which answers there
are, and what happens then. The box, the letters that come one by one and the answers are ready made, and you can change how they look.</p>
{picture("menu", "The editor with a settings menu: sliders, switches, a text field and a bar")}
<ul>
<li>Choose a berry and press <strong>+ Add something</strong>. Under <strong>For menus</strong> are Slider, Switch, Bar, Text field and Round corners.</li>
<li>On the right, write which value it changes, like <code>volume</code>.</li>
<li>A text can have several lines, or come letter by letter: <strong>Line length</strong> and <strong>Letter by letter</strong>.</li>
</ul>
{more("Sliders, switches, bars and text fields", "Sliders and text fields")}{more("Lists that scroll, and echo", "Scrolling lists and echo")}{more("Characters that talk", "Dialogs")}

{h2("Aseprite and Tiled")}
{picture("tiled", "The editor with a map from Tiled and a hero from Aseprite")}
<p>Do you draw in Aseprite or build maps in Tiled? Drop the files into the window. There is nothing to export: save there, and the
running game changes.</p>
<ul>
<li>Every tag in Aseprite is an animation: <code>animate "run"</code>.</li>
<li>A layer in Tiled is the berry with the same name, so <code>berry Ground</code> with <code>solid</code> makes all its tiles walls.</li>
<li>An object with the name of a berry is made at its place, with its own values.</li>
</ul>
<p class="note">This was tested with files made for it, so tell us if a file of yours does not work.</p>
{more("Aseprite and Tiled")}

{h2(side[0])}
<p>A berry you make once can stand in the game many times. Change its size or color once, and all coins change.</p>
<p>A <strong>piece</strong> is what many kinds of berries share, like "can be collected". Make one at the bottom left, then click it in
every berry that should use it.</p>
{more("Tile maps, and pieces")}

{h2(side[1])}
{picture("tiles", "The tile painter with a cave")}
<p>Press <strong>Tiles</strong> at the top and choose a berry as a tile. Then paint with the brush, a rectangle or fill. In the script,
the map is letters that you can read:</p>
{berry('''level Cave
  map 32 at -160, 0
    ".o..o."
    "##..##"
    "######"''')}
<p>Every tile is a normal berry, so it can be solid, be touched and be removed. With <code>edges</code>, the right picture for corners
and ends is chosen by itself.</p>
{more("Tile maps, and pieces")}

{h2("Timeline")}
{picture("timeline", "A basket in the scene, and under it the timeline with keys for position, rotation, scale and opacity")}
<ol>
<li>Choose a berry, press <strong>Animate</strong> at the top, then <strong>New animation</strong>.</li>
<li>Click a time in the ruler and press <strong>Record</strong>.</li>
<li>Move, turn or scale the berry in the scene. Every change becomes a key at this time.</li>
<li>Press <kbd>Space</kbd> to see it.</li>
</ol>
<p><strong>Add value</strong> has the rest: shear, opacity, color, pivot and your own values. Drag a key to another time. Click it to choose the way to it:
soft, straight, faster, slower, bounce, spring or jump. The script gets short lines, so you can also change it there:</p>
{berry('''berry Door
  track "open" angle 0 at 0, 90 at 0.5 bounce
  autoplay off

  touch Player
    animate "open" stay''')}
{more("Smooth moves, animations and states")}

{h2(side[2])}
{picture("draw", "A pixel berry with a face, its frames and the clip called hop")}
<ol>
<li>Choose a berry and press <strong>Draw</strong> on the right.</li>
<li>A new picture asks for its size. 16, 32 and 64 pixels are easy to draw.</li>
<li>On the left are pencil, eraser, fill, line, rectangle, colour picker, selecting and mirror.</li>
<li>Press <strong>Add</strong> or <strong>Copy</strong> under Frames for the next picture of an animation. <strong>Before</strong> shows the frame before, so you can draw over it.</li>
<li>Press <strong>New clip</strong>, give it a name like "run", and set its speed at the bottom.</li>
</ol>
<p>Play it in a script with <code>animate "run"</code>. The picture is a normal .png file in the game's folder.</p>
{more("Smooth moves, animations and states")}

{h2(side[3])}
{picture("shader", "The example Water as connected blocks, with a preview on the right", "The example Water, on the berry from above.")}
<ol>
<li>Choose a berry and press <strong>Shader creator</strong> under Light and effects. For the whole screen, do it in Project settings.</li>
<li>Click an example: Wave, Hit flash, Dissolve, Outline, Rainbow or Water.</li>
<li>Click a block on the left to add it. Drag from dot to dot to connect.</li>
<li>Change numbers and colours. The small picture on the right shows the result at once.</li>
</ol>
<p>A <strong>Script value</strong> block lets the game change the shader, for example to make a berry flash when it is hit. You can also
write shaders by hand.</p>
{more("Your own shaders")}

{h2(side[4])}
{picture("bones", "A person with bones, and the timeline with keys")}
<ol>
<li>Choose a berry and press <strong>+ Add something</strong>, then <strong>Walking person</strong> for a ready person, or <strong>Own bones</strong>. <strong>Animate</strong> at the top opens it again.</li>
<li>Under <strong>Build</strong>, drag new bones and put pictures on them.</li>
<li>Under <strong>Move</strong>, choose a time at the bottom and turn the bones. Each change is a key at this time.</li>
<li>Press <strong>End like start</strong>, and the animation can play again and again.</li>
</ol>
<p>In a script: <code>animate "walk"</code>, or <code>animate "jump" once</code>.</p>
<p class="note">For better animations, with soft skin and faces, use <a href="{OSTEON}">Osteon 2D</a>. It is free and uses the same <code>.ost</code> files.
Boltberry also plays Spine JSON files.</p>

{h2(side[5])}
{picture("physics", "Crates sliding down a slope, a chain and a ball on a rope")}
<p>On the right, under Physics, choose Solid, Platform or Falls. <strong>Tips over and rolls</strong> lets it turn. The shape can be a circle, a
box, a capsule or, in a script, your own corners.</p>
<p>A wheel with the switch <strong>Motor</strong> drives by itself. In the script you tie it to its car with a hinge. Ropes, rods and springs can be
seen when you give them a colour, and with <code>breaks 3</code> they break when they carry too much.</p>
{berry('''berry Lamp
  size 30
  physics
  turns
  start
    tie to Hook rope 80 color 170 130 90 breaks 3

berry Hook
  size 12''')}
{more("Walls and physics")}{more("Ropes and hinges", "Ropes, rods, springs and hinges")}{more("Motors")}

{h2(side[6])}
{picture("cave", "A dark cave with torches and glowing coins")}
<p>Under Light and effects a berry can shine or leave fire, smoke and sparks behind. You can make your own particles too.</p>
{picture("effects", "The screen effects in the editor, with bloom open")}
<p>In Project settings you change the whole picture, and the scene shows it while you drag:</p>
<ul>
<li><strong>Light:</strong> exposure, brightness, contrast, shadows, highlights, and night.</li>
<li><strong>Bloom:</strong> amount, threshold, softness, size and color.</li>
<li><strong>Color:</strong> temperature, tint, vibrance, saturation, grey, and an own color for shadows, midtones and highlights.</li>
<li><strong>Details:</strong> sharpen and noise.</li>
<li><strong>Vignette and round blur:</strong> amount, size, softness, roundness and where the middle is.</li>
<li><strong>Old screen:</strong> lines and big pixels.</li>
</ul>
<p>Every one of them is also a word of the script, so a game can change it while it runs. What you do not use costs no time.</p>
{more("Particles, light and screen effects")}

{h2(side[15])}
{picture("hills", "A player jumps in front of two rows of hills, clouds and the sun", "The hills far away move slower than those that are near. Each layer is one or two berries, drawn again and again.")}
<ol>
<li>Choose the berry of the background. On the right, press <strong>+ Add something</strong>, then <strong>Parallax</strong>, and write a number: 0.3 looks far away, 1 moves like the world, and more than 1 is in front.</li>
<li>Press <strong>Without an end</strong>, and it is there to the left and right as far as the player walks.</li>
<li>Open Project settings. Under World, <strong>Camera</strong> chooses which berries it follows. Below that are how fast, how far it looks ahead, free room, offset,
fitting all of them in, and going from screen to screen.</li>
</ol>
<p>In a script the camera can also turn, and glide closer: <code>glide camera.zoom to 2 in 0.5</code>. With <strong>Always clear</strong>, the screen effects
leave a berry alone, so a score stays sharp.</p>
{picture("cameras", "Two halves of one window, each with its own player, and a small map at the top", "Two players on one screen, and a small map of the whole world.")}
<p><strong>Two players on one screen, and a small map.</strong> In Project settings, under World and camera, press <strong>Two players</strong> or
<strong>Small map</strong>. You get berries that show what a camera of their own sees. Click one: under <strong>Camera</strong> you choose whom it follows, how close it
is, which part of the window it fills, and which berries it hides. For a mark that only the map shows, give a berry <strong>Seen by one camera</strong>. In a script:</p>
<pre>berry Left
  camera Player
  fills left</pre>
{more("Backgrounds")}{more("Camera", "The camera")}{more("More cameras", "More cameras")}

{h2(side[7])}
<p>Make levels above the scene and choose which one you see. In a script, <code>next level</code> goes on. <code>save best</code> under
<code>game</code> keeps a value when the game is closed.</p>
{more("Levels, and saving")}

{h2(side[8])}
<p>With <strong>In a menu</strong>, a berry becomes a button that works with the mouse, the arrow keys and a gamepad. With <strong>In a pause</strong> it goes on
while the game stands still. The arrows, A and Start of a gamepad also count as the arrow keys, space and enter.</p>
<p class="note">Gamepads have not been tried with many different models yet. Tell us on <a href="{REPO}/issues">GitHub</a> if yours does not work.</p>
{more("Menus and pause")}{more("Keys and gamepad", "Keys and gamepad")}

{h2(side[9])}
<p>Ready sounds like <code>play jump</code>, your own .wav, .mp3 and .ogg files, and music. <code>play coin here</code> comes from the place of the
berry: left, right or far away. A berry can also show a video with its sound.</p>
{more("Sounds and messages")}

{h2(side[10])}
<p><code>chase Player</code> lets an enemy find its way around everything solid. <code>every area</code> makes a world without an end: only what is near
the camera is there.</p>
{more("Endless worlds")}

{h2(side[11])}
<p>Write the words of your game once more in another language. One line changes all texts at once.</p>
{more("Other languages")}

{h2(side[12])}
{tables}
<h3>Scripts</h3>
{markdown(part("Why it is fast"))}
"""


def future():
    return None, f"""
<h1>What comes next</h1>
<p>The goal is to make the <strong>fastest game engine</strong>, with the <strong>fastest script language</strong> that is also the easiest to write.</p>
<p>We are not there yet, and nobody should believe it without numbers. So everything is measured on a normal laptop, and the
<a href="features.html#speed">results</a> are here with the commands to measure them yourself. A fair race against other engines is still to do.</p>

{h2("Faster")}
<ul>
<li>All CPU cores also for finding what touches, and for physics with things that turn, slopes and ropes. Scripts and all other physics use them already.</li>
<li>Calm and quick piles, also with thousands of things that turn.</li>
<li>Race against other engines and script languages, with the same games on the same computer.</li>
</ul>

{h2("Better 2D games")}
<ul>
<li>You choose what a lamp shines on, and what shadows fall on.</li>
</ul>

{h2("In more places")}
<ul>
<li>Games for several players over the internet.</li>
<li>Apps for iPhones, Mac and Linux, and gestures with two fingers like a pinch.</li>
<li>Videos and all CPU cores in the browser.</li>
</ul>

{h2("3D")}
<p>When 2D is complete, 3D follows. The engine was built from the beginning so that it can be added.</p>

<p class="note">There are no dates. Do you miss something? Write it on <a href="{REPO}/issues">GitHub</a>.</p>
"""


def make():
    page("index.html", "Boltberry, a fast 2D game engine", "A 2D game engine with its own editor and a small script language that becomes machine code.", home())
    for file, title, about, both in [
        ("guide.html", "User guide - Boltberry", "Install Boltberry, make your first game and give it to friends.", guide()),
        ("script.html", "Script commands - Boltberry", "Every command of the Boltberry script language, with examples.", script()),
        ("features.html", "Features - Boltberry", "Tile maps, pixel editor, shader creator, bones, physics, lights and more.", features()),
    ]:
        page(file, title, about, both[1], both[0])
    page("future.html", "What comes next - Boltberry", "The goal of Boltberry, and what is still missing.", future()[1])
