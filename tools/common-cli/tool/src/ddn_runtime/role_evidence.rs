// Presentation evidence for one synchronous, explicitly requested web run.
// Neither a world field nor an input, receipt, checkpoint or authority.
use super::{SeedDef, Value};
use serde_json::{json, Value as Json};
use std::cell::RefCell;

#[derive(Default)]
struct Capture {
    calls: Vec<Json>,
    invalid: bool,
}
thread_local! {
    static ACTIVE: RefCell<Option<Capture>> = RefCell::new(None);
}
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE.with(|slot| { slot.borrow_mut().take(); });
    }
}

pub(crate) fn capture<T>(run: impl FnOnce() -> T) -> (T, Option<Vec<Json>>) {
    if !ACTIVE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_some() { return false; }
        *slot = Some(Capture::default());
        true
    }) {
        ACTIVE.with(|slot| {
            if let Some(active) = slot.borrow_mut().as_mut() { active.invalid = true; }
        });
        return (run(), None);
    }
    let guard = Guard;
    let result = run();
    let rows = ACTIVE.with(|slot| slot.borrow_mut().take())
        .filter(|c| !c.invalid && !c.calls.is_empty())
        .map(|c| c.calls);
    drop(guard);
    (result, rows)
}

fn integer(value: &Value) -> Option<String> {
    let ratio = match value {
        Value::Integer(v) => v.ratio(),
        Value::Rational(v) => v.ratio(),
        _ => return None,
    };
    if !ratio.is_integer() || ratio.numer().bits() > 256 { return None; }
    Some(ratio.numer().to_string())
}

fn record(make: impl FnOnce() -> Option<Json>) {
    ACTIVE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(c) = slot.as_mut() else { return; };
        if c.invalid || c.calls.len() >= 32 { c.invalid = true; return; }
        match make() {
            Some(row) => c.calls.push(row),
            None => c.invalid = true,
        }
    });
}

pub(super) fn bound(seed: &SeedDef, locals: &super::ValueBindings) {
    record(|| {
        if seed.params.is_empty() || seed.params.len() > 16 || seed.canonical_name.len() > 128 { return None; }
        let mut pins = Vec::new();
        for pin in &seed.params {
            if pin.pin_name.len() > 128 { return None; }
            let value = integer(locals.get(&pin.pin_name)?)?;
            pins.push(json!({"id":pin.id.to_string(),"name":pin.pin_name,"value":value}));
        }
        Some(json!({"definition":{"kind":"source","id":seed.id.to_string(),
            "name":seed.canonical_name},"pins":pins}))
    });
}

pub(super) fn infix(op: &str, left: &Value, right: &Value) {
    record(|| {
        if op != "+" { return None; }
        Some(json!({"definition":{"kind":"operator","id":"+"},"pins":[
            {"id":"left","value":integer(left)?}, {"id":"right","value":integer(right)?}
        ]}))
    });
}

pub(super) fn shown(expr: &super::Expr, value: &Value) {
    let expected = match &expr.kind {
        super::ExprKind::Infix { op, .. } if op == "+" => "operator",
        super::ExprKind::Call { .. } => "source",
        _ => "",
    };
    record(|| Some(json!({"definition":{"kind":"statement","id":"show",
        "expression":expr.id.to_string(),"operand_kind":expected},
        "pins":[{"id":"value","value":integer(value)?}]})));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_is_local_to_one_request() {
        let (answer, first) = capture(|| 7);
        assert_eq!(answer, 7);
        assert!(first.is_none());
        let (_, nested) = capture(|| capture(|| 3));
        assert!(nested.is_none());
        assert!(capture(|| 7).1.is_none());
    }
}
