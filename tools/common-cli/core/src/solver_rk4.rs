//! Checked classical RK4, bound to DDN-SOLVER-FIXED64-V1@1.
//! Product-owned internal Rust carrier, not a source/API/registry identity issuer.
//! Callers stage observations and publish only after the whole solve succeeds.
use crate::{Fixed64, signals::ArithmeticFaultKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage { K1, K2, K3, K4, Update }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure<E> {
    InvalidArgument,
    ResourceCeilingRequired,
    EvaluationCeiling { required:u64, provided:u64 },
    Arithmetic { step:u64, stage:Stage, fault:ArithmeticFaultKind },
    Callback { step:u64, stage:Stage, cause:E },
    Shape { step:u64, stage:Stage, expected:usize, actual:usize },
}
pub struct Request<'a> {
    pub initial_time:Fixed64,
    pub initial_state:&'a [Fixed64],
    pub step:Fixed64,
    pub step_count:u64,
    pub evaluation_ceiling:u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {pub time:Fixed64,pub state:Vec<Fixed64>,pub steps:u64,pub evaluations:u64}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForwardGridFailure {
    InvalidArgument,
    EndOffGrid,
}

/// A validated forward lattice whose start, interval and step count travel together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForwardGrid {
    start: Fixed64,
    interval: Fixed64,
    count: u64,
}

impl ForwardGrid {
    pub fn new(start: Fixed64, end: Fixed64, interval: Fixed64) -> Result<Self, ForwardGridFailure> {
        let count = forward_step_count(start, end, interval)?;
        Ok(Self { start, interval, count })
    }

    pub fn interval(self) -> Fixed64 {
        self.interval
    }

    pub fn count(self) -> u64 {
        self.count
    }

    pub fn integrate<E>(
        self,
        initial_state: &[Fixed64],
        evaluation_ceiling: Option<u64>,
        derivative: impl FnMut(Fixed64, &[Fixed64]) -> Result<Vec<Fixed64>, E>,
        observe: impl FnMut(u64, Fixed64, &[Fixed64]),
    ) -> Result<Outcome, Failure<E>> {
        self.integrate_with_step_update(
            initial_state, evaluation_ceiling, derivative, |_, _, _| Ok(()), observe,
        )
    }

    /// Admit the complete finite grid before any callback or sample is emitted.
    /// The returned cursor owns only the numerical boundary; the caller owns
    /// the execution identity, samples, events, and sealed work receipt.
    pub fn start_cursor<E>(
        self, initial_state: &[Fixed64], evaluation_ceiling: Option<u64>,
    ) -> Result<Outcome, Failure<E>> {
        validate_request(self.interval, initial_state, self.count,
            evaluation_ceiling.ok_or(Failure::ResourceCeilingRequired)?)?;
        Ok(Outcome { time: self.start, state: initial_state.to_vec(), steps: 0, evaluations: 0 })
    }

    /// Continue from a completed, observed step. The initial observation is
    /// the caller's responsibility. No derivative or event from the prefix
    /// is repeated, and the callback receives absolute step numbers.
    pub fn advance_cursor<E>(
        self,
        cursor: Outcome,
        evaluation_ceiling: Option<u64>,
        derivative: impl FnMut(Fixed64, &[Fixed64]) -> Result<Vec<Fixed64>, E>,
        update_step: impl FnMut(u64, Fixed64, &mut [Fixed64]) -> Result<(), E>,
        observe: impl FnMut(u64, Fixed64, &[Fixed64]),
        should_pause: impl FnMut(u64, Fixed64, &[Fixed64]) -> bool,
    ) -> Result<Outcome, Failure<E>> {
        self.advance_cursor_with_component_visits(cursor,evaluation_ceiling,derivative,update_step,observe,should_pause,||Ok(()))
    }

