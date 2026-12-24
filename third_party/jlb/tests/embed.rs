// The library side: loading files, calling their functions, host commands.

use std::io::Write;
use std::sync::{Arc, Mutex};

use jlb::embed::{as_f64, fault_report, named_table, num, table_get};
use jlb::host::{self, Host};
use jlb::{Interp, Value, R};

struct Shared(Arc<Mutex<Vec<u8>>>);
impl Write for Shared {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Game {
    spawned: Arc<Mutex<Vec<String>>>,
}
impl Host for Game {
    fn call(&mut self, _it: &mut Interp, name: &'static str, a: Vec<Value>) -> Result<R<Value>, Vec<Value>> {
        match name {
            "SPAWN" => {
                self.spawned.lock().unwrap().push(format!("{}", jlb::value::display(&a[0])));
                Ok(Ok(num(7.0)))
            }
            "KEY_DOWN" => Ok(Ok(Value::Bool(true))),
            _ => Err(a),
        }
    }
}

#[test]
fn modules_hosts_and_calls() {
    host::register(&["SPAWN"]);
    let dir = std::env::temp_dir().join("jlb-embed-test");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("player.jlb");
    std::fs::write(
        &file,
        "hp = 10\nDEF on_step(dt) {\n    self.x += dt * 2\n    GLOBAL hp -= 1\n    IF KEY_DOWN(\"left\") { PRINT(\"left\") }\n    RETURN SPAWN(\"bullet\")\n}\n",
    )
    .unwrap();

    let out = Arc::new(Mutex::new(Vec::new()));
    let spawned = Arc::new(Mutex::new(Vec::new()));
    let mut it = Interp::embedded(dir.clone());
    it.set_output(Box::new(Shared(out.clone())));
    it.host = Some(Box::new(Game { spawned: spawned.clone() }));

    let me = named_table(vec![("x", num(1.0))]);
    let a = it.load_module(&file, &[("self", me.clone())]).unwrap();
    let b = it.load_module(&file, &[("self", named_table(vec![("x", num(0.0))]))]).unwrap();
    let f = Interp::env_get(&a, "on_step").unwrap();
    let r = it.call_value(&f, vec![num(0.5)]).unwrap();
    assert_eq!(as_f64(&r), Some(7.0));
    // The table given as `self` is shared, so the host sees the change.
    assert_eq!(as_f64(&table_get(&Interp::env_get(&a, "self").unwrap(), "x").unwrap()), Some(2.0));
    assert_eq!(as_f64(&Interp::env_get(&a, "hp").unwrap()), Some(9.0));
    assert_eq!(as_f64(&Interp::env_get(&b, "hp").unwrap()), Some(10.0), "each load has its own variables");
    assert_eq!(String::from_utf8(out.lock().unwrap().clone()).unwrap(), "left\n");
    assert_eq!(spawned.lock().unwrap().as_slice(), ["bullet"]);

    // Errors come back as reports with the file and line.
    std::fs::write(dir.join("bad.jlb"), "DEF on_step() {\n    x = 1 + TRUE\n}\n").unwrap();
    let e = it.load_module(&dir.join("bad.jlb"), &[]).unwrap();
    let f = Interp::env_get(&e, "on_step").unwrap();
    let report = fault_report(&it.call_value(&f, vec![]).unwrap_err()).unwrap();
    assert!(report.contains("bad.jlb, line 2"), "{}", report);

    // Stopping from outside.
    std::fs::write(dir.join("loop.jlb"), "DEF on_step() {\n    WHILE TRUE { }\n}\n").unwrap();
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    it.cancel = Some(flag.clone());
    let l = it.load_module(&dir.join("loop.jlb"), &[]).unwrap();
    flag.store(true, std::sync::atomic::Ordering::Relaxed);
    let f = Interp::env_get(&l, "on_step").unwrap();
    assert!(fault_report(&it.call_value(&f, vec![]).unwrap_err()).is_none());
}

#[test]
fn a_host_can_let_names_have_capitals() {
    // The language's own rule stays: names are lowercase.
    assert!(jlb::lexer::lex("Score = 1").is_err());
    assert!(jlb::lexer::lex("MAX_SPEED = 1").is_err());
    host::any_case_names(true);
    let toks = jlb::lexer::lex("Score = MAX_SPEED + $Hp\nPRINT(Score)").unwrap_or_else(|e| panic!("{}", e.msg));
    let names: Vec<_> = toks.iter().map(|t| format!("{:?}", t.tok)).collect();
    let text = names.join(" ");
    assert!(text.contains("Name(\"Score\")") && text.contains("Name(\"MAX_SPEED\")") && text.contains("Name(\"Hp\")"), "{}", text);
    assert!(text.contains("Kw(\"PRINT\")"), "keywords in capitals stay keywords: {}", text);
    host::any_case_names(false);
    assert!(jlb::lexer::lex("Score = 1").is_err());
}

#[test]
fn a_host_can_hold_some_tasks() {
    let dir = std::env::temp_dir().join(format!("jlb-held-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("t.jlb");
    std::fs::write(&file, "n = 0\nDEF job() {\n    WAIT(1)\n    GLOBAL n += 1\n}\nDEF go() { START job() }\n").unwrap();
    let mut it = Interp::embedded(dir.clone());
    let mut envs = Vec::new();
    for tag in [1, 2] {
        let e = it.load_module(&file, &[]).unwrap();
        let go = Interp::env_get(&e, "go").unwrap();
        it.run_tasks(0.0).unwrap();
        it.event_tag = tag;
        it.call_value(&go, vec![]).unwrap();
        envs.push(e);
    }
    let n = |i: usize| as_f64(&Interp::env_get(&envs[i], "n").unwrap()).unwrap();
    it.run_tasks(0.5).unwrap();
    // The second is held for 2 seconds: they don't count for its WAIT.
    it.run_tasks_but(2.5, &[2], 2.0).unwrap();
    assert_eq!((n(0), n(1)), (1.0, 0.0));
    it.run_tasks(3.4).unwrap();
    assert_eq!(n(1), 0.0, "half a second of its wait was left");
    it.run_tasks(3.6).unwrap();
    assert_eq!(n(1), 1.0);
    // One held before its first turn doesn't keep the others from theirs.
    for (i, tag) in [1, 2].into_iter().enumerate() {
        let go = Interp::env_get(&envs[i], "go").unwrap();
        it.event_tag = tag;
        it.call_value(&go, vec![]).unwrap();
    }
    for i in 0..20 {
        it.run_tasks_but(4.0 + i as f64 * 0.1, &[2], 0.1).unwrap();
    }
    let n = |i: usize| as_f64(&Interp::env_get(&envs[i], "n").unwrap()).unwrap();
    assert_eq!((n(0), n(1)), (2.0, 1.0));
    it.shutdown_tasks();
}

#[test]
fn a_file_thats_done_with_is_freed_unless_its_functions_are_in_use() {
    let dir = std::env::temp_dir().join(format!("jlb-free-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let load = |it: &mut Interp, name: &str, text: &str| {
        let file = dir.join(name);
        std::fs::write(&file, text).unwrap();
        it.load_module(&file, &[]).unwrap()
    };
    let mut it = Interp::embedded(dir.clone());
    std::fs::write(dir.join("part.jlb"), "DEF part() { RETURN n }\n").unwrap();
    let e = load(&mut it, "plain.jlb", "IMPORT \"part.jlb\"\nn = [1, 2]\nDEF get() { RETURN part() }\n");
    let gone = std::rc::Rc::downgrade(&e);
    Interp::env_free(e);
    assert!(gone.upgrade().is_none(), "freed with its functions");
    // In a GLOBAL, or held by the host: it still works.
    let e = load(&mut it, "global.jlb", "n = 7\nDEF seven() { RETURN n }\nGLOBAL seven\n");
    Interp::env_free(e);
    let user = load(&mut it, "user.jlb", "DEF ask() { RETURN GLOBAL.seven() }\n");
    let ask = Interp::env_get(&user, "ask").unwrap();
    assert_eq!(as_f64(&it.call_value(&ask, vec![]).unwrap()), Some(7.0));
    let e = load(&mut it, "held.jlb", "n = 8\nDEF eight() { RETURN n }\n");
    let eight = Interp::env_get(&e, "eight").unwrap();
    Interp::env_free(e);
    assert_eq!(as_f64(&it.call_value(&eight, vec![]).unwrap()), Some(8.0));
}

struct Watch(Arc<Mutex<Vec<(String, usize)>>>);
impl Host for Watch {
    fn call(&mut self, it: &mut Interp, name: &'static str, a: Vec<Value>) -> Result<R<Value>, Vec<Value>> {
        if name != "WATCH_HERE" {
            return Err(a);
        }
        let v = host::eval_here(it, "speed + i").map(|v| jlb::value::display(&v)).unwrap_or_else(|e| e);
        self.0.lock().unwrap().push((v, jlb::value::script_name("speed").as_ptr() as usize));
        Ok(Ok(Value::Null))
    }
}

/// A START task has a thread of its own but uses the program's names: a table of its own would be
/// let go of when the thread ends, out of its turn, while the program counts the same names' users.
#[test]
fn a_task_uses_the_programs_names() {
    host::register(&["WATCH_HERE"]);
    let dir = std::env::temp_dir().join("jlb-embed-task-names");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("t.jlb");
    std::fs::write(&file, "DEF job(speed) {\n    FOR i IN 1 TO 2 { WATCH_HERE() }\n}\nDEF go() { START job(10) }\n").unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut it = Interp::embedded(dir.clone());
    it.host = Some(Box::new(Watch(seen.clone())));
    let env = it.load_module(&file, &[]).unwrap();
    let go = Interp::env_get(&env, "go").unwrap();
    for _ in 0..2 {
        it.call_value(&go, vec![]).unwrap();
        it.run_tasks(0.0).unwrap();
    }
    let speed = jlb::value::script_name("speed").as_ptr() as usize;
    let want = ["11", "12", "11", "12"].map(|v| (v.to_string(), speed));
    assert_eq!(seen.lock().unwrap().as_slice(), want);
    it.shutdown_tasks();
}
