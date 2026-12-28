//! Many values under one name.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Ctx, Program, words_of};

struct Game {
    program: Program,
    ctx: Box<Ctx>,
}

impl Game {
    fn new(text: &str) -> Self {
        let program = Program::new(&[text]).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        let ctx = Ctx::new(&program, 7);
        let mut game = Self { program, ctx };
        for i in 0..game.program.blocks.len() {
            if game.program.blocks[i].kind.is_none() {
                unsafe { game.program.run(i, &mut game.ctx, &[], &[], 0, 1) };
            }
        }
        game
    }

    fn lines(settings: &str, lines: &str) -> Self {
        let lines: String = lines.lines().map(|l| format!("    {l}\n")).collect();
        Self::new(&format!("game\n{settings}\n  start\n{lines}"))
    }

    fn get(&self, name: &str) -> f32 {
        self.ctx.host.shared[self.program.find(name).unwrap()]
    }

    fn list(&self, name: &str) -> &[f32] {
        &self.ctx.host.lists[self.program.lists.iter().position(|l| l.name == name).unwrap()]
    }

    fn words(&self, name: &str) -> Vec<String> {
        self.list(name).iter().map(|v| words_of(*v).to_string()).collect()
    }
}

fn wrong(settings: &str, lines: &str) -> String {
    let lines: String = lines.lines().map(|l| format!("    {l}\n")).collect();
    match Program::new(&[&format!("game\n{settings}\n  start\n{lines}")]) {
        Ok(_) => panic!("no mistake was found"),
        Err(e) => e.message,
    }
}

#[test]
fn values_go_in_and_out() {
    let g = Game::lines("  list scores 5, -3 1\n  n = 0", "add 9 to scores\nadd 4 to scores at 1\nremove -3 from scores\nremove item 2 from scores\nadd 1 to scores\nremove 1 from scores\nremove 77 from scores\nremove item 50 from scores\nn = count(scores)");
    assert_eq!((g.list("scores"), g.get("n")), (&[4.0, 9.0, 1.0][..], 3.0));
    let g = Game::lines("  list a 3, 1, 2\n  list b 1", "sort a\nclear b\nadd a[3] to b\nsort a down\nadd a[1] to b at 1");
    assert_eq!((g.list("a"), g.list("b")), (&[3.0, 2.0, 1.0][..], &[3.0, 3.0][..]));
}

#[test]
fn places_that_are_not_there_do_nothing() {
    let g = Game::lines("  list a 7, 8\n  list e\n  x = 1\n  y = 1\n  z = 1\n  w = 1\n  v = 0", "x = a[0]\ny = a[3]\nz = a[-5] + e[1]\nw = a[1 / 0]\na[0] = 5\na[3] = 5\ne[1] = 5\na[2] += 0.5\nv = a[2.9]");
    assert_eq!((g.list("a"), g.list("e").len()), (&[7.0, 8.5][..], 0));
    assert_eq!(["x", "y", "z", "w", "v"].map(|n| g.get(n)), [0.0, 0.0, 0.0, 0.0, 8.5]);
}

