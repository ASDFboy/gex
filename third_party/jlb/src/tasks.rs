// Tasks: functions running side by side.
//
//     t = START walk(hero)      starts walk(hero) as a task and goes straight on
//     AWAIT(t)                  waits for it to finish and gives back what it returned
//     DONE(t)                   TRUE once it has finished
//     CANCEL(t)                 stops it
//
// Tasks take turns: one runs at a time, and it hands over to the next after SLICE
// statements, or sooner when it WAITs or AWAITs. Turns go round in order, so the same
// program does the same thing every time (unless it WAITs for real time to pass), and
// two tasks can never change a variable at the same moment.
//
// An error in a task goes to whatever is AWAITing that task, where TRY can catch it.
// When nothing is, it stops the whole program, like an error anywhere else (so does
// END): the program's own code gets the next turn and stops there.
//
// Each task runs on its own thread, so it can pause anywhere, even deep inside its own
// function calls, but only the thread holding the baton touches the interpreter. The
// interpreter's values use Rc, which isn't meant to cross threads; that's sound here
// because the baton (a mutex and condition variable) means only one thread ever uses
// them at a time, with each hand-over ordering everything before it.
//
// A browser has no threads. There (`Interp::inline_tasks`) a task is a future instead, made of
// the same interpreter code turned into async functions (build.rs): each turn polls it until
// it WAITs, AWAITs or has run a slice. The one difference: a function that a host's command
// calls (GEX's EMIT, say) can't WAIT there, since the command itself can't stop halfway.

use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::ast::FuncDecl;
use crate::interp::{Frame, Interp};
use crate::value::*;

const HOST_WAIT: &str = "WAIT and AWAIT can't pause an event (the whole game would stop): put the waiting part in its own function and run it with START, e.g. START intro()";

const NESTED_WAIT: &str = "WAIT and AWAIT can't pause a function that a command called (in a browser): run it with START instead";

/// Statements a task runs before the next one gets a turn.
pub const SLICE: u32 = 1000;

/// What a TASK value refers to.
pub struct TaskHandle {
    pub id: usize,
    pub name: Rc<str>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Ready,
    /// Asleep until this time on the task clock (see `Interp::task_clock`).
    Sleeping(f64),
    Awaiting(usize),
    Finished,
}

pub struct TaskRec {
    pub name: Rc<str>,
    pub state: State,
    pub cancelled: bool,
    pub result: Value,
    /// While the task isn't running: its function calls.
    pub frames: Vec<Frame>,
    pub try_depth: usize,
    /// An error from a task this one is AWAITing.
    pub error: Option<Fault>,
    /// A number the embedding program gives the tasks an event starts (the engine: which
    /// node they belong to). Tasks started by tasks inherit it.
    pub tag: u64,
    /// Not to have a turn now (see `run_tasks_but`).
    held: bool,
    /// The task itself, when tasks are inline and this isn't its turn.
    run: Option<Inline>,
}

impl TaskRec {
    fn new(name: Rc<str>) -> Self {
        TaskRec { name, state: State::Ready, cancelled: false, result: Value::Null, frames: Vec::new(), try_depth: 0, error: None, tag: 0, held: false, run: None }
    }
}

/// A piece of pausable code: one function call's body.
pub(crate) type Step = std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>;

/// A call running as pausable code: the bodies of the calls inside each other, the innermost
/// last, and where the outermost one's result goes.
struct Inline {
    calls: Vec<Step>,
    #[cfg_attr(not(any(target_arch = "wasm32", feature = "inline-tasks")), allow(dead_code))]
    result: Rc<std::cell::RefCell<Option<R<Value>>>>,
}

impl Drop for Inline {
    fn drop(&mut self) {
        // The innermost first.
        while self.calls.pop().is_some() {}
    }
}

/// Whether tasks run on the interpreter's own thread.
pub(crate) fn inline_wanted() -> bool {
    cfg!(target_arch = "wasm32") || (cfg!(feature = "inline-tasks") && std::env::var_os("JLB_INLINE_TASKS").is_some())
}

/// Whose turn it is.
pub struct Baton {
    turn: Mutex<usize>,
    cv: Condvar,
}

impl Baton {
    fn give(&self, to: usize) {
        *self.turn.lock().unwrap() = to;
        self.cv.notify_all();
    }
    fn wait_for(&self, me: usize) {
        let mut t = self.turn.lock().unwrap();
        while *t != me {
            t = self.cv.wait(t).unwrap();
        }
    }
}

