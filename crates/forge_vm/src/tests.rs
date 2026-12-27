use super::*;
use forge_lang::api::find_api;

/// Records `print` output; everything else returns nil.
#[derive(Default)]
struct Rec {
    out: Vec<String>,
    spawned: usize,
    despawned: usize,
}

impl Host for Rec {
    fn call(&mut self, id: u16, ctx: &Ctx, args: &[Value]) -> Value {
        if id == find_api("print").unwrap().0 {
            self.out.push(args[0].to_string());
        } else if id == find_api("x").unwrap().0 {
            return Value::Num(ctx.inst as f64);
        }
        Value::Nil
    }
    fn spawned(&mut self, _: InstanceId, _: usize, _: Option<InstanceId>) {
        self.spawned += 1;
    }
    fn despawned(&mut self, _: InstanceId) {
        self.despawned += 1;
    }
    fn log(&mut self, msg: &str) {
        self.out.push(format!("LOG {msg}"));
    }
}

fn run(src: &str, frames: usize) -> (Vm, Rec) {
    let prog = forge_lang::build(src).unwrap_or_else(|e| panic!("{e}"));
    let mut vm = Vm::new(&prog);
    let mut host = Rec::default();
    vm.start(&mut host);
    for _ in 0..frames {
        vm.frame(&mut host, 1.0 / 60.0);
    }
    (vm, host)
}

#[test]
fn arithmetic_and_strings() {
    let (_, h) = run(
        r#"sprite A { when start {
            var a = 7
            print(a * 2 + 1)
            print(a % 3)
            print(-7 % 3)
            print("score: " + a)
            print(10 / 4)
            print(1 == "1.0")
            print("Apple" < "banana")
            print(len("héllo"))
            print(not (a > 3 and a < 5) or false)
        } }"#,
        1,
    );
    assert_eq!(h.out, ["15", "1", "2", "score: 7", "2.5", "true", "true", "5", "true"]);
}

#[test]
fn procedures_and_recursion() {
    let (_, h) = run(
        r#"sprite A {
            fn fib(n) {
                if n < 2 { return n }
                return fib(n - 1) + fib(n - 2)
            }
            fn greet(name) { print("hi " + name) }
            when start {
                print(fib(20))
                greet("bob")
            }
        }"#,
        1,
    );
    assert_eq!(h.out, ["6765", "hi bob"]);
}

#[test]
fn loops_and_lists() {
    let (_, h) = run(
        r#"sprite A { when start {
            var l = []
            var i = 0
            repeat 5 {
                push(l, i * i)
                i += 1
            }
            print(l)
            var total = 0
            var j = 0
            while j < len(l) {
                total += get(l, j)
                j += 1
            }
            print(total)
            print(join(split("a,b,c", ","), "-"))
            print(index_of(l, 9))
            print(remove(l, 0))
            print(len(l))
        } }"#,
        1,
    );
    assert_eq!(h.out, ["[0, 1, 4, 9, 16]", "30", "a-b-c", "3", "0", "4"]);
}

#[test]
fn forever_yields_every_frame() {
    let (vm, _) = run(
        r#"global n = 0
        sprite A { when start { forever { n += 1 } } }"#,
        10,
    );
    assert_eq!(vm.global("n").unwrap().num(), 10.0);
}

#[test]
fn wait_seconds() {
    let (vm, _) = run(
        r#"global n = 0
        sprite A { when start { wait 0.5  n = 1 } }"#,
        29,
    );
    assert_eq!(vm.global("n").unwrap().num(), 0.0);
    let (vm, _) = run(
        r#"global n = 0
        sprite A { when start { wait 0.5  n = 1 } }"#,
        31,
    );
    assert_eq!(vm.global("n").unwrap().num(), 1.0);
}