    /// The shared model owner meters every actual state-vector arithmetic
    /// visit, including the prefix of an operation that subsequently fails.
    pub fn advance_cursor_with_component_visits<E>(
        self,
        cursor: Outcome,
        evaluation_ceiling: Option<u64>,
        derivative: impl FnMut(Fixed64, &[Fixed64]) -> Result<Vec<Fixed64>, E>,
        update_step: impl FnMut(u64, Fixed64, &mut [Fixed64]) -> Result<(), E>,
        observe: impl FnMut(u64, Fixed64, &[Fixed64]),
        should_pause: impl FnMut(u64, Fixed64, &[Fixed64]) -> bool,
        visit_component: impl FnMut() -> Result<(), E>,
    ) -> Result<Outcome, Failure<E>> {
        validate_request(self.interval, &cursor.state, self.count,
            evaluation_ceiling.ok_or(Failure::ResourceCeilingRequired)?)?;
        let expected_time = i128::from(self.start.raw_i64())
            + i128::from(self.interval.raw_i64()) * i128::from(cursor.steps);
        if cursor.steps > self.count || cursor.steps.checked_mul(4) != Some(cursor.evaluations)
            || expected_time != i128::from(cursor.time.raw_i64()) {
            return Err(Failure::InvalidArgument);
        }
        advance_from_cursor(cursor, self.interval, self.count,
            derivative, update_step, observe, should_pause,visit_component)
    }

    /// Passes a completed RK4 step to the caller before it is observed or used by
    /// the next step. The caller supplies scheduling and commits the whole run.
    pub fn integrate_with_step_update<E>(
        self,
        initial_state: &[Fixed64],
        evaluation_ceiling: Option<u64>,
        derivative: impl FnMut(Fixed64, &[Fixed64]) -> Result<Vec<Fixed64>, E>,
        update_step: impl FnMut(u64, Fixed64, &mut [Fixed64]) -> Result<(), E>,
        observe: impl FnMut(u64, Fixed64, &[Fixed64]),
    ) -> Result<Outcome, Failure<E>> {
        let evaluation_ceiling = evaluation_ceiling.ok_or(Failure::ResourceCeilingRequired)?;
        integrate_with_step_update(
            Request {
                initial_time: self.start,
                initial_state,
                step: self.interval,
                step_count: self.count,
                evaluation_ceiling,
            },
            derivative,
            update_step,
            observe,
        )
    }
}

/// Counts steps on the exact Fixed64 lattice without adjusting the endpoint.
fn forward_step_count(
    start: Fixed64,
    end: Fixed64,
    step: Fixed64,
) -> Result<u64, ForwardGridFailure> {
    let step = i128::from(step.raw_i64());
    let distance = i128::from(end.raw_i64()) - i128::from(start.raw_i64());
    if step <= 0 || distance < 0 {
        return Err(ForwardGridFailure::InvalidArgument);
    }
    if distance % step != 0 {
        return Err(ForwardGridFailure::EndOffGrid);
    }
    // The difference of two i64 values is at most u64::MAX.
    Ok((distance / step) as u64)
}

pub fn integrate<E>(request:Request<'_>,
    derivative:impl FnMut(Fixed64,&[Fixed64])->Result<Vec<Fixed64>,E>,
    observe:impl FnMut(u64,Fixed64,&[Fixed64]),
)->Result<Outcome,Failure<E>> {
    integrate_with_step_update(request, derivative, |_, _, _| Ok(()), observe)
}

fn validate_request<E>(h:Fixed64,initial_state:&[Fixed64],step_count:u64,evaluation_ceiling:u64) -> Result<(),Failure<E>> {
    if h==Fixed64::ZERO || initial_state.is_empty() {return Err(Failure::InvalidArgument);}
    let required=step_count.checked_mul(4).ok_or(Failure::InvalidArgument)?;
    if evaluation_ceiling<required {return Err(Failure::EvaluationCeiling{required,provided:evaluation_ceiling});}
    Ok(())
}

fn integrate_with_step_update<E>(
    request: Request<'_>,
    derivative: impl FnMut(Fixed64, &[Fixed64]) -> Result<Vec<Fixed64>, E>,
    update_step: impl FnMut(u64, Fixed64, &mut [Fixed64]) -> Result<(), E>,
    mut observe: impl FnMut(u64, Fixed64, &[Fixed64]),
) -> Result<Outcome, Failure<E>> {
    let Request{initial_time,initial_state,step:h,step_count,evaluation_ceiling}=request;
    validate_request(h,initial_state,step_count,evaluation_ceiling)?;
    let cursor=Outcome{time:initial_time,state:initial_state.to_vec(),steps:0,evaluations:0};
    observe(0,cursor.time,&cursor.state);
    advance_from_cursor(cursor,h,step_count,derivative,update_step,observe,|_,_,_|false,||Ok(()))
}