/// Moves something to a task's thread. Only sound because of the baton (see the top).
struct SendIt<T>(T);
unsafe impl<T> Send for SendIt<T> {}

impl Interp {
    /// START: runs `func` with its inputs (already worked out) as a new task.
    pub fn start_task(&mut self, func: Rc<Function>, vals: Vec<Slot>, line: usize) -> R<Value> {
        if self.tasks.is_empty() {
            self.tasks.push(TaskRec::new(Rc::from("the program")));
            self.baton = Some(Arc::new(Baton { turn: Mutex::new(0), cv: Condvar::new() }));
        }
        let id = self.tasks.len();
        let name: Rc<str> = Rc::from(func.decl.name.as_deref().unwrap_or("FUNCTION"));
        let mut rec = TaskRec::new(name.clone());
        rec.tag = if self.current == 0 { self.event_tag } else { self.tasks[self.current].tag };
        // The task's first call, ready to go.
        rec.frames.push(Frame { func: Some(func.clone()), scopes: vec![OrdMap::new()], env: func.env.clone(), line, src: func.src.clone() });
        self.tasks.push(rec);
        #[cfg(any(target_arch = "wasm32", feature = "inline-tasks"))]
        if self.inline_tasks {
            let decl = func.decl.clone();
            self.tasks[id].run = Some(self.inline_call(&func, &decl, vals));
            return Ok(Value::Task(Rc::new(TaskHandle { id, name })));
        }
        let baton = self.baton.clone().unwrap();
        let job = SendIt((self as *mut Interp, func, vals, ScriptNames::here()));
        let names = crate::host::Names::here();
        let spawned = std::thread::Builder::new().stack_size(256 * 1024 * 1024).spawn(move || {
            let job = job;
            let (ptr, func, vals, script_names) = job.0;
            names.take_on();
            baton.wait_for(id);
            script_names.take_on();
            // SAFETY: this thread holds the baton, so nothing else is using the interpreter,
            // which lives until the program ends (and the program ends by exiting).
            let it = unsafe { &mut *ptr };
            let r = if it.tasks[id].cancelled { Ok(Value::Null) } else { it.run_task(&func, vals) };
            // (Let go while it's this thread's turn: an Rc isn't counted safely by two at once.)
            drop(func);
            crate::host::task_ends();
            ScriptNames::let_go();
            it.task_finished(id, r);
        });
        if spawned.is_err() {
            self.tasks.pop();
            return err("couldn't start another task (the computer is out of threads)");
        }
        Ok(Value::Task(Rc::new(TaskHandle { id, name })))
    }

    fn run_task(&mut self, func: &Rc<Function>, vals: Vec<Slot>) -> R<Value> {
        let decl = func.decl.clone();
        let r = self.run_call(func, &decl, vals);
        self.frames.clear();
        r
    }

    /// A task's function has ended: keep its result (an error or END goes to the
    /// program's own code, see the top), then hand over for good.
    fn task_finished(&mut self, id: usize, r: R<Value>) {
        self.keep_result(id, r);
        let next = match self.pick_next(id) {
            Ok(n) => n,
            Err(f) => {
                // Every other task is stuck: the program's code gets the error.
                self.task_fault.get_or_insert(f);
                0
            }
        };
        self.hand_over(id, next);
    }

    fn keep_result(&mut self, id: usize, r: R<Value>) {
        match r {
            Ok(v) => self.tasks[id].result = v,
            Err(Fault::Cancelled) => {}
            Err(Fault::Error(e)) => match self.tasks.iter().position(|t| t.state == State::Awaiting(id)) {
                Some(w) => self.tasks[w].error = Some(Fault::Error(e)),
                None => {
                    self.task_fault.get_or_insert(Fault::TaskError(e));
                }
            },
            Err(f) => {
                self.task_fault.get_or_insert(f);
            }
        }
        self.tasks[id].state = State::Finished;
        self.frames.clear();
    }

