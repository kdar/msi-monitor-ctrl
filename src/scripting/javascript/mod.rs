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
use rquickjs::Object;
use rquickjs::Persistent;
use rquickjs::Runtime;
use rquickjs::Value;
use rquickjs::context::EvalOptions;
use rquickjs::function::IntoArgs;
use rquickjs::loader::ImportAttributes;
use rquickjs::loader::Loader;
use rquickjs::loader::Resolver;
use rquickjs::module::Declared;

use super::Callback;
use super::ExitRequest;
use super::LoadError;
use super::Output;
use crate::mouse_hotkeys::MouseSink;
use crate::state::AppState;
use crate::state::ScriptEvent;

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

struct CtrlResolver;

impl Resolver for CtrlResolver {
  fn resolve<'js>(
    &mut self,
    _ctx: &Ctx<'js>,
    _base: &str,
    name: &str,
    _attributes: Option<ImportAttributes<'js>>,
  ) -> rquickjs::Result<String> {
    if name == "ctrl:v2" {
      Ok(name.to_string())
    } else {
      Err(rquickjs::Error::new_resolving(_base, name))
    }
  }
}

struct CtrlLoader;

impl Loader for CtrlLoader {
  fn load<'js>(
    &mut self,
    ctx: &Ctx<'js>,
    name: &str,
    _attributes: Option<ImportAttributes<'js>>,
  ) -> rquickjs::Result<Module<'js, Declared>> {
    if name == "ctrl:v2" {
      Module::declare(
        ctx.clone(),
        name,
        r#"
          export const monitor = globalThis.api.v2.monitor;
          export const events = globalThis.api.v2.events;
          export const timers = globalThis.api.v2.timers;
          export const input = globalThis.api.v2.input;
          export const app = globalThis.api.v2.app;
          export const process = globalThis.api.v2.process;
          export const host = globalThis.api.v2.host;
          export default globalThis.api.v2;
        "#,
      )
    } else {
      Err(rquickjs::Error::new_loading(name))
    }
  }
}

impl Vm {
  fn new() -> rquickjs::Result<Rc<Self>> {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(MEMORY_LIMIT);
    runtime.set_loader(CtrlResolver, CtrlLoader);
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

#[derive(Default)]
struct JsHooks {
  on_hotkey: Option<Persistent<Function<'static>>>,
  on_mouse: Option<Persistent<Function<'static>>>,
  on_hotplug: Option<Persistent<Function<'static>>>,
  on_screen_edge: Option<Persistent<Function<'static>>>,
  on_timer: Option<Persistent<Function<'static>>>,
  on_shutdown: Option<Persistent<Function<'static>>>,
}

impl JsHooks {
  fn has_event_hooks(&self) -> bool {
    self.on_hotkey.is_some()
      || self.on_mouse.is_some()
      || self.on_hotplug.is_some()
      || self.on_screen_edge.is_some()
      || self.on_timer.is_some()
  }

  fn extract_from_namespace<'js>(
    ctx: &Ctx<'js>,
    ns: &Object<'js>,
  ) -> rquickjs::Result<(Self, Option<Function<'js>>)> {
    let default_obj: Option<Object<'js>> = ns.get::<_, Option<Value<'js>>>("default")?.and_then(|v| {
      v.into_object()
    });
    let get_fn = |name: &str| -> rquickjs::Result<Option<Function<'js>>> {
      if let Some(obj) = &default_obj
        && let Some(val) = obj.get::<_, Option<Value<'js>>>(name)?
        && let Some(f) = val.into_function()
      {
        return Ok(Some(f));
      }
      if let Some(val) = ns.get::<_, Option<Value<'js>>>(name)?
        && let Some(f) = val.into_function()
      {
        return Ok(Some(f));
      }
      Ok(None)
    };
    let save = |name: &str| -> rquickjs::Result<Option<Persistent<Function<'static>>>> {
      Ok(get_fn(name)?.map(|f| Persistent::save(ctx, f)))
    };
    let init = get_fn("init")?;
    let hooks = Self {
      on_hotkey: save("onHotkey")?,
      on_mouse: save("onMouseHotkey")?,
      on_hotplug: save("onHotplug")?,
      on_screen_edge: save("onScreenEdge")?,
      on_timer: save("onTimer")?,
      on_shutdown: save("onShutdown")?,
    };
    Ok((hooks, init))
  }
}

pub(crate) struct Script {
  // Drop Persistent<Function> hooks before the QuickJS Context/Runtime in `vm`.
  hooks: JsHooks,
  vm: Rc<Vm>,
}

