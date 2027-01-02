//! The process an extension runs in. It has a script engine, a line to Smooth and nothing else: whatever a script wants from the
//! outside it asks for in a line of JSON, and Smooth decides. So nothing here has to be trusted, and nothing here checks.
#![windows_subsystem = "windows"]
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::{module::Declared, CatchResultExt, Context, Ctx, Error, Function, Module, Object, Persistent, Runtime, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::rc::Rc;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

const MEMORY: usize = 32 << 20;
const STACK: usize = 512 << 10;
/// How long a script may take for one thing, and to begin.
const TURN: Duration = Duration::from_millis(500);
const START: Duration = Duration::from_secs(2);

/// What an extension can import under the name `smooth`.
const LIBRARY: &str = include_str!("smooth.js");

type Files = Rc<RefCell<HashMap<String, String>>>;

/// `./lib/a.js`, seen from `b/c.js`.
fn join(base: &str, name: &str) -> Option<String> {
    let mut at: Vec<&str> = base.split('/').collect();
    at.pop();
    for p in name.split('/') {
        match p {
            "." => {}
            ".." => {
                at.pop()?;
            }
            p => at.push(p),
        }
    }
    Some(at.join("/"))
}

type Lost = (Persistent<Value<'static>>, String);

struct Found(Files);
impl Resolver for Found {
    fn resolve<'js>(&mut self, _: &Ctx<'js>, base: &str, name: &str, _: Option<ImportAttributes<'js>>) -> rquickjs::Result<String> {
        if name == "smooth" {
            return Ok(name.into());
        }
        // Smooth itself asks for the first one, by its full name.
        let path = if name.starts_with('.') { join(base, name) } else { (base == "smooth").then(|| name.to_string()) };
        path.filter(|p| self.0.borrow().contains_key(p)).ok_or_else(|| Error::new_resolving(base.to_string(), name.to_string()))
    }
}
struct Read(Files);
impl Loader for Read {
    fn load<'js>(&mut self, c: &Ctx<'js>, name: &str, _: Option<ImportAttributes<'js>>) -> rquickjs::Result<Module<'js, Declared>> {
        let source = self.0.borrow().get(name).cloned().ok_or_else(|| Error::new_loading(name.to_string()))?;
        Module::declare(c.clone(), name, source)
    }
}

fn say(line: &str) {
    let mut o = std::io::stdout().lock();
    // Nobody listens any more: then there is nothing left to do either.
    if o.write_all(line.as_bytes()).and_then(|_| o.write_all(b"\n")).and_then(|_| o.flush()).is_err() {
        std::process::exit(0);
    }
}

/// The time a script has until it is stopped.
#[derive(Clone, Default)]
struct Limit(Rc<Cell<Option<Instant>>>);
impl Limit {
    fn give(&self, t: Duration) {
        self.0.set(Some(Instant::now() + t));
    }
    fn over(&self) -> bool {
        self.0.get().is_some_and(|t| Instant::now() > t)
    }
}

fn main() {
    let rt = Runtime::new().expect("an engine");
    rt.set_memory_limit(MEMORY);
    rt.set_max_stack_size(STACK);
    let limit = Limit::default();
    let l = limit.clone();
    rt.set_interrupt_handler(Some(Box::new(move || l.over())));
    // What went wrong in a promise that nobody has looked after by the end of the turn.
    let lost: Rc<RefCell<Vec<Lost>>> = Default::default();
    let l = lost.clone();
    rt.set_host_promise_rejection_tracker(Some(Box::new(move |c, promise, reason, handled| {
        let promise = Persistent::save(&c, promise);
        let mut l = l.borrow_mut();
        if handled {
            l.retain(|p| p.0 != promise);
        } else if l.len() < 20 {
            l.push((promise, words(&reason)));
        }
    })));
    let files = Files::default();
    rt.set_loader(Found(files.clone()), Read(files.clone()));
    let cx = Context::full(&rt).expect("a context");

    let (to, lines) = channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines().map_while(Result::ok) {
            if to.send(l).is_err() {
                break;
            }
        }
    });

    // The library takes this off the script's table and leaves its two ends here.
    let hooks = cx.with(|c| {
        let native = Object::new(c.clone())?;
        native.set("say", Function::new(c.clone(), |line: String| say(&line))?)?;
        native.set("file", Function::new(c.clone(), move |name: String, text: String| files.borrow_mut().insert(name, text).is_some())?)?;
        c.globals().set("native", native.clone())?;
        Module::evaluate(c.clone(), "smooth", LIBRARY)?.finish::<()>()?;
        rquickjs::Result::Ok(Persistent::save(&c, native))
    });
    let hooks = hooks.expect("the library");

    let mut first = true;
    let mut wait = None;
    loop {
        let line = match wait {
            Some(ms) => lines.recv_timeout(Duration::from_millis(ms)),
            None => lines.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let line = match line {
            Ok(l) => Some(l),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        limit.give(if std::mem::take(&mut first) { START } else { TURN });
        enter(&cx, &hooks, &limit, "hear", line);
        // Promises that have been kept, and those that follow from them.
        loop {
            match rt.execute_pending_job() {
                Ok(true) => {}
                Ok(false) => break,
                Err(e) => cx.with(|c| {
                    drop(e);
                    wrong(&c, &limit, &describe(&c));
                }),
            }
            if limit.over() {
                cx.with(|c| wrong(&c, &limit, "promises that lead to ever more promises"));
                break;
            }
        }
        for (_, text) in lost.take() {
            cx.with(|c| wrong(&c, &limit, &text));
        }
        // A view may still be drawn after something else has taken too long.
        limit.give(TURN);
        wait = enter(&cx, &hooks, &limit, "turn", None).map(|ms| ms.clamp(0.0, 86_400_000.0).ceil() as u64);
        if rt.is_job_pending() {
            wait = Some(0);
        }
    }
}

/// Call one of the two things the library has for us. Gives the time until it wants to be called again.
fn enter(cx: &Context, hooks: &Persistent<Object<'static>>, limit: &Limit, what: &str, line: Option<String>) -> Option<f64> {
    cx.with(|c| {
        let f: Function = hooks.clone().restore(&c).ok()?.get(what).ok()?;
        match f.call::<_, Option<f64>>((line,)).catch(&c) {
            Ok(ms) => ms,
            Err(e) => {
                wrong(&c, limit, &e.to_string());
                None
            }
        }
    })
}
fn describe(c: &Ctx) -> String {
    words(&c.catch())
}
fn words(e: &Value) -> String {
    match e.as_exception() {
        Some(e) => e.to_string(),
        // The engine has no room left for more than this.
        None if e.is_null() => "out of memory".into(),
        None => e.as_string().and_then(|s| s.to_string().ok()).unwrap_or_else(|| format!("{e:?}")),
    }
}
fn wrong(c: &Ctx, limit: &Limit, text: &str) {
    let text = if limit.over() { format!("stopped, because it took longer than {} ms\n{text}", TURN.as_millis()) } else { text.to_string() };
    limit.give(TURN);
    let quoted = c.json_stringify(text).ok().flatten().and_then(|s| s.to_string().ok());
    say(&format!("{{\"say\":\"failed\",\"text\":{}}}", quoted.as_deref().unwrap_or("\"out of memory\"")));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_stay_in_the_folder() {
        assert_eq!(join("main.js", "./a.js").as_deref(), Some("a.js"));
        assert_eq!(join("lib/b.js", "../a.js").as_deref(), Some("a.js"));
        assert_eq!(join("main.js", "../a.js"), None);
    }
}