    /// Gives an inline task one turn: until it WAITs, AWAITs, has run a slice or ends.
    fn turn(&mut self, id: usize) {
        let Some(mut run) = self.tasks[id].run.take() else { return };
        let from = self.current;
        self.hand_over(from, id);
        let r = match self.tasks[id].cancelled {
            // (Whatever it was in the middle of ends here.)
            true => Some(Err(Fault::Cancelled)),
            false => self.go_on(&mut run, true),
        };
        match r {
            Some(r) => {
                drop(run);
                self.try_depth = 0;
                self.keep_result(id, r);
            }
            None => self.tasks[id].run = Some(run),
        }
        self.hand_over(id, from);
    }

    /// `take_turns` for the program's own code when tasks are inline: a turn for each task
    /// that's ready, until it's the program's again.
    fn inline_turns(&mut self) -> R<()> {
        let mut next = self.pick_next(0)?;
        while next != 0 {
            self.turn(next);
            next = self.pick_next(next).unwrap_or_else(|f| {
                self.task_fault.get_or_insert(f);
                0
            });
        }
        Ok(())
    }

    /// Lets the other tasks have a turn; comes back when it's this task's turn again.
    pub fn take_turns(&mut self) -> R<()> {
        let me = self.current;
        if self.inline_tasks {
            if me != 0 {
                return err(NESTED_WAIT);
            }
            self.inline_turns()?;
        } else {
            let next = self.pick_next(me)?;
            if next != me {
                self.hand_over(me, next);
                self.baton.clone().unwrap().wait_for(me);
                // Whoever handed back loaded this task's calls (see hand_over).
            }
        }
        self.steps = 0;
        if self.tasks[me].cancelled {
            return Err(Fault::Cancelled);
        }
        if me == 0 {
            if let Some(f) = self.task_fault.take() {
                return Err(f);
            }
        }
        Ok(())
    }

    /// Saves the running task's calls, loads the next one's, and gives it the baton.
    fn hand_over(&mut self, from: usize, to: usize) {
        self.tasks[from].frames = std::mem::take(&mut self.frames);
        self.tasks[from].try_depth = self.try_depth;
        self.frames = std::mem::take(&mut self.tasks[to].frames);
        self.try_depth = self.tasks[to].try_depth;
        self.current = to;
        self.steps = 0;
        self.baton.as_ref().unwrap().give(to);
    }

    /// The next task to run after `me`, in turn order (`me` itself last). When every
    /// task is WAITing, sleeps until the first one wakes.
    fn pick_next(&mut self, me: usize) -> R<usize> {
        loop {
            // A task's error goes straight to the program's own code.
            if self.task_fault.is_some() && self.tasks[0].state != State::Finished {
                self.tasks[0].state = State::Ready;
                return Ok(0);
            }
            let now = self.task_clock();
            for i in 0..self.tasks.len() {
                // (A cancelled one still gets its turn to end.)
                if self.tasks[i].held && !self.tasks[i].cancelled {
                    continue;
                }
                match self.tasks[i].state {
                    State::Sleeping(t) if t <= now => self.tasks[i].state = State::Ready,
                    State::Awaiting(x) if self.tasks[x].state == State::Finished => self.tasks[i].state = State::Ready,
                    _ => {}
                }
                // A cancelled task gets a turn to end.
                if self.tasks[i].cancelled && self.tasks[i].state != State::Finished {
                    self.tasks[i].state = State::Ready;
                }
            }
            let n = self.tasks.len();
            for k in 1..=n {
                let c = (me + k) % n;
                if self.tasks[c].state == State::Ready && (!self.tasks[c].held || self.tasks[c].cancelled) {
                    return Ok(c);
                }
            }
            // Run by a host's game loop: the host's own code (task 0) has the next turn.
            if self.game_clock.is_some() {
                return Ok(0);
            }
            let wake = self.tasks.iter().filter_map(|t| if let State::Sleeping(w) = t.state { Some(w) } else { None }).min_by(|a, b| a.total_cmp(b));
            match wake {
                Some(w) => {
                    use std::io::Write;
                    let _ = self.out.flush();
                    crate::time::sleep(Duration::from_secs_f64((w - now).clamp(0.0, 1e9)));
                }
                None => return err("every task is waiting for another one to finish (AWAIT), so none of them can go on"),
            }
        }
    }