fn advance_from_cursor<E>(
    cursor:Outcome, h:Fixed64, step_count:u64,
    mut derivative: impl FnMut(Fixed64, &[Fixed64]) -> Result<Vec<Fixed64>, E>,
    mut update_step: impl FnMut(u64, Fixed64, &mut [Fixed64]) -> Result<(), E>,
    mut observe: impl FnMut(u64, Fixed64, &[Fixed64]),
    mut should_pause: impl FnMut(u64, Fixed64, &[Fixed64]) -> bool,
    mut visit_component: impl FnMut() -> Result<(), E>,
) -> Result<Outcome, Failure<E>> {
    let Outcome{mut time,mut state,steps:mut completed,..}=cursor;
    let two=Fixed64::from_raw_i64(2*Fixed64::ONE_RAW);
    let six=Fixed64::from_raw_i64(6*Fixed64::ONE_RAW);
    for index in completed..step_count {
        let check=|value:Result<Fixed64,ArithmeticFaultKind>,stage|value.map_err(|fault|Failure::Arithmetic{step:index,stage,fault});
        let mut call=|t,y:&[Fixed64],stage|{
            let result=derivative(t,y).map_err(|cause|Failure::Callback{step:index,stage,cause})?;
            if result.len()!=state.len(){return Err(Failure::Shape{step:index,stage,expected:state.len(),actual:result.len()});}
            Ok(result)
        };
        let k1=call(time,&state,Stage::K1)?;
        let half=check(h.try_div(two),Stage::K2)?;
        let midpoint=check(time.checked_add(half),Stage::K2)?;
        let mut shifted=|k:&[Fixed64],divide_by_two:bool,stage|->Result<Vec<Fixed64>,Failure<E>>{
            state.iter().zip(k).map(|(y,k)|{
                visit_component().map_err(|cause|Failure::Callback{step:index,stage,cause})?;
                let product=check(h.checked_mul(*k),stage)?;
                let delta=if divide_by_two{check(product.try_div(two),stage)?}else{product};
                check(y.checked_add(delta),stage)
            }).collect()
        };
        let y2=shifted(&k1,true,Stage::K2)?;
        let k2=call(midpoint,&y2,Stage::K2)?;
        let y3=shifted(&k2,true,Stage::K3)?;
        let k3=call(midpoint,&y3,Stage::K3)?;
        let endpoint=check(time.checked_add(h),Stage::K4)?;
        let y4=shifted(&k3,false,Stage::K4)?;
        let k4=call(endpoint,&y4,Stage::K4)?;
        // Explicit source-owner left-to-right accumulation. Never fuse/reassociate.
        let mut next=Vec::with_capacity(state.len());
        for component in 0..state.len(){
            visit_component().map_err(|cause|Failure::Callback{step:index,stage:Stage::Update,cause})?;
            let twice2=check(two.checked_mul(k2[component]),Stage::Update)?;
            let twice3=check(two.checked_mul(k3[component]),Stage::Update)?;
            let sum=check(k1[component].checked_add(twice2),Stage::Update)?;
            let sum=check(sum.checked_add(twice3),Stage::Update)?;
            let sum=check(sum.checked_add(k4[component]),Stage::Update)?;
            let scaled=check(h.checked_mul(sum),Stage::Update)?;
            let delta=check(scaled.try_div(six),Stage::Update)?;
            next.push(check(state[component].checked_add(delta),Stage::Update)?);
        }
        time=check(time.checked_add(h),Stage::Update)?;
        update_step(index + 1, time, &mut next)
            .map_err(|cause| Failure::Callback { step: index, stage: Stage::Update, cause })?;
        state=next;
        completed=index+1;
        observe(completed,time,&state);
        if completed < step_count && should_pause(completed,time,&state) {break;}
    }
    Ok(Outcome{time,state,steps:completed,evaluations:completed*4})
}

