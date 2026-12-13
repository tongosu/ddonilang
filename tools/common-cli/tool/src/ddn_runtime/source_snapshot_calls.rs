//! Exact RD-643 provider entry over the execution's admitted source owner.

use super::*;
use ddonirang_lang::stdlib::source_snapshot::{Export, Operation};

fn rejection(code: &'static str, message: impl Into<String>) -> EvalError {
    EvalError::Lifecycle { code, message: message.into() }
}

fn index(value: &Value) -> Result<i64, EvalError> {
    match value {
        Value::Fixed64(value) if value.frac_part() == 0 => Ok(value.int_part()),
        _ => Err(rejection("E_SOURCE_SNAPSHOT_INDEX_TYPE", "바이트 위치는 바른수여야 합니다")),
    }
}

pub(super) fn reference_escape() -> EvalError {
    "E_SOURCE_SNAPSHOT_REFERENCE_ESCAPE: 원문 참조는 현재 호출에서만 쓸 수 있습니다".to_string().into()
}

impl EvalContext<'_> {
    pub(super) fn eval_source_snapshot_call(
        &mut self,
        locals: &mut HashMap<String, Value>,
        expression: &Expr,
        args: &[ddonirang_lang::ArgBinding],
        export: &Export,
    ) -> Result<Value, EvalError> {
        let roles = export.pins;
        if args.len() != roles.len() {
            return Err(rejection("E_CALL_ARGUMENT_COUNT", export.definition_identity));
        }
        let mut slots = vec![None; roles.len()];
        let named = args.iter().any(|arg| arg.resolved_pin.is_some());
        let order = self.program.program.origin.argument_evaluation_order(expression.id, args)
            .map_err(EvalError::from)?;
        let mut binding = Vec::with_capacity(args.len());
        for i in order {
            let slot = if named {
                let pin = args[i].resolved_pin.as_deref().ok_or_else(|| rejection("E_CALL_PIN_MIXED", export.definition_identity))?;
                roles.iter().position(|role| role.name == pin)
                    .ok_or_else(|| rejection("E_CALL_PIN_UNKNOWN", export.definition_identity))?
            } else { i };
            if binding.iter().any(|&(_, used)| used == slot) {
                return Err(rejection("E_CALL_PIN_DUPLICATE", roles[slot].definition_scoped_identity));
            }
            binding.push((i, slot));
        }
        self.work_cost.borrow_mut().charge_dispatch()?;
        for (i, slot) in binding {
            slots[slot] = Some(self.eval_expr(locals, &args[i].expr)?);
        }
        let values = slots.into_iter().collect::<Option<Vec<_>>>()
            .ok_or_else(|| rejection("E_CALL_ARGUMENT_COUNT", export.definition_identity))?;
        let read = self.program.entry_snapshot_read().map_err(EvalError::from)?;
        let scope = self.source_read_scope.get_or_insert_with(|| Arc::new(()));
        let identity = *read.identity();
        if export.operation == Operation::Current {
            return Ok(Value::SourceReadRef(ddonirang_lang::runtime::SourceReadRef::new(scope.clone(), identity, None)));
        }
        if !matches!(&values[0], Value::SourceReadRef(reference) if reference.is_snapshot() && reference.matches(scope, &identity)) {
            return Err(rejection("E_SOURCE_SNAPSHOT_INVOCATION", roles[0].definition_scoped_identity));
        }
        let reference = read.current();
        let bounds = |_| rejection("E_SOURCE_SNAPSHOT_BOUNDS", "봉인 원문의 바이트 범위를 벗어났습니다");
        let number = |n| Value::Fixed64(Fixed64::from_i64(n));
        match export.operation {
            Operation::Bytes => {
                let length = read.byte_length(&reference).map_err(bounds)?;
                self.work_cost.borrow_mut().charge_element_visits(length)?;
                Ok(Value::Bytes(read.bytes(&reference).map_err(bounds)?))
            }
            Operation::ByteLength => Ok(number(read.byte_length(&reference).map_err(bounds)? as i64)),
            Operation::ByteAt => Ok(number(read.byte_at(&reference, index(&values[1])?).map_err(bounds)? as i64)),
            Operation::ByteRange => {
                let range = read.byte_range(reference, index(&values[1])?, index(&values[2])?).map_err(bounds)?;
                let range = read.range_bounds(&range).map_err(bounds)?;
                Ok(Value::SourceReadRef(ddonirang_lang::runtime::SourceReadRef::new(scope.clone(), identity, Some(range))))
            }
            Operation::Current => unreachable!("handled above"),
        }
    }
}