    /// Counts a statement; every SLICE statements, the next task gets a turn.
    pub fn tick(&mut self) -> R<()> {
        self.steps += 1;
        // Under a host's game loop, the host's own code only hands over in `run_tasks`.
        if self.game_clock.is_some() && self.current == 0 {
            if self.steps >= SLICE {
                self.steps = 0;
            }
            return Ok(());
        }
        if self.steps >= SLICE {
            // (An inline task inside a command's call can't stop here: it goes on.)
            if self.inline_tasks && self.current != 0 {
                self.steps = 0;
                return Ok(());
            }
            self.take_turns()?;
        }
        Ok(())
    }

    /// WAIT(seconds) while there are tasks: the others run meanwhile.
    pub fn task_sleep(&mut self, secs: f64) -> R<()> {
        let me = self.current;
        if self.game_clock.is_some() && me == 0 {
            return err(HOST_WAIT);
        }
        self.tasks[me].state = State::Sleeping(self.task_clock() + secs.clamp(0.0, 1e9));
        let r = self.take_turns();
        self.tasks[me].state = State::Ready;
        r
    }

    fn task_id(&self, v: &Value, what: &str) -> R<usize> {
        match v {
            Value::Task(h) => Ok(h.id),
            o => err(format!("{} needs a TASK (from START), not a {}", what, o.type_name())),
        }
    }

    /// AWAIT(task) or AWAIT(table of tasks): waits for them, and gives back what they returned.
    pub fn await_tasks(&mut self, v: &Value) -> R<Value> {
        if let Value::Table(t, _) = v {
            let mut out = Vec::new();
            for s in &t.items {
                out.push(self.await_tasks(&s.borrow().clone())?);
            }
            return Ok(Value::new_table(Table::from_values(out)));
        }
        let id = self.task_id(v, "AWAIT")?;
        let me = self.current;
        if self.game_clock.is_some() && me == 0 && !self.shutting_down {
            return err(HOST_WAIT);
        }
        if id == me {
            return err("a task can't AWAIT itself (it would wait forever)");
        }
        while self.tasks[id].state != State::Finished {
            self.tasks[me].state = State::Awaiting(id);
            let r = self.take_turns();
            self.tasks[me].state = State::Ready;
            r?;
        }
        if let Some(f) = self.tasks[me].error.take() {
            return Err(f);
        }
        Ok(self.tasks[id].result.clone())
    }

    pub fn task_done(&self, v: &Value) -> R<bool> {
        let id = self.task_id(v, "DONE")?;
        Ok(self.tasks[id].state == State::Finished)
    }

    pub fn cancel_task(&mut self, v: &Value) -> R<()> {
        let id = self.task_id(v, "CANCEL")?;
        if id == self.current {
            return err("a task can't CANCEL itself; use RETURN to end it");
        }
        if self.tasks[id].state != State::Finished {
            self.tasks[id].cancelled = true;
            // Let it stop now, so it's DONE when CANCEL comes back.
            if self.inline_tasks {
                // (At most one turn: it ends as soon as it goes on. A task that is itself in the
                // middle of a turn ends when that comes back.)
                self.turn(id);
                return Ok(());
            }
            self.await_tasks(v)?;
        }
        Ok(())
    }

    /// After an error in Quick-try: stops every task that's still going.
    pub fn cancel_all_tasks(&mut self) {
        self.task_fault = None;
        for t in self.tasks.iter_mut().skip(1) {
            if t.state != State::Finished {
                t.cancelled = true;
            }
        }
        let _ = self.finish_tasks();
        self.task_fault = None;
        if !self.tasks.is_empty() {
            self.tasks[0].state = State::Ready;
        }
    }

    /// The program's own code has ended: let the tasks it started finish.
    pub fn finish_tasks(&mut self) -> R<()> {
        while let Some(id) = (1..self.tasks.len()).find(|&i| self.tasks[i].state != State::Finished) {
            self.await_tasks(&Value::Task(Rc::new(TaskHandle { id, name: self.tasks[id].name.clone() })))?;
        }
        Ok(())
    }
}

impl Interp {
    /// Seconds on the clock WAIT uses: the host's game clock when it runs the tasks, else real time.
    pub fn task_clock(&self) -> f64 {
        match self.game_clock {
            Some(t) => t,
            None => self.start.elapsed().as_secs_f64(),
        }
    }