#[cfg(test)]mod tests{
 use super::*;
 const MATERIAL:&str="STDLIB_SOLVER_NUMERIC_PROFILE_EXACT_MATERIAL_R1_1_20260908 / sha256:5084ea9452cb14d41340d820dd617e2e64c5a4b63c186377494f14385eba3a7c";
 fn request(y:&[Fixed64],h:Fixed64,n:u64)->Request<'_>{Request{initial_time:Fixed64::ZERO,initial_state:y,step:h,step_count:n,evaluation_ceiling:n*4}}
 #[test]
 fn component_meter_follows_actual_vector_arithmetic_and_failure_prefix() {
    let grid=ForwardGrid::new(Fixed64::ZERO,Fixed64::from_i64(3),Fixed64::ONE).unwrap();
    let state=[Fixed64::ZERO,Fixed64::ZERO];
    let mut visits=0;
    let result=grid.advance_cursor_with_component_visits::<&str>(grid.start_cursor::<&str>(&state,Some(12)).unwrap(),Some(12),
        |_,_|Ok(vec![Fixed64::ONE,Fixed64::ONE]),|_,_,_|Ok(()),|_,_,_|{},|_,_,_|false,
        ||{visits+=1;Ok(())}).unwrap();
    assert_eq!(visits,3*4*state.len());assert_eq!(result.state,vec![Fixed64::from_i64(3);2]);
    let mut visits=0;
    let failure=grid.advance_cursor_with_component_visits::<&str>(grid.start_cursor::<&str>(&state,Some(12)).unwrap(),Some(12),
        |_,_|Ok(vec![Fixed64::ONE,Fixed64::ONE]),|_,_,_|Ok(()),|_,_,_|{},|_,_,_|false,
        ||{visits+=1;if visits==3{Err("visit limit")}else{Ok(())}}).unwrap_err();
    assert_eq!(visits,3);
    assert!(matches!(failure,Failure::Callback{step:0,stage:Stage::K3,cause:"visit limit"}));
 }
 #[test]
 fn grid_cursor_preserves_absolute_event_and_observation_order_after_pauses() {
    let grid=ForwardGrid::new(Fixed64::ZERO,Fixed64::from_i64(5),Fixed64::ONE).unwrap();
    let initial=[Fixed64::ZERO];
    let mut whole_samples=Vec::new();
    let whole=grid.integrate_with_step_update(&initial,Some(20),|_,_|Ok::<_,()>(vec![Fixed64::ONE]),
        |step,_,state| {if step%2==0 {state[0]=Fixed64::from_i64(10);} Ok(())},
        |step,time,state|whole_samples.push((step,time,state.to_vec()))).unwrap();
    let mut cursor=grid.start_cursor::<()>(&initial,Some(20)).unwrap();
    let mut samples=vec![(0,cursor.time,cursor.state.clone())];
    let mut pauses=0;
    while cursor.steps<grid.count() {
        cursor=grid.advance_cursor(cursor,Some(20),|_,_|Ok::<_,()>(vec![Fixed64::ONE]),
            |step,_,state|{if step%2==0{state[0]=Fixed64::from_i64(10);} Ok(())},
            |step,time,state|samples.push((step,time,state.to_vec())),|_,_,_|true).unwrap();
        if cursor.steps<grid.count(){pauses+=1;}
    }
    assert_eq!(pauses,4);
    assert_eq!(cursor,whole);
    assert_eq!(samples,whole_samples);
    let mut wrong=cursor.clone();
    wrong.evaluations-=1;
    assert!(matches!(grid.advance_cursor(wrong,Some(20),|_,_|Ok::<_,()>(vec![Fixed64::ONE]),
        |_,_,_|Ok(()),|_,_,_|{},|_,_,_|false),Err(Failure::InvalidArgument)));
 }

 #[test]
 fn forward_grid_checks_direction_and_exact_endpoints_at_full_raw_width() {
    let bit = Fixed64::from_raw_i64(1);
    assert_eq!(forward_step_count(Fixed64::MIN, Fixed64::MAX, bit), Ok(u64::MAX));
    assert_eq!(forward_step_count(Fixed64::ONE, Fixed64::ONE, bit), Ok(0));
    assert_eq!(
        forward_step_count(Fixed64::ZERO, Fixed64::from_raw_i64(3), Fixed64::from_raw_i64(2)),
        Err(ForwardGridFailure::EndOffGrid)
    );
    assert_eq!(
        forward_step_count(Fixed64::ONE, Fixed64::ZERO, bit),
        Err(ForwardGridFailure::InvalidArgument)
    );
    assert_eq!(
        forward_step_count(Fixed64::ZERO, Fixed64::ONE, Fixed64::ZERO),
        Err(ForwardGridFailure::InvalidArgument)
    );
 }
 #[test]fn rk_01_matches_recovered_numeric_owner_raw_and_stages(){
  let mut stages=Vec::new();let mut samples=Vec::new();let initial=[Fixed64::ONE];
  let result=integrate(request(&initial,Fixed64::from_raw_i64(429496730),1),|_,y|{stages.push(y[0].raw_i64());Ok::<_,()>(y.to_vec())},|i,t,y|samples.push((i,t.raw_i64(),y[0].raw_i64()))).unwrap();
  assert_eq!(stages,[4294967296,4509715661,4520453080,4747012604],"{MATERIAL}");
  assert_eq!((result.time.raw_i64(),result.state[0].raw_i64(),result.evaluations),(429496730,4746672586,4));assert_eq!(samples.len(),2);
 }
 #[test]fn rk_02_matches_recovered_numeric_owner_raw_and_callback_order(){
  let initial=[Fixed64::ZERO];let mut stages=Vec::new();
  let result=integrate(request(&initial,Fixed64::from_raw_i64(2147483648),2),|t,_|{stages.push(t.raw_i64());Ok::<_,()>(vec![t])},|_,_,_|{}).unwrap();
  assert_eq!(stages,[0,1073741824,1073741824,2147483648,2147483648,3221225472,3221225472,4294967296]);
  assert_eq!((result.time.raw_i64(),result.state[0].raw_i64(),result.evaluations),(4294967296,2147483648,8),"{MATERIAL}");
 }
 #[test]fn coupled_vector_uses_one_complete_state_per_stage(){
  let initial=[Fixed64::ONE,Fixed64::ZERO];let mut calls=Vec::new();
  let result=integrate(request(&initial,Fixed64::parse_decimal("0.5").unwrap(),1),|t,y|{calls.push((t.raw_i64(),y.iter().map(|v|v.raw_i64()).collect::<Vec<_>>()));Ok::<_,()>(vec![y[1],Fixed64::ZERO.checked_sub(y[0]).unwrap()])},|_,_,_|{}).unwrap();
  assert_eq!(calls.len(),4);assert_eq!(calls[1].1,[4294967296,-1073741824]);assert_eq!(calls[2].1,[4026531840,-1073741824]);assert_eq!(calls[3].1,[3758096384,-2013265920]);assert_eq!(result.evaluations,4);
 }
 #[test]
 fn forward_grid_requires_an_explicit_ceiling_before_observation_or_evaluation() {
    let grid = ForwardGrid::new(Fixed64::ZERO, Fixed64::ONE, Fixed64::ONE).unwrap();
    let state = [Fixed64::ONE];
    for (ceiling, expected) in [
        (None, Failure::ResourceCeilingRequired),
        (Some(0), Failure::EvaluationCeiling { required: 4, provided: 0 }),
        (Some(3), Failure::EvaluationCeiling { required: 4, provided: 3 }),
    ] {
        assert_eq!(grid.integrate(
            &state, ceiling,
            |_, _| -> Result<Vec<Fixed64>, ()> { panic!("rejected request evaluated") },
            |_, _, _| panic!("rejected request observed"),
        ), Err(expected));
    }
    let result = grid.integrate(&state, Some(4), |_, _| Ok::<_, ()>(vec![Fixed64::ZERO]), |_, _, _| {}).unwrap();
    assert_eq!((result.time, result.evaluations, result.state), (Fixed64::ONE, 4, state.to_vec()));
    let zero = ForwardGrid::new(Fixed64::ONE, Fixed64::ONE, Fixed64::ONE).unwrap();
    let result = zero.integrate(
        &state, Some(0),
        |_, _| -> Result<Vec<Fixed64>, ()> { panic!("zero-step request evaluated") },
        |index, time, value| assert_eq!((index, time, value), (0, Fixed64::ONE, state.as_slice())),
    ).unwrap();
    assert_eq!(result.evaluations, 0);
 }
 #[test]fn budget_rejection_precedes_callbacks_and_zero_steps_do_not_evaluate(){
  let initial=[Fixed64::ONE];let mut r=request(&initial,Fixed64::ONE,2);r.evaluation_ceiling=7;
  let mut calls=0;let mut observations=0;let failed=integrate(r,|_,y|{calls+=1;Ok::<_,()>(y.to_vec())},|_,_,_|observations+=1);
  assert!(matches!(failed,Err(Failure::EvaluationCeiling{required:8,provided:7})));assert_eq!((calls,observations),(0,0));
  let result=integrate(request(&initial,Fixed64::ONE,0),|_,_|->Result<Vec<Fixed64>,()>{panic!("zero-step callback")},|_,_,_|{}).unwrap();assert_eq!(result.evaluations,0);assert_eq!(result.state,initial);
 }
 #[test]fn shape_callback_and_overflow_keep_failures_distinct(){
  let initial=[Fixed64::ONE];let wrong=integrate(request(&initial,Fixed64::ONE,1),|_,_|Ok::<_,()>(vec![]),|_,_,_|{});assert!(matches!(wrong,Err(Failure::Shape{stage:Stage::K1,..})));
  let failed=integrate(request(&initial,Fixed64::ONE,1),|_,_|Err::<Vec<Fixed64>,_>("domain"),|_,_,_|{});assert!(matches!(failed,Err(Failure::Callback{stage:Stage::K1,cause:"domain",..})));
  let high=[Fixed64::MAX];let overflow=integrate(request(&high,Fixed64::ONE,1),|_,y|Ok::<_,()>(y.to_vec()),|_,_,_|{});assert!(matches!(overflow,Err(Failure::Arithmetic{fault:ArithmeticFaultKind::Overflow,..})));
 }

 #[test]
 fn completed_step_update_reaches_observation_and_the_next_derivative() {
     let start = [Fixed64::ZERO];
     let end = Fixed64::ONE.checked_add(Fixed64::ONE).unwrap();
     let grid = ForwardGrid::new(Fixed64::ZERO, end, Fixed64::ONE).unwrap();
     let mut evaluations = Vec::new();
     let mut updates = Vec::new();
     let mut samples = Vec::new();
     let result = grid.integrate_with_step_update(
         &start,
         Some(8),
         |time, state| {
             evaluations.push((time, state[0]));
             Ok::<_, ()>(vec![Fixed64::ONE])
         },
         |step, time, next| {
             updates.push((step, time, next[0].raw_i64()));
             if step == 1 {
                 next[0] = Fixed64::from_raw_i64(4 * Fixed64::ONE_RAW);
             }
             Ok(())
         },
         |step, _, state| samples.push((step, state[0].raw_i64())),
     ).unwrap();
     assert_eq!(updates, [(1, Fixed64::ONE, Fixed64::ONE_RAW), (2, end, 5 * Fixed64::ONE_RAW)]);
     assert_eq!(samples, [(0, 0), (1, 4 * Fixed64::ONE_RAW), (2, 5 * Fixed64::ONE_RAW)]);
     assert_eq!(evaluations[4], (Fixed64::ONE, Fixed64::from_raw_i64(4 * Fixed64::ONE_RAW)));
     assert_eq!(result.evaluations, 8);
 }

 #[test]
 fn failed_step_update_can_carry_the_candidate_without_observing_that_step() {
     let initial = [Fixed64::ZERO];
     let grid = ForwardGrid::new(Fixed64::ZERO, Fixed64::ONE, Fixed64::ONE).unwrap();
     let mut samples = Vec::new();
     let failure = grid.integrate_with_step_update(
         &initial,
         Some(4),
         |_, _| Ok(vec![Fixed64::ONE]),
         |step, time, candidate| {
             let before_update = candidate[0];
             candidate[0] = Fixed64::ZERO;
             Err((step, time, before_update))
         },
         |step, _, state| samples.push((step, state[0])),
     ).unwrap_err();
     assert_eq!(failure, Failure::Callback {
         step: 0, stage: Stage::Update, cause: (1, Fixed64::ONE, Fixed64::ONE),
     });
     assert_eq!(samples, [(0, Fixed64::ZERO)]);
     assert_eq!(initial, [Fixed64::ZERO]);
 }
}