#[test]
fn a_list_can_be_asked() {
    let g = Game::lines("  list a 4, 9, 2\n  list e\n  b = 0\n  c = 0\n  d = 0\n  h = 0\n  p = 0", "b = sum(a) + highest(e)\nc = highest(a) * 10 + lowest(a)\nd = find(a, 2)\nif has(a, 9) and not has(a, 1)\n  h = 1\np = pick(a)");
    assert_eq!(["b", "c", "d", "h"].map(|n| g.get(n)), [15.0, 92.0, 3.0, 1.0]);
    assert!([4.0, 9.0, 2.0].contains(&g.get("p")));
    let g = Game::lines("  list a 1, 2, 3, 4, 5, 6, 7, 8", "shuffle a");
    let mut sorted = g.list("a").to_vec();
    assert_ne!(sorted, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    sorted.sort_by(f32::total_cmp);
    assert_eq!(sorted, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
}

#[test]
fn every_value_has_its_turn() {
    let g = Game::lines("  list a 1, 2, 3, 4\n  n = 0\n  m = 0", "for each item, i in a\n  n += item * i\nfor each item in a\n  let more = item * 2\n  add more to a\n  m += 1");
    assert_eq!((g.get("n"), g.get("m"), g.list("a").len()), (30.0, 4.0, 8));
    let g = Game::lines("  list a 1, 1, 1, 1\n  n = 0", "for each item in a\n  n += 1\n  remove item from a");
    assert_eq!((g.get("n"), g.list("a").len()), (2.0, 2));
}

#[test]
fn lists_can_have_words() {
    let g = Game::lines("  list items \"Sword\", \"apple\"\n  list bag\n  text = \"\"\n  one = \"\"", "add \"Bow\" to items\nsort items\ntext = \"{items}\"\none = items[2] + \"!\"\nadd one to bag\nitems[1] += \"s\"\nif has(items, \"Sword\")\n  remove \"Sword\" from items\nfor each item in items\n  add item to bag\nshow \"{bag} {count(bag)}\"");
    assert_eq!(g.words("items"), ["apples", "Bow"]);
    assert_eq!(g.words("bag"), ["Bow!", "apples", "Bow"]);
    assert_eq!(&*words_of(g.get("text")), "apple, Bow, Sword");
    assert_eq!(g.ctx.host.shown.as_deref(), Some("Bow!, apples, Bow 3"));
    let g = Game::lines("  list a 1.256, 2\n  list e of words", "show \"{a}|{e}|{e[4]}\"");
    assert_eq!(g.ctx.host.shown.as_deref(), Some("1.26, 2||"));
}

#[test]
fn four_berries_read_a_list_at_the_same_time() {
    let text = "game\n  list speeds 10, 20, 30\nberry A\n  n = 0\n  every frame\n    x = speeds[n] + count(speeds)\n";
    let program = Program::new(&[text]).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(program.blocks[0].wide);
    let mut ctx = Ctx::new(&program, 1);
    let columns = &program.kinds[0].columns;
    let mut table: Vec<Vec<f32>> = columns.iter().map(|c| vec![c.1; 7]).collect();
    table[columns.iter().position(|c| c.0 == "n").unwrap()] = vec![1.0, 2.0, 3.0, 4.0, 0.0, -1.0, 2.0];
    let mut me: Vec<*mut f32> = table.iter_mut().map(|c| c.as_mut_ptr()).collect();
    me.shrink_to_fit();
    unsafe { program.run(0, &mut ctx, &me, &[], 0, 7) };
    assert_eq!(table[0], [13.0, 23.0, 33.0, 3.0, 3.0, 3.0, 23.0]);
}

#[test]
fn old_names_still_work() {
    let g = Game::lines("  add = 1\n  sort = 2\n  clear = 3\n  item = 4\n  list a 4, 5", "add += 1\nsort = add * 2\nclear -= 1\nremove item from a");
    assert_eq!((["add", "sort", "clear"].map(|n| g.get(n)), g.list("a")), ([2.0, 4.0, 2.0], &[5.0][..]));
}

#[test]
fn mistakes_are_explained() {
    for (settings, lines, says) in [
        ("  list a", "add 5 to b", "no list called \"b\""),
        ("  list a 1", "a = 5", "is a list"),
        ("  list a 1\n  x = 0", "x = a + 1", "is a list"),
        ("  list a 1", "add \"b\" to a", "list a of words"),
        ("  list a \"b\"", "add 5 to a", "list of words"),
        ("  list a 1, \"b\"", "clear a", "only have one of them"),
        ("  list a \"b\"\n  x = 0", "x = sum(a)", "needs numbers"),
        ("  list a\n  a = 5", "clear a", "already there"),
        ("  list a", "add 5", "add 5 to scores"),
        ("  list a", "for each item\n  clear a", "Which list?"),
        ("  list a\n  x = 0", "x = a[1", "closing ]"),
        ("  list a\n  x = 0", "x = has(a)", "has(scores, 5)"),
    ] {
        let found = wrong(settings, lines);
        assert!(found.contains(says), "{found}\n{lines}");
    }
    let Err(e) = Program::new(&["game\n  size 100 100\nberry A\n  list a 1\n"]) else { panic!() };
    assert!(e.message.contains("under \"game\""));
}