    /// For a host's game loop: gives every task that's ready one turn (until it WAITs, AWAITs
    /// or has run a slice), with `clock` as the time WAIT counts in. Comes back right after.
    pub fn run_tasks(&mut self, clock: f64) -> R<()> {
        self.game_clock = Some(clock);
        if self.tasks.len() <= 1 || self.current != 0 {
            return Ok(());
        }
        let r = self.take_turns();
        // (What they PRINTed shows now, not with the next event's.)
        use std::io::Write;
        let _ = self.out.flush();
        r
    }

    /// `run_tasks`, with the tasks of some tags held where they are (a paused game's objects):
    /// they get no turn, and `passed`, the clock's time since the last run, doesn't count for
    /// their WAITs.
    pub fn run_tasks_but(&mut self, clock: f64, held: &[u64], passed: f64) -> R<()> {
        for t in self.tasks.iter_mut().skip(1) {
            t.held = held.contains(&t.tag);
            if let (true, State::Sleeping(until)) = (t.held, &mut t.state) {
                *until += passed;
            }
        }
        let r = self.run_tasks(clock);
        for t in &mut self.tasks {
            t.held = false;
        }
        r
    }

    /// The tag of the task running now (None for the host's own calls).
    pub fn running_tag(&self) -> Option<u64> {
        (self.current != 0).then(|| self.tasks[self.current].tag)
    }

    /// Tags of the tasks that haven't finished.
    pub fn live_task_tags(&self) -> Vec<u64> {
        self.tasks.iter().skip(1).filter(|t| t.state != State::Finished).map(|t| t.tag).collect()
    }

    /// Stops the tasks with this tag (at their next turn).
    pub fn cancel_tagged(&mut self, tag: u64) {
        for t in self.tasks.iter_mut().skip(1) {
            if t.tag == tag && t.state != State::Finished {
                t.cancelled = true;
            }
        }
    }

    /// Ends every task, so their threads finish (call before dropping the interpreter).
    pub fn shutdown_tasks(&mut self) {
        if self.tasks.len() <= 1 || self.current != 0 {
            return;
        }
        self.game_clock.get_or_insert(0.0);
        self.shutting_down = true;
        self.cancel_all_tasks();
        self.shutting_down = false;
    }
}

#[cfg(not(any(target_arch = "wasm32", feature = "inline-tasks")))]
impl Interp {
    #[inline(always)]
    pub(crate) fn call_body(&mut self, func: &Rc<Function>, decl: &Rc<FuncDecl>, vals: Vec<Slot>) -> R<Value> {
        self.run_call(func, decl, vals)
    }
    fn go_on(&mut self, _: &mut Inline, _: bool) -> Option<R<Value>> {
        None
    }
}

/// Calls inside each other before the next ones run as pausable code.
#[cfg(any(target_arch = "wasm32", feature = "inline-tasks"))]
const NEST: u32 = 80;

/// Pausable code: what inline tasks run, and calls too deep inside each other for a browser's
/// small stack (about 600 of them filled it, and that ends the whole page). Each call's body is
/// a future of its own on a list (`Inline`), not on the stack: a body that calls a function
/// leaves the new body in `hop` and stops; `go_on` runs that one, then goes on with the caller.
#[cfg(any(target_arch = "wasm32", feature = "inline-tasks"))]
impl Interp {
    fn inline_call(&mut self, func: &Rc<Function>, decl: &Rc<FuncDecl>, vals: Vec<Slot>) -> Inline {
        let result = Rc::new(std::cell::RefCell::new(None));
        let (ptr, func, decl, out) = (self as *mut Interp, func.clone(), decl.clone(), result.clone());
        let body = async move {
            // SAFETY: only `go_on` polls this, and it doesn't touch the interpreter until the
            // poll comes back. The interpreter outlives it (a task lives inside it, a deep
            // call ends before `call_body` does).
            let it = unsafe { &mut *ptr };
            let r = it.run_call_t(&func, &decl, vals).await;
            *out.borrow_mut() = Some(r);
        };
        Inline { calls: vec![Box::pin(body)], result }
    }