#[test]
fn broadcast_and_wait_until() {
    let (vm, h) = run(
        r#"global ready = false
        global got = 0
        sprite A { when start { wait 0.1  ready = true  broadcast "go" } }
        sprite B {
            when start { wait until ready  print("B saw ready") }
            when message "go" { got += 1  print("B got go") }
        }"#,
        20,
    );
    assert_eq!(vm.global("got").unwrap().num(), 1.0);
    assert!(h.out.contains(&"B got go".to_string()));
    assert!(h.out.contains(&"B saw ready".to_string()));
}

#[test]
fn clones_have_own_vars_and_can_delete() {
    let (vm, h) = run(
        r#"global alive = 0
        sprite Bullet {
            var life = 3
            when start { repeat 4 { clone() } }
            when cloned {
                alive += 1
                life = my_id()
                repeat 3 { wait 0 }
                alive -= 1
                delete_clone()
                print("unreachable")
            }
        }"#,
        2,
    );
    assert_eq!(vm.global("alive").unwrap().num(), 4.0);
    assert_eq!(vm.stats().instances, 5);
    let ids: Vec<_> = vm.instances().map(|(id, _)| id).collect();
    assert_eq!(vm.var(ids[2], "life").unwrap().num(), ids[2] as f64);
    assert_eq!(h.spawned, 5);

    let (vm, h) = run(
        r#"global alive = 0
        sprite Bullet {
            when start { repeat 4 { clone() } }
            when cloned { alive += 1  repeat 3 { wait 0 }  alive -= 1  delete_clone()  print("unreachable") }
        }"#,
        10,
    );
    assert_eq!(vm.global("alive").unwrap().num(), 0.0);
    assert_eq!(vm.stats().instances, 1);
    assert_eq!(h.despawned, 4);
    assert!(!h.out.iter().any(|s| s == "unreachable"));
}

#[test]
fn runaway_loop_does_not_freeze() {
    let (vm, _) = run(
        r#"global n = 0
        sprite A { when start { while true { n += 1 } } }"#,
        2,
    );
    assert_eq!(vm.global("n").unwrap().num(), 2.0 * LOOP_BUDGET as f64);
}

#[test]
fn recursion_limit_is_reported() {
    let (_, h) = run(r#"sprite A { fn f() { f() } when start { f() } }"#, 1);
    assert!(h.out[0].contains("too much recursion"), "{:?}", h.out);
}

#[test]
fn tick_and_key_events() {
    let prog = forge_lang::build(
        r#"global ticks = 0
        global jumps = 0
        sprite A {
            when tick { ticks += 1 }
            when key "Space" { jumps += 1 }
        }"#,
    )
    .unwrap();
    let mut vm = Vm::new(&prog);
    let mut h = NullHost;
    vm.start(&mut h);
    for f in 0..5 {
        if f == 2 {
            vm.key_pressed("space");
        }
        vm.frame(&mut h, 0.016);
    }
    assert_eq!(vm.global("ticks").unwrap().num(), 5.0);
    assert_eq!(vm.global("jumps").unwrap().num(), 1.0);
}

#[test]
fn random_is_deterministic_with_seed_and_in_range() {
    let src = r#"global l = []
        sprite A { when start { repeat 200 { push(l, random(1, 6)) } } }"#;
    let prog = forge_lang::build(src).unwrap();
    let collect = || {
        let mut vm = Vm::new(&prog);
        vm.seed(42);
        vm.start(&mut NullHost);
        vm.frame(&mut NullHost, 0.016);
        vm.global("l").unwrap().to_string()
    };
    let a = collect();
    assert_eq!(a, collect());
    let prog_vals: Vec<f64> = a.trim_matches(['[', ']']).split(", ").map(|s| s.parse().unwrap()).collect();
    assert!(prog_vals.iter().all(|&v| (1.0..=6.0).contains(&v) && v.fract() == 0.0));
    assert!(prog_vals.contains(&1.0) && prog_vals.contains(&6.0));
}

#[test]
fn host_ctx_reaches_api() {
    let (_, h) = run(r#"sprite A { when start { print(x()) } } sprite B { when start { print(x()) } }"#, 1);
    assert_eq!(h.out, ["0", "1"]);
}