impl Script {
  fn load_source(
    name: String,
    source: Vec<u8>,
    is_module: bool,
    state: &AppState,
    mouse_sink: &MouseSink,
    output: Option<Output>,
  ) -> Result<Self, LoadError> {
    let vm = Vm::new()
      .map_err(|error| LoadError::reported(format!("Could not start QuickJS: {error}")))?;
    let mut hooks = JsHooks::default();
    vm.run(|ctx| {
      api::register(&ctx, Rc::downgrade(&vm), state, mouse_sink, output)?;
      let use_module = is_module
        || std::str::from_utf8(&source).is_ok_and(|text| {
          text.contains("export ")
            || text.contains("export{")
            || text.contains("import ")
            || text.contains("import{")
        });
      if use_module {
        let declared = Module::declare(ctx.clone(), name, source)?;
        let (evaluated, promise) = declared.eval()?;
        promise.finish::<()>()?;
        let ns = evaluated.namespace()?;
        let (extracted, init) = JsHooks::extract_from_namespace(&ctx, &ns)?;
        hooks = extracted;
        if let Some(init) = init {
          let value: Value = init.call(())?;
          if let Some(promise) = value.as_promise() {
            promise.finish::<()>()?;
          }
        }
      } else {
        let mut options = EvalOptions::default();
        options.filename = Some(name);
        ctx.eval_with_options::<(), _>(source, options)?;
      }
      Ok(())
    })
    .map_err(|error| LoadError::reported(format!("JavaScript error: {error}")))?;
    Ok(Self { vm, hooks })
  }

  pub(super) fn load(
    path: &Path,
    state: &AppState,
    mouse_sink: &MouseSink,
    output: Option<Output>,
  ) -> Result<Self, LoadError> {
    let source = std::fs::read(path).map_err(|error| {
      LoadError::reported(format!("Could not read {}: {error}", path.display()))
    })?;
    let is_module = path
      .extension()
      .is_some_and(|ext| ext.eq_ignore_ascii_case("mjs"));
    Self::load_source(
      path.to_string_lossy().into_owned(),
      source,
      is_module,
      state,
      mouse_sink,
      output,
    )
  }

  pub(super) fn run_loop_requested(&self) -> bool {
    self.vm.run_loop.get() || self.hooks.has_event_hooks()
  }

  pub(super) fn exit_code(&self) -> Option<i32> {
    self.vm.exit.code()
  }

  pub(super) fn dispatch_event(&self, event: &ScriptEvent) -> Result<(), String> {
    let hook = match event {
      ScriptEvent::Hotkey { .. } => self.hooks.on_hotkey.as_ref(),
      ScriptEvent::Mouse { .. } => self.hooks.on_mouse.as_ref(),
      ScriptEvent::Hotplug { .. } => self.hooks.on_hotplug.as_ref(),
      ScriptEvent::ScreenEdge { .. } => self.hooks.on_screen_edge.as_ref(),
      ScriptEvent::Timer { .. } => self.hooks.on_timer.as_ref(),
    };
    let Some(hook) = hook else {
      return Ok(());
    };
    self.vm.run(|ctx| {
      let func = hook.clone().restore(&ctx)?;
      let obj = Object::new(ctx.clone())?;
      match event {
        ScriptEvent::Hotkey { id, binding } | ScriptEvent::Mouse { id, binding } => {
          obj.set("id", *id)?;
          obj.set("binding", binding.as_str())?;
        },
        ScriptEvent::Hotplug {
          id,
          status,
          vendor_id,
          product_id,
        } => {
          obj.set("id", *id)?;
          obj.set("status", *status)?;
          obj.set("vendorId", *vendor_id)?;
          obj.set("productId", *product_id)?;
        },
        ScriptEvent::ScreenEdge { id, edge } => {
          obj.set("id", *id)?;
          obj.set("edge", *edge)?;
        },
        ScriptEvent::Timer { id } => {
          obj.set("id", *id)?;
        },
      }
      let value: Value = func.call((obj,))?;
      if let Some(promise) = value.as_promise() {
        promise.finish::<()>()?;
      }
      Ok(())
    })
  }

  pub(super) fn shutdown(&self) -> Result<(), String> {
    let Some(hook) = &self.hooks.on_shutdown else {
      return Ok(());
    };
    self.vm.run(|ctx| {
      let func = hook.clone().restore(&ctx)?;
      let value: Value = func.call(())?;
      if let Some(promise) = value.as_promise() {
        promise.finish::<()>()?;
      }
      Ok(())
    })
  }
}

#[cfg(test)]
mod tests;