    /// Runs pausable code until it ends (its result) or stops at a WAIT (None; only with
    /// `can_pause`).
    fn go_on(&mut self, run: &mut Inline, can_pause: bool) -> Option<R<Value>> {
        let before = std::mem::replace(&mut self.can_pause, can_pause);
        while let Some(call) = run.calls.last_mut() {
            // (The code about to run changes this interpreter through its own pointer: without
            // this the compiler takes it that nothing here changes, and `hop` reads as empty.)
            std::hint::black_box(self as *mut Interp);
            match call.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
                std::task::Poll::Ready(()) => {
                    run.calls.pop();
                }
                std::task::Poll::Pending => match self.hop.take() {
                    Some(inner) => run.calls.push(inner),
                    None => {
                        self.can_pause = before;
                        return None;
                    }
                },
            }
        }
        self.can_pause = before;
        run.result.borrow_mut().take()
    }

    /// Runs a call's body: on the stack, or as pausable code when that's getting full.
    pub(crate) fn call_body(&mut self, func: &Rc<Function>, decl: &Rc<FuncDecl>, vals: Vec<Slot>) -> R<Value> {
        self.nest += 1;
        let r = match self.nest {
            n if n < NEST || !self.inline_tasks => self.run_call(func, decl, vals),
            // (Commands calling functions that use commands...: these do fill the stack.)
            n if n > NEST + 20 => err("too many function calls inside each other (is a function calling itself forever?)"),
            _ => {
                let mut run = self.inline_call(func, decl, vals);
                self.go_on(&mut run, false).unwrap_or(Ok(Value::Null))
            }
        };
        self.nest -= 1;
        r
    }

    /// `call_body` in pausable code.
    pub(crate) async fn call_body_t(&mut self, func: &Rc<Function>, decl: &Rc<FuncDecl>, vals: Vec<Slot>) -> R<Value> {
        let mut inner = self.inline_call(func, decl, vals);
        self.hop = inner.calls.pop();
        stop_once().await;
        let r = inner.result.borrow_mut().take();
        r.unwrap_or(Ok(Value::Null))
    }

    /// `take_turns` inside an inline task: stops here until its next turn.
    async fn pause_t(&mut self) -> R<()> {
        stop_once().await;
        self.steps = 0;
        match self.tasks[self.current].cancelled {
            true => Err(Fault::Cancelled),
            false => Ok(()),
        }
    }

    /// `tick` in an inline task.
    pub(crate) async fn tick_t(&mut self) -> R<()> {
        self.steps += 1;
        if self.steps < SLICE {
            return Ok(());
        }
        match self.can_pause {
            true => self.pause_t().await,
            // (A deep call in the program's own code.)
            false => self.tick(),
        }
    }

    /// Runs a built-in command in an inline task: the ones that wait stop it here.
    pub(crate) async fn builtin_t(&mut self, name: &'static str, a: Vec<Value>) -> R<Value> {
        let me = self.current;
        match (name, a.as_slice()) {
            _ if !self.can_pause => crate::builtins::call(self, name, a),
            ("WAIT", [Value::Num(secs)]) => {
                use std::io::Write;
                let _ = self.out.flush();
                self.tasks[me].state = State::Sleeping(self.task_clock() + secs.to_f64().clamp(0.0, 1e9));
                let r = self.pause_t().await;
                self.tasks[me].state = State::Ready;
                r.map(|_| Value::Null)
            }
            ("AWAIT", [v]) => Box::pin(self.await_t(v)).await,
            _ => crate::builtins::call(self, name, a),
        }
    }

    /// `await_tasks` in an inline task.
    async fn await_t(&mut self, v: &Value) -> R<Value> {
        if let Value::Table(t, _) = v {
            let mut out = Vec::new();
            for s in &t.items {
                let one = s.borrow().clone();
                out.push(Box::pin(self.await_t(&one)).await?);
            }
            return Ok(Value::new_table(Table::from_values(out)));
        }
        let id = self.task_id(v, "AWAIT")?;
        let me = self.current;
        if id == me {
            return err("a task can't AWAIT itself (it would wait forever)");
        }
        while self.tasks[id].state != State::Finished {
            self.tasks[me].state = State::Awaiting(id);
            let r = self.pause_t().await;
            self.tasks[me].state = State::Ready;
            r?;
        }
        if let Some(f) = self.tasks[me].error.take() {
            return Err(f);
        }
        Ok(self.tasks[id].result.clone())
    }
}

/// Stops pausable code here once.
#[cfg(any(target_arch = "wasm32", feature = "inline-tasks"))]
async fn stop_once() {
    let mut stopped = false;
    std::future::poll_fn(|_| match std::mem::replace(&mut stopped, true) {
        false => std::task::Poll::Pending,
        true => std::task::Poll::Ready(()),
    })
    .await
}
