use std::cell::Cell;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::rc::Weak;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

use rquickjs::CatchResultExt;
use rquickjs::Context;
use rquickjs::Ctx;
use rquickjs::Function;
use rquickjs::Module;
use rquickjs::Persistent;
use rquickjs::Runtime;
use rquickjs::Value;
use rquickjs::context::EvalOptions;
use rquickjs::function::IntoArgs;

use super::Callback;
use super::ExitRequest;
use super::LoadError;
use super::Output;
use crate::mouse_hotkeys::MouseSink;
use crate::state::AppState;

mod api;

const EXECUTION_LIMIT: Duration = Duration::from_secs(5);
const MEMORY_LIMIT: usize = 32 * 1024 * 1024;

// The event loops invoke callbacks on the same thread that loaded their script.
// Shared registrations carry an ID, keeping QuickJS values on that thread.
thread_local! {
  static VMS: RefCell<HashMap<u64, Weak<Vm>>> = RefCell::new(HashMap::new());
}

struct Vm {
  id: u64,
  next_callback: Cell<u64>,
  callbacks: RefCell<HashMap<u64, Persistent<Function<'static>>>>,
  context: Context,
  deadline: Rc<Cell<Option<Instant>>>,
  run_loop: Cell<bool>,
  exit: ExitRequest,
}

impl Vm {
  fn new() -> rquickjs::Result<Rc<Self>> {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(MEMORY_LIMIT);
    let deadline = Rc::new(Cell::new(None::<Instant>));
    let exit = ExitRequest::default();
    runtime.set_interrupt_handler(Some(Box::new({
      let deadline = Rc::clone(&deadline);
      let exit = exit.clone();
      move || {
        exit.code().is_some()
          || deadline
            .get()
            .is_some_and(|deadline| Instant::now() >= deadline)
      }
    })));
    let vm = Rc::new(Self {
      id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
      next_callback: Cell::new(0),
      callbacks: RefCell::new(HashMap::new()),
      context: Context::full(&runtime)?,
      deadline,
      run_loop: Cell::new(false),
      exit,
    });
    VMS.with_borrow_mut(|vms| vms.insert(vm.id, Rc::downgrade(&vm)));
    Ok(vm)
  }

  fn run(
    &self,
    execute: impl for<'js> FnOnce(Ctx<'js>) -> rquickjs::Result<()>,
  ) -> Result<(), String> {
    self.exit.run(|| {
      self.deadline.set(Some(Instant::now() + EXECUTION_LIMIT));
      let result = self.context.with(|ctx| {
        execute(ctx.clone())
          .catch(&ctx)
          .map_err(|error| error.to_string())?;
        if self.exit.code().is_some() {
          return Ok(());
        }
        ctx.drain_jobs().map_err(|error| {
          error.into_value(&ctx).map_or_else(
            |_| error.to_string(),
            |value| rquickjs::CaughtError::from_error(&ctx, ctx.throw(value)).to_string(),
          )
        })
      });
      self.deadline.set(None);
      result
    })
  }

  fn callback<'js, A, B>(
    &self,
    ctx: &Ctx<'js>,
    function: Function<'js>,
    into_args: fn(A) -> B,
  ) -> Callback<A>
  where
    A: 'static,
    B: for<'a> IntoArgs<'a> + 'static,
  {
    let id = self.next_callback.get();
    self.next_callback.set(id + 1);
    self
      .callbacks
      .borrow_mut()
      .insert(id, Persistent::save(ctx, function));
    let token = CallbackToken {
      vm_id: self.id,
      id,
    };
    Arc::new(move |event| {
      let vm = token.vm().ok_or("JavaScript script is no longer active")?;
      vm.run(|ctx| {
        let function = vm
          .callbacks
          .borrow()
          .get(&token.id)
          .cloned()
          .ok_or_else(|| rquickjs::Exception::throw_message(&ctx, "callback was removed"))?;
        let value: Value = function.restore(&ctx)?.call(into_args(event))?;
        if let Some(promise) = value.as_promise() {
          promise.finish::<()>()?;
        }
        Ok(())
      })
    })
  }
}

impl Drop for Vm {
  fn drop(&mut self) {
    let _ = VMS.try_with(|vms| vms.borrow_mut().remove(&self.id));
  }
}

struct CallbackToken {
  vm_id: u64,
  id: u64,
}

impl CallbackToken {
  fn vm(&self) -> Option<Rc<Vm>> {
    VMS
      .try_with(|vms| vms.borrow().get(&self.vm_id).and_then(Weak::upgrade))
      .ok()
      .flatten()
  }
}

impl Drop for CallbackToken {
  fn drop(&mut self) {
    if let Some(vm) = self.vm() {
      vm.callbacks.borrow_mut().remove(&self.id);
    }
  }
}

pub(crate) struct Script(Rc<Vm>);

impl Script {
  pub(super) fn load(
    path: &Path,
    state: &AppState,
    mouse_sink: &MouseSink,
    output: Option<Output>,
  ) -> Result<Self, LoadError> {
    let source = std::fs::read(path).map_err(|error| {
      LoadError::reported(format!("Could not read {}: {error}", path.display()))
    })?;
    let vm = Vm::new()
      .map_err(|error| LoadError::reported(format!("Could not start QuickJS: {error}")))?;
    vm.run(|ctx| {
      api::register(&ctx, Rc::downgrade(&vm), state, mouse_sink, output)?;
      let name = path.to_string_lossy().into_owned();
      if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mjs"))
      {
        Module::evaluate(ctx, name, source)?.finish::<()>()?;
      } else {
        let mut options = EvalOptions::default();
        options.filename = Some(name);
        ctx.eval_with_options::<(), _>(source, options)?;
      }
      Ok(())
    })
    .map_err(|error| LoadError::reported(format!("JavaScript error: {error}")))?;
    Ok(Self(vm))
  }

  pub(super) fn run_loop_requested(&self) -> bool {
    self.0.run_loop.get()
  }

  pub(super) fn exit_code(&self) -> Option<i32> {
    self.0.exit.code()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn callback_keeps_state_and_reports_errors_until_unload() {
    let vm = Vm::new().unwrap();
    let callback = vm.context.with(|ctx| {
      let function = ctx
        .eval::<Function, _>(
          r#"
        (() => {
          let count = 0;
          return async (name) => {
            await Promise.resolve();
            if (++count === 2) throw new Error(`second event: ${name}`);
          };
        })()
      "#,
        )
        .unwrap();
      vm.callback(&ctx, function, |name: String| (name,))
    });

    callback("first".into()).unwrap();
    assert!(
      callback("second".into())
        .unwrap_err()
        .contains("second event: second")
    );
    let unused = vm.context.with(|ctx| {
      let function = ctx.eval::<Function, _>("() => {}").unwrap();
      vm.callback(&ctx, function, |()| ())
    });
    drop(unused);
    assert_eq!(vm.callbacks.borrow().len(), 1);
    drop(vm);
    assert!(
      callback("third".into())
        .unwrap_err()
        .contains("no longer active")
    );
  }
}
