//! Exact numeric values and factor routes; unchanged implementations.
use ddonirang_core::{UnitDim, saved_rational::ExactDisplayIntent};
use num_traits::Signed;
use super::{
    Integer,
    BTreeMap,
    BigInt,
    BigRational,
    EvalContext,
    EvalError,
    FACTOR_BIGINT_FACTOR_BITS_LIMIT,
    FACTOR_DECOMP_BITS_KEY,
    FACTOR_DECOMP_DEFERRED_REASON_BIT_LIMIT,
    FACTOR_DECOMP_DEFERRED_REASON_FACTOR_FAILED,
    FACTOR_DECOMP_DEFERRED_REASON_KEY,
    FACTOR_DECOMP_ROUTE_BIGINT,
    FACTOR_DECOMP_ROUTE_BIGINT_FALLBACK,
    FACTOR_DECOMP_ROUTE_BIGINT_MIXED,
    FACTOR_DECOMP_ROUTE_BIGINT_POLLARD,
    FACTOR_DECOMP_ROUTE_BIGINT_SMALL_PRIME,
    FACTOR_DECOMP_ROUTE_DEFERRED_BIT_LIMIT,
    FACTOR_DECOMP_ROUTE_DEFERRED_FACTOR_FAILED,
    FACTOR_DECOMP_ROUTE_I64,
    FACTOR_DECOMP_ROUTE_KEY,
    FACTOR_DECOMP_ROUTE_ZERO,
    FACTOR_DECOMP_STATUS_DEFERRED,
    FACTOR_DECOMP_STATUS_DONE,
    FACTOR_DECOMP_STATUS_KEY,
    FACTOR_POLLARD_C_SEED_LIMIT,
    FACTOR_POLLARD_MAX_ITERS,
    FACTOR_POLLARD_X0_SEEDS,
    FACTOR_SMALL_PRIMES,
    FACTOR_TRIAL_FALLBACK_LIMIT,
    Fixed64,
    NUMERIC_KIND_BIG_INT,
    NUMERIC_KIND_INTEGER,
    NUMERIC_KIND_FACTOR,
    NUMERIC_KIND_RATIONAL,
    NUMERIC_PACK_APPROX_KEY,
    NUMERIC_PACK_KIND_KEY,
    Ordering,
    Sign,
    UnitError,
    Value,
    is_zero,
    unit_error,
    ToPrimitive,
    Zero,
};

#[cfg(test)]
use super::{FACTOR_POLLARD_MAX_ITERS_OVERRIDE, FACTOR_TRIAL_FALLBACK_LIMIT_OVERRIDE};

/// A declared 정확수 binding or result retains that type even when its source
/// was an ordinary exact integer or rational. This never narrows a value.
pub(super) fn bind_declared_exact_number(value: Value, kind: &ddonirang_lang::TypeRef) -> Result<Value, EvalError> {
    if !matches!(kind, ddonirang_lang::TypeRef::Named(name) if name == "정확수") {
        return Ok(value);
    }
    use ddonirang_core::exact_number::RuntimeExactNumber;
    use ddonirang_core::exact_statistics::ExactNumber;
    let ratio = match &value {
        Value::Formula(formula) => return Err(EvalError::ExactNumeric {
            code: "E_TYPE_MISMATCH", message: formula.degree_trig_advice()
                .unwrap_or_else(|| "정확수에는 바른수, 나눔수, 정확수가 필요합니다".into()),
        }),
        Value::ExactNumber(_) | Value::None => return Ok(value),
        Value::Integer(value) => value.ratio().clone(),
        Value::Rational(value) => value.ratio().clone(),
        Value::Fixed64(value) if value.frac_part() == 0 => BigRational::from_integer(BigInt::from(value.int_part())),
        _ => return Err(EvalError::ExactNumeric { code: "E_TYPE_MISMATCH", message: "정확수에는 바른수, 나눔수, 정확수가 필요합니다".into() }),
    };
    // A rational leaf can be widened before it reaches a resource, e.g.
    // when a sibling in the same list is a root. Keep its own display intent.
    let decimal = matches!(&value, Value::Rational(number)
        if number.display_intent() == ddonirang_core::saved_rational::ExactDisplayIntent::Decimal);
    let mut exact = RuntimeExactNumber::from_number(ExactNumber::from_rational(ratio), 64 * 1024 * 1024)
        .map_err(|_| EvalError::ExactNumeric { code: "E_EXACT_NUMBER_RESOURCE_LIMIT", message: "정확수 표현에 필요한 자원 한도를 넘었습니다".into() })?;
    if decimal {
        if let RuntimeExactNumber::Stored(saved) = &mut exact {
            std::sync::Arc::make_mut(saved).mark_decimal_display();
        }
    }
    Ok(Value::ExactNumber(std::sync::Arc::new(exact)))
}

pub(super) fn make_numeric_pack(kind: &str, mut fields: BTreeMap<String, Value>) -> Value {
    fields.insert(
        NUMERIC_PACK_KIND_KEY.to_string(),
        Value::String(kind.to_string()),
    );
    Value::Pack(fields)
}

pub(super) fn numeric_pack_kind(value: &Value) -> Option<&str> {
    if matches!(value, Value::Rational(_)) { return Some(NUMERIC_KIND_RATIONAL); }
    if matches!(value, Value::Integer(_)) { return Some(NUMERIC_KIND_INTEGER); }
    let Value::Pack(fields) = value else {
        return None;
    };
    let Value::String(kind) = fields.get(NUMERIC_PACK_KIND_KEY)? else {
        return None;
    };
    (kind != NUMERIC_KIND_RATIONAL).then_some(kind.as_str())
}

/// Divides before narrowing, so a large numerator or denominator is never cut
/// on its own. The quotient truncates like `Fixed64`'s own division.
pub(super) fn ratio_to_fixed64(ratio: &BigRational) -> Option<Fixed64> {
    ((ratio.numer() << Fixed64::FRAC_BITS as usize) / ratio.denom()).to_i64().map(Fixed64::from_raw_i64)
}

pub(super) fn numeric_pack_approx(value: &Value) -> Option<Fixed64> {
    if let Value::Rational(value) = value {
        return ratio_to_fixed64(value.ratio());
    }
    let Value::Pack(fields) = value else {
        return None;
    };
    match fields.get(NUMERIC_PACK_APPROX_KEY) {
        // The stored approximation stops at the end of the range, so there it
        // no longer stands for the exact number beside it.
        Some(Value::Fixed64(Fixed64::MAX | Fixed64::MIN)) => None,
        Some(Value::Fixed64(v)) => Some(*v),
        Some(Value::Unit(unit)) if unit.is_dimensionless() => Some(unit.value),
        _ => None,
    }
}

pub(super) fn value_to_fixed64_coerce(value: &Value) -> Result<Fixed64, EvalError> {
    match value {
        Value::Fixed64(v) => Ok(*v),
        Value::Unit(unit) if unit.is_dimensionless() => Ok(unit.value),
        Value::String(text) => Fixed64::parse_decimal(text)
            .ok_or_else(|| EvalError::from("수치 값이 필요합니다".to_string())),
        _ => match numeric_pack_approx(value) {
            Some(value) => Ok(value),
            None if exact_numeric_from_value(value)?.is_some() => Err(ddonirang_core::ArithmeticFaultKind::Overflow.into()),
            None => Err("수치 값이 필요합니다".to_string().into()),
        },
    }
}

pub(super) fn value_to_i64_strict(value: &Value) -> Result<i64, EvalError> {
    match value {
        Value::Fixed64(n) => {
            if n.frac_part() != 0 {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            Ok(n.int_part())
        }
        Value::Unit(unit) if unit.is_dimensionless() => {
            if unit.value.frac_part() != 0 {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            Ok(unit.value.int_part())
        }
        Value::String(text) => text
            .trim()
            .parse::<i64>()
            .map_err(|_| "정수 값이 필요합니다".to_string().into()),
        Value::Pack(_) | Value::Rational(_) | Value::Integer(_) => {
            let Some(exact) = exact_numeric_from_value(value)? else {
                return Err("정수 값이 필요합니다".to_string().into());
            };
            if !exact.is_integer() {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            let integer = exact.value.to_integer();
            integer
                .to_i64()
                .ok_or_else(|| EvalError::from("정수 값(i64 범위)이 필요합니다".to_string()))
        }
        _ => Err("정수 값이 필요합니다".to_string().into()),
    }
}

pub(super) fn parse_bigint_text(raw: &str, context: &str) -> Result<BigInt, EvalError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("{context} 정수 문자열이 비었습니다")
            .to_string()
            .into());
    }
    let (negative, digits) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest)
    } else {
        (false, trimmed)
    };
    let normalized = normalize_grouped_integer_digits(digits)
        .ok_or_else(|| EvalError::from(format!("{context} 정수 문자열 형식이 아닙니다")))?;
    if normalized.is_empty() {
        return Err(format!("{context} 정수 문자열 형식이 아닙니다")
            .to_string()
            .into());
    }
    let parsed = BigInt::parse_bytes(normalized.as_bytes(), 10)
        .ok_or_else(|| EvalError::from(format!("{context} 정수 문자열 형식이 아닙니다")))?;
    if negative {
        Ok(-parsed)
    } else {
        Ok(parsed)
    }
}

fn normalize_grouped_integer_digits(digits: &str) -> Option<String> {
    if digits.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(digits.len());
    let mut prev_was_digit = false;
    let mut prev_was_sep = false;
    for ch in digits.chars() {
        if ch.is_ascii_digit() {
            out.push(ch);
            prev_was_digit = true;
            prev_was_sep = false;
            continue;
        }
        if ch == '_' {
            if !prev_was_digit || prev_was_sep {
                return None;
            }
            prev_was_digit = false;
            prev_was_sep = true;
            continue;
        }
        return None;
    }
    if prev_was_sep {
        return None;
    }
    if out.is_empty() {
        return None;
    }
    Some(out)
}

fn extract_bigint_string(value: &Value) -> Option<String> {
    let Value::Pack(fields) = value else {
        return None;
    };
    if numeric_pack_kind(value) != Some(NUMERIC_KIND_BIG_INT) {
        return None;
    }
    fields.get("값").and_then(|v| match v {
        Value::String(text) => Some(text.clone()),
        _ => None,
    })
}

pub(super) fn bigint_from_value(value: &Value) -> Result<BigInt, EvalError> {
    match value {
        Value::Integer(value) => Ok(value.integer().clone()),
        Value::Rational(value) if value.ratio().is_integer() => Ok(value.ratio().to_integer()),
        Value::Fixed64(n) => {
            if n.frac_part() != 0 {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            Ok(BigInt::from(n.int_part()))
        }
        Value::Unit(unit) if unit.is_dimensionless() => {
            if unit.value.frac_part() != 0 {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            Ok(BigInt::from(unit.value.int_part()))
        }
        Value::String(text) => parse_bigint_text(text, "정수"),
        Value::Pack(_) => {
            if let Some(raw) = extract_bigint_string(value) {
                return parse_bigint_text(&raw, "큰바른수");
            }
            if numeric_pack_kind(value) == Some(NUMERIC_KIND_RATIONAL) {
                let ratio = exact_numeric_from_value(value)?
                    .ok_or_else(|| EvalError::from("정수 값이 필요합니다".to_string()))?;
                if !ratio.value.is_integer() {
                    return Err("정수 값이 필요합니다".to_string().into());
                }
                return Ok(ratio.value.to_integer());
            }
            if let Some(v) = numeric_pack_approx(value) {
                if v.frac_part() == 0 {
                    return Ok(BigInt::from(v.int_part()));
                }
            }
            Err("정수 값이 필요합니다".to_string().into())
        }
        _ => Err("정수 값이 필요합니다".to_string().into()),
    }
}

fn factorize_i64(mut n: i64) -> Vec<(i64, i32)> {
    let mut out = Vec::new();
    if n < 0 {
        n = -n;
    }
    if n < 2 {
        return out;
    }
    let mut p = 2i64;
    while p.saturating_mul(p) <= n {
        let mut exp = 0i32;
        while n % p == 0 {
            n /= p;
            exp += 1;
        }
        if exp > 0 {
            out.push((p, exp));
        }
        p = if p == 2 { 3 } else { p + 2 };
    }
    if n > 1 {
        out.push((n, 1));
    }
    out
}

fn bigint_bit_len(value: &BigInt) -> usize {
    if value.is_zero() {
        0
    } else {
        value.to_str_radix(2).trim_start_matches('-').len()
    }
}

fn is_probable_prime_bigint(n: &BigInt) -> bool {
    let one = BigInt::from(1u8);
    let two = BigInt::from(2u8);
    let three = BigInt::from(3u8);

    if n < &two {
        return false;
    }
    if n == &two || n == &three {
        return true;
    }
    if (n % &two).is_zero() {
        return false;
    }

    for prime in FACTOR_SMALL_PRIMES {
        let p = BigInt::from(prime);
        if n == &p {
            return true;
        }
        if (n % &p).is_zero() {
            return false;
        }
    }

    let n_minus_one = n - &one;
    let mut d = n_minus_one.clone();
    let mut s = 0u32;
    while (&d % &two).is_zero() {
        d /= &two;
        s += 1;
    }

    let bases = [2u64, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
    'witness: for base in bases {
        let a = BigInt::from(base);
        if &a >= n {
            continue;
        }
        let mut x = a.modpow(&d, n);
        if x == one || x == n_minus_one {
            continue;
        }
        for _ in 1..s {
            x = (&x * &x) % n;
            if x == n_minus_one {
                continue 'witness;
            }
        }
        return false;
    }
    // Known composites pass all twelve bases, such as 399165290221 * 798330580441.
    is_strong_lucas_probable_prime(n)
}

/// Jacobi symbol of `a` over a positive odd `n`.
fn jacobi_symbol(a: &BigInt, n: &BigInt) -> i32 {
    let mut a = a.mod_floor(n);
    let mut n = n.clone();
    let low_bits = |value: &BigInt| value.iter_u32_digits().next().unwrap_or(0);
    let mut sign = 1;
    while !a.is_zero() {
        while a.is_even() {
            a >>= 1;
            if matches!(low_bits(&n) % 8, 3 | 5) {
                sign = -sign;
            }
        }
        std::mem::swap(&mut a, &mut n);
        if low_bits(&a) % 4 == 3 && low_bits(&n) % 4 == 3 {
            sign = -sign;
        }
        a = a.mod_floor(&n);
    }
    if n == BigInt::from(1u8) { sign } else { 0 }
}

/// Strong Lucas test with Selfridge's parameters, for an odd `n` above 101.
fn is_strong_lucas_probable_prime(n: &BigInt) -> bool {
    let root = n.sqrt();
    if &root * &root == *n {
        // No parameter exists for a square.
        return false;
    }
    let mut d_param = 5i64;
    loop {
        match jacobi_symbol(&BigInt::from(d_param), n) {
            -1 => break,
            0 if &BigInt::from(d_param.abs()) < n => return false,
            _ => d_param = if d_param > 0 { -(d_param + 2) } else { -(d_param - 2) },
        }
    }
    let q_param = BigInt::from((1 - d_param) / 4);
    let d_param = BigInt::from(d_param);
    let mut odd: BigInt = n + 1;
    let mut twos = 0u32;
    while odd.is_even() {
        odd >>= 1;
        twos += 1;
    }
    let halve = |value: BigInt| {
        let value = value.mod_floor(n);
        (if value.is_even() { value } else { value + n }) >> 1
    };
    let double_index = |v: &BigInt, q_power: &BigInt| -> BigInt {
        let squared: BigInt = v * v;
        let twice: BigInt = q_power * 2;
        (squared - twice).mod_floor(n)
    };
    let mut u = BigInt::from(1u8);
    let mut v = BigInt::from(1u8);
    let mut q_power = q_param.mod_floor(n);
    for bit in odd.to_str_radix(2).bytes().skip(1) {
        u = (&u * &v).mod_floor(n);
        v = double_index(&v, &q_power);
        q_power = (&q_power * &q_power).mod_floor(n);
        if bit == b'1' {
            let next_u = halve(&u + &v);
            v = halve(&d_param * &u + &v);
            u = next_u;
            q_power = (&q_power * &q_param).mod_floor(n);
        }
    }
    if u.is_zero() || v.is_zero() {
        return true;
    }
    for _ in 1..twos {
        v = double_index(&v, &q_power);
        if v.is_zero() {
            return true;
        }
        q_power = (&q_power * &q_power).mod_floor(n);
    }
    false
}

fn pollard_rho_step(x: &BigInt, c: &BigInt, modulus: &BigInt) -> BigInt {
    ((x * x) + c) % modulus
}

fn factor_pollard_max_iters() -> usize {
    #[cfg(test)]
    {
        let override_iters = FACTOR_POLLARD_MAX_ITERS_OVERRIDE.with(|cell| cell.get());
        if let Some(value) = override_iters {
            return value;
        }
    }
    FACTOR_POLLARD_MAX_ITERS
}

#[cfg(test)]
pub(super) fn swap_factor_pollard_max_iters_for_test(value: usize) -> usize {
    FACTOR_POLLARD_MAX_ITERS_OVERRIDE.with(|cell| {
        let previous = cell.get().unwrap_or(usize::MAX);
        if value == usize::MAX {
            cell.set(None);
        } else {
            cell.set(Some(value));
        }
        previous
    })
}

fn factor_trial_fallback_limit() -> u64 {
    #[cfg(test)]
    {
        let override_limit = FACTOR_TRIAL_FALLBACK_LIMIT_OVERRIDE.with(|cell| cell.get());
        if let Some(value) = override_limit {
            return value;
        }
    }
    FACTOR_TRIAL_FALLBACK_LIMIT
}

fn factor_small_prime_max() -> u64 {
    FACTOR_SMALL_PRIMES.last().copied().unwrap_or(0)
}

pub(super) fn factor_policy_summary_text() -> String {
    format!(
        "bit_limit={};pollard_iters={};pollard_c_seeds={};pollard_x0_seeds={};fallback_limit={};small_prime_max={}",
        FACTOR_BIGINT_FACTOR_BITS_LIMIT,
        factor_pollard_max_iters(),
        FACTOR_POLLARD_C_SEED_LIMIT,
        FACTOR_POLLARD_X0_SEEDS.len(),
        factor_trial_fallback_limit(),
        factor_small_prime_max()
    )
}

#[cfg(test)]
pub(super) fn swap_factor_trial_fallback_limit_for_test(value: u64) -> u64 {
    FACTOR_TRIAL_FALLBACK_LIMIT_OVERRIDE.with(|cell| {
        let previous = cell.get().unwrap_or(u64::MAX);
        if value == u64::MAX {
            cell.set(None);
        } else {
            cell.set(Some(value));
        }
        previous
    })
}

fn fallback_trial_division_factor(n: &BigInt) -> Option<BigInt> {
    let mut candidate = 3u64;
    let limit = factor_trial_fallback_limit();
    while candidate <= limit {
        let factor = BigInt::from(candidate);
        if (&factor * &factor) > *n {
            break;
        }
        if (n % &factor).is_zero() {
            return Some(factor);
        }
        candidate += 2;
    }
    None
}

fn pollard_rho_factor(n: &BigInt) -> Option<BigInt> {
    let one = BigInt::from(1u8);
    let two = BigInt::from(2u8);

    if (n % &two).is_zero() {
        return Some(two);
    }
    if is_probable_prime_bigint(n) {
        return Some(n.clone());
    }

    for x0_seed in FACTOR_POLLARD_X0_SEEDS {
        for c_seed in 1u64..=FACTOR_POLLARD_C_SEED_LIMIT {
            let c = BigInt::from(c_seed);
            let mut x = BigInt::from(x0_seed);
            let mut y = BigInt::from(x0_seed);

            for _ in 0..factor_pollard_max_iters() {
                x = pollard_rho_step(&x, &c, n);
                y = pollard_rho_step(&y, &c, n);
                y = pollard_rho_step(&y, &c, n);
                let delta = if x >= y { &x - &y } else { &y - &x };
                let d = delta.gcd(n);
                if d == one {
                    continue;
                }
                if &d == n {
                    break;
                }
                return Some(d);
            }
        }
    }
    None
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct FactorizationStats {
    pub(super) used_small_prime: bool,
    pub(super) used_pollard: bool,
    pub(super) used_fallback: bool,
}

fn factor_route_for_bigint_done(stats: &FactorizationStats) -> &'static str {
    if stats.used_fallback && (stats.used_pollard || stats.used_small_prime) {
        return FACTOR_DECOMP_ROUTE_BIGINT_MIXED;
    }
    if stats.used_pollard && stats.used_small_prime {
        return FACTOR_DECOMP_ROUTE_BIGINT_MIXED;
    }
    if stats.used_fallback {
        return FACTOR_DECOMP_ROUTE_BIGINT_FALLBACK;
    }
    if stats.used_pollard {
        return FACTOR_DECOMP_ROUTE_BIGINT_POLLARD;
    }
    if stats.used_small_prime {
        return FACTOR_DECOMP_ROUTE_BIGINT_SMALL_PRIME;
    }
    FACTOR_DECOMP_ROUTE_BIGINT
}

fn factor_route_for_deferred(reason: &str) -> &'static str {
    match reason {
        FACTOR_DECOMP_DEFERRED_REASON_BIT_LIMIT => FACTOR_DECOMP_ROUTE_DEFERRED_BIT_LIMIT,
        FACTOR_DECOMP_DEFERRED_REASON_FACTOR_FAILED => FACTOR_DECOMP_ROUTE_DEFERRED_FACTOR_FAILED,
        _ => FACTOR_DECOMP_ROUTE_DEFERRED_FACTOR_FAILED,
    }
}

fn factorize_bigint_collect(
    n: BigInt,
    out: &mut Vec<BigInt>,
    stats: &mut FactorizationStats,
) -> bool {
    let one = BigInt::from(1u8);
    let two = BigInt::from(2u8);

    if n == one {
        return true;
    }
    if is_probable_prime_bigint(&n) {
        out.push(n);
        return true;
    }
    if (&n % &two).is_zero() {
        out.push(two.clone());
        return factorize_bigint_collect(n / &two, out, stats);
    }
    for prime in FACTOR_SMALL_PRIMES {
        let p = BigInt::from(prime);
        if (&n % &p).is_zero() {
            stats.used_small_prime = true;
            out.push(p.clone());
            return factorize_bigint_collect(n / &p, out, stats);
        }
    }

    let divisor = match pollard_rho_factor(&n) {
        Some(found) => {
            stats.used_pollard = true;
            found
        }
        None => match fallback_trial_division_factor(&n) {
            Some(found) => {
                stats.used_fallback = true;
                found
            }
            None => return false,
        },
    };
    if divisor == one || divisor == n {
        return false;
    }

    let quotient = &n / &divisor;
    factorize_bigint_collect(divisor, out, stats) && factorize_bigint_collect(quotient, out, stats)
}

fn factorize_bigint_full(
    n: BigInt,
) -> Result<(Vec<(BigInt, u32)>, FactorizationStats), &'static str> {
    let two = BigInt::from(2u8);
    if n < two {
        return Ok((Vec::new(), FactorizationStats::default()));
    }
    if bigint_bit_len(&n) > FACTOR_BIGINT_FACTOR_BITS_LIMIT {
        return Err(FACTOR_DECOMP_DEFERRED_REASON_BIT_LIMIT);
    }

    let mut primes = Vec::new();
    let mut stats = FactorizationStats::default();
    if !factorize_bigint_collect(n, &mut primes, &mut stats) {
        return Err(FACTOR_DECOMP_DEFERRED_REASON_FACTOR_FAILED);
    }
    primes.sort();

    let mut out: Vec<(BigInt, u32)> = Vec::new();
    for prime in primes {
        if let Some((last_prime, exp)) = out.last_mut() {
            if *last_prime == prime {
                *exp += 1;
                continue;
            }
        }
        out.push((prime, 1));
    }
    Ok((out, stats))
}

fn factor_canon(sign: i8, factors: &[(i64, i32)]) -> String {
    if factors.is_empty() {
        return if sign < 0 {
            "-1".to_string()
        } else {
            "1".to_string()
        };
    }
    let body = factors
        .iter()
        .map(|(prime, exp)| {
            if *exp == 1 {
                prime.to_string()
            } else {
                format!("{prime}^{exp}")
            }
        })
        .collect::<Vec<_>>()
        .join(" * ");
    if sign < 0 {
        format!("-{body}")
    } else {
        body
    }
}

fn factor_canon_bigint(sign: i8, factors: &[(BigInt, u32)]) -> String {
    if factors.is_empty() {
        return if sign < 0 {
            "-1".to_string()
        } else {
            "1".to_string()
        };
    }
    let body = factors
        .iter()
        .map(|(prime, exp)| {
            if *exp == 1 {
                prime.to_string()
            } else {
                format!("{prime}^{exp}")
            }
        })
        .collect::<Vec<_>>()
        .join(" * ");
    if sign < 0 {
        format!("-{body}")
    } else {
        body
    }
}

pub(super) fn make_big_int_value(value: &Value) -> Result<Value, EvalError> {
    let parsed = bigint_from_value(value)?;
    let text = parsed.to_string();
    let mut fields = BTreeMap::new();
    fields.insert("값".to_string(), Value::String(text));
    if let Some(v) = parsed.to_i64() {
        fields.insert(
            NUMERIC_PACK_APPROX_KEY.to_string(),
            Value::Fixed64(Fixed64::from_i64(v)),
        );
    }
    Ok(make_numeric_pack(NUMERIC_KIND_BIG_INT, fields))
}

pub(super) fn make_rational_value(numerator: &Value, denominator: &Value) -> Result<Value, EvalError> {
    let n = bigint_from_value(numerator)?;
    let d = bigint_from_value(denominator)?;
    if d.is_zero() {
        return Err(EvalError::RationalZeroDenominator);
    }
    let ratio = BigRational::new(n, d);
    Ok(make_rational_with_intent(&ratio, ExactDisplayIntent::Fraction))
}

pub(super) fn make_factor_value(value: &Value) -> Result<(Value, &'static str), EvalError> {
    let parsed = bigint_from_value(value)?;
    let sign: i8 = match parsed.sign() {
        Sign::Minus => -1,
        Sign::NoSign => 0,
        Sign::Plus => 1,
    };
    let (canon, status, deferred_reason, route, bit_len) = if parsed.is_zero() {
        (
            "0".to_string(),
            FACTOR_DECOMP_STATUS_DONE,
            None,
            FACTOR_DECOMP_ROUTE_ZERO,
            0usize,
        )
    } else if let Some(integer) = parsed.to_i64() {
        if integer == i64::MIN {
            let abs = -parsed.clone();
            let bit_len = bigint_bit_len(&abs);
            match factorize_bigint_full(abs) {
                Ok((factors, stats)) => (
                    factor_canon_bigint(sign, &factors),
                    FACTOR_DECOMP_STATUS_DONE,
                    None,
                    factor_route_for_bigint_done(&stats),
                    bit_len,
                ),
                Err(reason) => (
                    parsed.to_string(),
                    FACTOR_DECOMP_STATUS_DEFERRED,
                    Some(reason),
                    factor_route_for_deferred(reason),
                    bit_len,
                ),
            }
        } else {
            let factors = factorize_i64(integer);
            let abs = integer.unsigned_abs();
            let bit_len = if abs == 0 {
                0usize
            } else {
                (u64::BITS - abs.leading_zeros()) as usize
            };
            (
                factor_canon(sign, &factors),
                FACTOR_DECOMP_STATUS_DONE,
                None,
                FACTOR_DECOMP_ROUTE_I64,
                bit_len,
            )
        }
    } else {
        let abs = if sign < 0 {
            -parsed.clone()
        } else {
            parsed.clone()
        };
        let bit_len = bigint_bit_len(&abs);
        match factorize_bigint_full(abs) {
            Ok((factors, stats)) => (
                factor_canon_bigint(sign, &factors),
                FACTOR_DECOMP_STATUS_DONE,
                None,
                factor_route_for_bigint_done(&stats),
                bit_len,
            ),
            // bit 제한 또는 분해 실패 시에는 표현 안정성을 위해 지연으로 둔다.
            Err(reason) => (
                parsed.to_string(),
                FACTOR_DECOMP_STATUS_DEFERRED,
                Some(reason),
                factor_route_for_deferred(reason),
                bit_len,
            ),
        }
    };
    let mut fields = BTreeMap::new();
    fields.insert("값".to_string(), Value::String(parsed.to_string()));
    fields.insert("표기".to_string(), Value::String(canon));
    fields.insert(
        FACTOR_DECOMP_STATUS_KEY.to_string(),
        Value::String(status.to_string()),
    );
    fields.insert(
        "부호".to_string(),
        Value::Fixed64(Fixed64::from_i64(sign as i64)),
    );
    fields.insert(
        FACTOR_DECOMP_ROUTE_KEY.to_string(),
        Value::String(route.to_string()),
    );
    fields.insert(
        FACTOR_DECOMP_BITS_KEY.to_string(),
        Value::Fixed64(Fixed64::from_i64(bit_len as i64)),
    );
    if let Some(reason) = deferred_reason {
        fields.insert(
            FACTOR_DECOMP_DEFERRED_REASON_KEY.to_string(),
            Value::String(reason.to_string()),
        );
    }
    if let Some(v) = parsed.to_i64() {
        fields.insert(
            NUMERIC_PACK_APPROX_KEY.to_string(),
            Value::Fixed64(Fixed64::from_i64(v)),
        );
    }
    Ok((make_numeric_pack(NUMERIC_KIND_FACTOR, fields), status))
}

#[derive(Clone, Debug)]
pub(super) struct ExactNumeric {
    pub(super) value: BigRational,
}

impl ExactNumeric {
    pub(super) fn from_bigint(value: BigInt) -> Self {
        Self {
            value: BigRational::from_integer(value),
        }
    }

    pub(super) fn from_fixed64(value: Fixed64) -> Self {
        let num = BigInt::from(value.raw_i64());
        let den = BigInt::from(1_i64) << Fixed64::FRAC_BITS;
        Self {
            value: BigRational::new(num, den),
        }
    }

    pub(super) fn is_integer(&self) -> bool {
        self.value.is_integer()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExactClass { Integer, Rational, Unit, Binary64 }

impl ExactClass {
    /// 바른수 and 나눔수 are both exact, so one may be picked beside the other.
    fn selectable_with(self, other: Self) -> bool {
        let fraction = |class: Self| matches!(class, Self::Integer | Self::Rational);
        self == other || fraction(self) && fraction(other)
    }

    /// The same admission as ordinary arithmetic: 셈수 joins only 셈수 and 바른수.
    fn joined(self, other: Self) -> Result<Self, EvalError> {
        use ExactClass::*;
        Ok(match (self, other) {
            (Integer, class) | (class, Integer) => class,
            (Binary64, Binary64) => Binary64,
            (Binary64, _) | (_, Binary64) => return Err(numeric_type_mix()),
            (Unit, _) | (_, Unit) => Unit,
            (Rational, Rational) => Rational,
        })
    }

    fn join(operands: &[ExactOperand]) -> Result<Self, EvalError> {
        operands.iter().try_fold(Self::Integer, |class, operand| class.joined(operand.class))
    }

    fn value(self, value: BigRational, dim: UnitDim) -> Result<Value, EvalError> {
        Ok(match self {
            Self::Integer => make_integer_value(&value.to_integer()),
            Self::Rational => make_rational_pack_from_big_rational(&value),
            Self::Unit => Value::ExactUnit(ddonirang_core::exact_unit::ExactUnitValue::from_canonical(value, dim)
                .map_err(super::numeric_analysis::exact_unit_error)?),
            Self::Binary64 => Value::Binary64(binary64_result(&value, dim)?),
        })
    }
}

struct ExactOperand { value: BigRational, dim: UnitDim, class: ExactClass }

impl ExactOperand {
    fn read(value: &Value) -> Result<Self, EvalError> {
        let (value, dim, class) = match value {
            Value::Fixed64(number) if number.frac_part() == 0 =>
                (BigRational::from_integer(BigInt::from(number.int_part())), UnitDim::NONE, ExactClass::Integer),
            Value::Integer(number) => (number.ratio().clone(), UnitDim::NONE, ExactClass::Integer),
            Value::Rational(number) => (number.ratio().clone(), UnitDim::NONE, ExactClass::Rational),
            Value::ExactUnit(number) => (number.magnitude().clone(), number.dim(), ExactClass::Unit),
            Value::Binary64(number) => (number.exact_ratio(), number.dim(), ExactClass::Binary64),
            Value::Fixed64(_) | Value::Unit(_) => return Err(numeric_type_mix()),
            _ => return Err("수치가 필요합니다".to_string().into()),
        };
        Ok(Self { value, dim, class })
    }

    fn require_dimensionless(&self) -> Result<(), EvalError> {
        if self.dim.is_dimensionless() { return Ok(()); }
        Err(unit_error(UnitError::DimensionMismatch { left: self.dim, right: UnitDim::NONE }))
    }
}

fn has_new_numeric_carrier(values: &[Value]) -> bool {
    values.iter().any(|value| matches!(value,
        Value::Integer(_) | Value::Rational(_) | Value::ExactUnit(_) | Value::Binary64(_)))
}

fn numeric_type_mix() -> EvalError {
    EvalError::Lifecycle { code: "E_TYPE_MISMATCH",
        message: "값을 같은 수의 씨로 맞춰 주세요. 필요한 경우 셈수로 또는 나눔수로를 명시하세요.".into() }
}

/// The legacy carrier's exact value, rounded once to 셈수.
pub(super) fn fixed_to_binary64(value: Fixed64, dim: UnitDim) -> Result<ddonirang_core::binary64::Binary64Value, EvalError> {
    ddonirang_core::binary64::Binary64Value::from_exact(&ExactNumeric::from_fixed64(value).value, dim)
        .map_err(EvalError::Binary64Conversion)
}

fn binary64_result(value: &BigRational, dim: UnitDim) -> Result<ddonirang_core::binary64::Binary64Value, EvalError> {
    ddonirang_core::binary64::Binary64Value::from_arithmetic(value, dim)
        .map_err(|_| EvalError::Binary64Arithmetic(ddonirang_core::binary64::Binary64ArithmeticError::Overflow))
}

/// No value lies between a lower bound and a smaller upper bound.
pub(super) fn reversed_clamp_bounds() -> EvalError {
    "범위에맞추기의 아래 끝이 위 끝보다 큽니다. 아래 끝을 먼저, 위 끝을 뒤에 적으세요".to_string().into()
}

impl EvalContext<'_> {
    /// The established fixed-point lane owns its original fast path. New
    /// numeric carriers select an existing value without rounding or
    /// reconstructing it from its display. The caller has checked arity.
    pub(super) fn ordered_number_selection(&self, name: &str, args: &[Value]) -> Result<Option<Value>, EvalError> {
        use ddonirang_core::UnitDim;
        use ddonirang_lang::stdlib::builtin_registry as builtin;
        if args.iter().any(|value| matches!(value, Value::ExactNumber(number) if number.dim().is_dimensionless()))
            && args.iter().any(|value| !matches!(value, Value::ExactNumber(_))) {
            let kind = ddonirang_lang::TypeRef::Named("정확수".into());
            let exact = args.iter().map(|value| bind_declared_exact_number(value.clone(), &kind)).collect::<Result<Vec<_>, _>>()?;
            return self.ordered_number_selection(name, &exact);
        }
        if args.iter().all(|value| matches!(value, Value::ExactNumber(_))) {
            let less = |first: usize, second: usize|
                Ok::<_, EvalError>(matches!(self.eval_exact_numeric_infix("<", &args[first], &args[second])?, Value::Bool(true)));
            let selected = match name {
                builtin::MIN => if less(1, 0)? { 1 } else { 0 },
                builtin::MAX => if less(0, 1)? { 1 } else { 0 },
                _ if less(2, 1)? => return Err(reversed_clamp_bounds()),
                _ => if less(0, 1)? { 1 } else if less(2, 0)? { 2 } else { 0 },
            };
            return Ok(Some(args[selected].clone()));
        }
        let has_new_carrier = args.iter().any(|value| matches!(value,
            Value::Integer(_) | Value::Rational(_) | Value::ExactUnit(_) | Value::Binary64(_)));
        if !has_new_carrier { return Ok(None); }
        // 바른수 and 나눔수 compare exactly. The selected value keeps its own kind.
        let same_family = args.iter().all(|value| matches!(value, Value::Integer(_) | Value::Rational(_))
                || matches!(value, Value::Fixed64(number) if number.frac_part() == 0))
            || args.iter().all(|value| matches!((&args[0], value),
                (Value::ExactUnit(_), Value::ExactUnit(_)) | (Value::Binary64(_), Value::Binary64(_))));
        if !same_family {
            return Err(EvalError::Lifecycle { code: "E_TYPE_MISMATCH",
                message: "비교할 값은 같은 수의 씨로 맞춰 주세요. 필요한 경우 셈수로 또는 나눔수로를 명시하세요.".into() });
        }
        let mut numbers = Vec::with_capacity(args.len());
        let mut dimension = None;
        for value in args {
            let (ratio, dim) = match value {
                Value::Integer(number) => (number.ratio().clone(), UnitDim::NONE),
                Value::Fixed64(number) => (BigRational::from_integer(BigInt::from(number.int_part())), UnitDim::NONE),
                Value::Rational(number) => (number.ratio().clone(), UnitDim::NONE),
                Value::ExactUnit(number) => (number.magnitude().clone(), number.dim()),
                Value::Binary64(number) => (number.exact_ratio(), number.dim()),
                _ => unreachable!("checked selection carriers"),
            };
            if let Some(previous) = dimension {
                if previous != dim { return Err(unit_error(UnitError::DimensionMismatch { left: previous, right: dim })); }
            }
            dimension = Some(dim);
            numbers.push(ratio);
        }
        let compare = |first: usize, second: usize| -> Result<std::cmp::Ordering, EvalError> {
            let a = &numbers[first]; let b = &numbers[second];
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[a.numer(), a.denom(), b.numer(), b.denom()], &[])?;
            Ok(a.cmp(b))
        };
        let selected = match name {
            builtin::MIN => if compare(0, 1)?.is_gt() { 1 } else { 0 },
            builtin::MAX => if compare(0, 1)?.is_lt() { 1 } else { 0 },
            builtin::CLAMP if compare(1, 2)?.is_gt() => return Err(reversed_clamp_bounds()),
            builtin::CLAMP => if compare(0, 1)?.is_lt() { 1 } else if compare(0, 2)?.is_gt() { 2 } else { 0 },
            _ => unreachable!("checked ordered selection function"),
        };
        Ok(Some(args[selected].clone()))
    }

    /// A 바른수 range with a bound beyond the small carrier or from an exact root. The whole length is
    /// charged before any element is made.
    /// `시작..간격..=끝`: whole numbers only. The end is counted only when a
    /// step lands on it, and a step that walks away from the end is refused.
    pub(super) fn stepped_integer_range(&self, start: &Value, end: &Value, step: &Value, include_end: bool) -> Result<Value, EvalError> {
        let whole = |value: &Value, what: &str| -> Result<BigInt, EvalError> {
            match value {
                Value::ExactNumber(number) if number.dim().is_dimensionless() => match number.number().to_rational() {
                    Ok(ratio) if ratio.is_integer() => Ok(ratio.to_integer()),
                    _ => Err(format!("E_RANGE_STEP_WHOLE: 간격을 둔 범위의 {what}에는 바른수가 필요합니다").into()),
                },
                Value::Integer(number) => Ok(number.ratio().to_integer()),
                Value::Fixed64(number) if number.frac_part() == 0 => Ok(BigInt::from(number.int_part())),
                _ => Err(format!("E_RANGE_STEP_WHOLE: 간격을 둔 범위의 {what}에는 바른수가 필요합니다").into()),
            }
        };
        let (from, to, by) = (whole(start, "처음")?, whole(end, "끝")?, whole(step, "간격")?);
        if by.is_zero() { return Err(EvalError::RangeZeroStep { original_span: None }); }
        if (to > from && by.is_negative()) || (to < from && by.is_positive()) {
            return Err(format!("E_RANGE_STEP_DIRECTION: {from}에서 {to}(으)로 가는데 간격이 {by}입니다. 간격의 부호를 바꾸세요").into());
        }
        let distance = (&to - &from) * by.signum();
        let stride = by.abs();
        let length: BigInt = if include_end { &distance / &stride + BigInt::from(1) } else { (&distance + &stride - BigInt::from(1)) / &stride };
        let length = length.to_usize().unwrap_or(usize::MAX);
        {
            let mut meter = self.work_cost.borrow_mut();
            meter.preflight_exact_number_memory((length as u64).saturating_mul(8))?;
            meter.charge_element_visits(length)?;
        }
        // The elements are what `시작..=끝` gives for the same numbers.
        let small = [&from, &to].iter().all(|bound| bound.to_i64().is_some_and(|value| value.unsigned_abs() < (1u64 << 31)))
            && matches!((start, end), (Value::Fixed64(_), Value::Fixed64(_)));
        let mut items = Vec::with_capacity(length);
        let mut current = from;
        for _ in 0..length {
            items.push(if small { Value::Fixed64(Fixed64::from_i64(current.to_i64().expect("between two small bounds"))) } else { make_integer_value(&current) });
            current += &by;
        }
        Ok(Value::List(items))
    }

    pub(super) fn large_integer_range(&self, args: &[Value], include_end: bool) -> Result<Option<Value>, EvalError> {
        if !matches!(args.len(), 2 | 3) || !args.iter().any(|value| matches!(value, Value::Integer(_) | Value::ExactNumber(_))) { return Ok(None); }
        let mut numbers = Vec::with_capacity(3);
        for value in args {
            match value {
                // An exact root such as `(9) 제곱근` is a whole number here. Others
                // have no next element to count, so nothing is rounded silently.
                Value::ExactNumber(number) if number.dim().is_dimensionless() => match number.number().to_rational() {
                    Ok(ratio) if ratio.is_integer() => numbers.push(ratio.to_integer()),
                    _ => return Err("범위의 처음과 끝에는 정수가 필요합니다. 제곱근이 정수로 떨어지지 않으면 `((10) 제곱근) 바닥`처럼 정수로 바꾸어 적으세요".to_string().into()),
                },
                Value::Integer(number) => numbers.push(number.ratio().to_integer()),
                Value::Fixed64(number) if number.frac_part() == 0 => numbers.push(BigInt::from(number.int_part())),
                _ => return Ok(None),
            }
        }
        let step = numbers.get(2).cloned().unwrap_or_else(|| BigInt::from(1));
        if step.is_zero() { return Err(EvalError::RangeZeroStep { original_span: None }); }
        let distance = (&numbers[1] - &numbers[0]) * step.signum();
        let stride = step.abs();
        let length = if distance.is_negative() { BigInt::from(0) }
            else if include_end { distance / stride + 1 }
            else { (distance + &stride - 1) / stride };
        let length = length.to_usize().unwrap_or(usize::MAX);
        {
            let mut meter = self.work_cost.borrow_mut();
            meter.preflight_exact_number_memory((length as u64).saturating_mul(8))?;
            meter.charge_element_visits(length)?;
        }
        let mut items = Vec::with_capacity(length);
        let mut current = numbers[0].clone();
        for _ in 0..length {
            items.push(make_integer_value(&current));
            current += &step;
        }
        Ok(Some(Value::List(items)))
    }

    /// Absolute value in the input's own type. `None` keeps the established
    /// fixed-point lane for legacy carriers.
    pub(super) fn exact_absolute(&self, source: &Value) -> Result<Option<Value>, EvalError> {
        use ddonirang_core::exact_statistics::StatisticsError;
        let charge = |before: &[&BigInt], after: &[&BigInt]|
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after);
        Ok(Some(match source {
            // Only v25 has a wider whole number to hold this; older sources keep
            // their typed overflow.
            Value::Fixed64(value) if value.frac_part() == 0 && value.raw_i64() == i64::MIN
                && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 =>
                make_integer_value(&-BigInt::from(value.int_part())),
            Value::Integer(value) => {
                charge(&[value.ratio().numer()], &[])?;
                make_integer_value(&value.ratio().numer().abs())
            }
            Value::Rational(value) => {
                charge(&[value.ratio().numer(), value.ratio().denom()], &[])?;
                make_rational_with_intent(&value.ratio().abs(), value.display_intent())
            }
            Value::ExactUnit(value) => {
                charge(&[value.magnitude().numer(), value.magnitude().denom()], &[])?;
                Value::ExactUnit(ddonirang_core::exact_unit::ExactUnitValue::from_canonical_with_intent(
                    value.magnitude().abs(), value.dim(), value.saved_magnitude().display_intent(),
                ).map_err(super::numeric_analysis::exact_unit_error)?)
            }
            Value::Binary64(value) => Value::Binary64(if value.bits() >> 63 == 1 { value.negate() } else { *value }),
            Value::ExactNumber(value) => {
                let number = value.number();
                let negative = match (number.radical_parts(), number.to_rational()) {
                    (Some((negative, _)), _) => negative,
                    (None, Ok(rational)) => rational.is_negative(),
                    // A sum such as 1 - √2 has the sign that a comparison with 0 finds.
                    _ => number.exact_order(&ddonirang_core::exact_statistics::ExactNumber::from_rational(BigRational::from_integer(0.into())), charge)
                        .map_err(|error| match error {
                            StatisticsError::Resource(error) => EvalError::from(error),
                            _ => EvalError::ExactNumeric { code: "E_EXACT_OPERATION_UNDECIDABLE",
                                message: "현재 계산으로는 이 정확식의 부호를 결정할 수 없습니다".into() },
                        })?.is_lt(),
                };
                if !negative { return Ok(Some(source.clone())); }
                let positive = number.scale(&BigRational::from_integer((-1).into()), charge).map_err(|error| match error {
                    StatisticsError::Resource(error) => EvalError::from(error),
                    _ => EvalError::ExactNumeric { code: "E_EXACT_OPERATION_UNDECIDABLE",
                        message: "현재 계산으로는 이 정확식의 연산을 결정할 수 없습니다".into() },
                })?;
                Value::ExactNumber(std::sync::Arc::new(
                    ddonirang_core::exact_number::RuntimeExactNumber::from_quantity(positive, value.dim(), 64 * 1024 * 1024)
                        .map_err(|_| EvalError::ExactNumeric { code: "E_EXACT_NUMBER_RESOURCE_LIMIT",
                            message: "정확수 표현에 필요한 자원 한도를 넘었습니다".into() })?))
            }
            _ => return Ok(None),
        }))
    }

    /// `start + (end - start) * t`, exact for exact inputs and rounded once for
    /// binary64. Integers stay integers; any 나눔수 input makes a 나눔수.
    pub(super) fn exact_linear_interpolation(&self, args: &[Value]) -> Result<Option<Value>, EvalError> {
        if !has_new_numeric_carrier(args) { return Ok(None); }
        let operands = args.iter().map(ExactOperand::read).collect::<Result<Vec<_>, _>>()?;
        let [start, end, t] = operands.as_slice() else { return Ok(None); };
        let class = ExactClass::join(&operands)?;
        if start.dim != end.dim {
            return Err(unit_error(UnitError::DimensionMismatch { left: end.dim, right: start.dim }));
        }
        t.require_dimensionless()?;
        let value = self.interpolate(&start.value, &end.value, &t.value)?;
        class.value(value, start.dim).map(Some)
    }

    fn interpolate(&self, start: &BigRational, end: &BigRational, t: &BigRational) -> Result<BigRational, EvalError> {
        let mut meter = self.work_cost.borrow_mut();
        meter.charge_bigint_rational_primitive(
            &[start.numer(), start.denom(), end.numer(), end.denom(), t.numer(), t.denom()], &[])?;
        let value = start + (end - start) * t;
        meter.charge_bigint_rational_primitive(&[], &[value.numer(), value.denom()])?;
        Ok(value)
    }

    /// Selects `start` or `end` unchanged after an exact threshold comparison.
    pub(super) fn exact_step_interpolation(&self, args: &[Value]) -> Result<Option<Value>, EvalError> {
        if !has_new_numeric_carrier(args) { return Ok(None); }
        let operands = args.iter().map(ExactOperand::read).collect::<Result<Vec<_>, _>>()?;
        let [start, end, t, threshold] = operands.as_slice() else { return Ok(None); };
        if !start.class.selectable_with(end.class) { return Err(numeric_type_mix()); }
        ExactClass::join(&operands[2..])?;
        if start.dim != end.dim {
            return Err(unit_error(UnitError::DimensionMismatch { left: start.dim, right: end.dim }));
        }
        t.require_dimensionless()?;
        threshold.require_dimensionless()?;
        self.work_cost.borrow_mut().charge_bigint_rational_primitive(
            &[t.value.numer(), t.value.denom(), threshold.value.numer(), threshold.value.denom()], &[])?;
        Ok(Some(args[usize::from(t.value >= threshold.value)].clone()))
    }

    /// Quantile over exact or binary64 elements. The rank is exact, so a
    /// 나눔수 position never depends on fixed-point rounding.
    pub(super) fn exact_quantile(&self, args: &[Value]) -> Result<Option<Value>, EvalError> {
        let [Value::List(items), position, rest @ ..] = args else { return Ok(None); };
        if rest.len() > 1 || !(has_new_numeric_carrier(items) || has_new_numeric_carrier(std::slice::from_ref(position))) {
            return Ok(None);
        }
        let mut values = Vec::with_capacity(items.len());
        for item in items {
            self.work_cost.borrow_mut().charge_element_visits(1)?;
            values.push((ExactOperand::read(item)?, item));
        }
        if let Some((first, _)) = values.first() {
            for (item, _) in &values[1..] {
                if !item.class.selectable_with(first.class) { return Err(numeric_type_mix()); }
                if item.dim != first.dim {
                    return Err(unit_error(UnitError::DimensionMismatch { left: first.dim, right: item.dim }));
                }
            }
        }
        let p = ExactOperand::read(position)?;
        p.require_dimensionless()?;
        if p.value.is_negative() || p.value > BigRational::from_integer(1.into()) {
            return Err(EvalError::QuantileDomain { message: "분위수 p는 0..1 범위여야 합니다", original_span: None });
        }
        let mode = match rest.first() {
            Some(mode) => super::numeric_analysis::parse_percentile_mode(mode)?,
            None => super::numeric_analysis::PercentileMode::Linear,
        };
        let Some((first, _)) = values.first() else { return Ok(Some(Value::None)); };
        let dim = first.dim;
        let element_class = values.iter().try_fold(first.class, |class, (item, _)| class.joined(item.class))?;
        super::builtin_calls::sort_metered(&mut values, |a, b| Ok(a.0.value.cmp(&b.0.value)), |a, b| {
            let mut meter = self.work_cost.borrow_mut();
            meter.charge_element_visits(1)?;
            meter.charge_bigint_rational_primitive(
                &[a.0.value.numer(), a.0.value.denom(), b.0.value.numer(), b.0.value.denom()], &[]).map_err(Into::into)
        })?;
        let index = |value: BigInt| value.to_usize().filter(|index| *index < values.len())
            .ok_or_else(|| EvalError::from("분위수 인덱스가 범위를 벗어났습니다".to_string()));
        match mode {
            super::numeric_analysis::PercentileMode::NearestRank => {
                let rank = &p.value * BigRational::from_integer(BigInt::from(values.len()));
                // A binary64 product is rounded before the ceiling: 0.1 of ten
                // elements is the first element, not the second.
                let rank = if p.class == ExactClass::Binary64 {
                    binary64_result(&rank, UnitDim::NONE)?.exact_ratio()
                } else { rank };
                let rank = rank.ceil().to_integer().max(BigInt::from(1));
                Ok(Some(values[index(rank - 1)?].1.clone()))
            }
            super::numeric_analysis::PercentileMode::Linear => {
                let class = element_class.joined(p.class)?;
                let place = &p.value * BigRational::from_integer(BigInt::from(values.len() - 1));
                let low = place.floor();
                let base = &values[index(low.to_integer())?].0.value;
                let next = &values[index(place.ceil().to_integer())?].0.value;
                let value = self.interpolate(base, next, &(&place - &low))?;
                class.value(value, dim).map(Some)
            }
        }
    }

    pub(super) fn evaluate_exact_root(&self, source: &Value) -> Result<Value, EvalError> {
        use ddonirang_core::exact_number::RuntimeExactNumber;
        use ddonirang_core::exact_statistics::{exact_square_root, StatisticsError};
        let (ratio, input_dim) = match source {
            Value::Integer(value) => (value.ratio().clone(), UnitDim::NONE),
            Value::Rational(value) => (value.ratio().clone(), UnitDim::NONE),
            Value::ExactUnit(value) => (value.magnitude().clone(), value.dim()),
            Value::ExactNumber(value) => (value.number().to_rational().map_err(|_| EvalError::ExactNumeric {
                code: "E_EXACT_SQRT_UNDECIDABLE", message: "제곱근이 든 정확한 수에 다시 제곱근을 씌울 수 없습니다. 근삿값으로 이어 가려면 `(값 셈수로)`를 쓰고, 이름의 처음 값도 `(2) 셈수로`처럼 적으세요".into(),
            })?, value.dim()),
            Value::Fixed64(value) if value.frac_part() == 0 =>
                (BigRational::from_integer(BigInt::from(value.int_part())), UnitDim::NONE),
            _ => return Err(EvalError::ExactNumeric { code: "E_TYPE_MISMATCH", message: "정확 제곱근에는 정확한 수가 필요합니다".into() }),
        };
        let dim = input_dim.sqrt().ok_or_else(|| EvalError::ExactNumeric {
            code: "E_EXACT_SQRT_DIMENSION", message: "단위 차원의 제곱근 지수가 정수가 아닙니다".into(),
        })?;
        let number = exact_square_root(&ratio, |before, after|
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after))
            .map_err(|error| match error {
                StatisticsError::Resource(error) => EvalError::from(error),
                StatisticsError::NegativeRadicand => EvalError::ExactNumeric { code: "E_EXACT_SQRT_NEGATIVE", message: "음수의 실수 제곱근은 정의되지 않습니다".into() },
                _ => EvalError::ExactNumeric { code: "E_EXACT_SQRT_UNDECIDABLE", message: "정확 제곱근을 계산할 수 없습니다".into() },
            })?;
        let value = RuntimeExactNumber::from_quantity(number, dim, 64 * 1024 * 1024)
            .map_err(|_| EvalError::from("E_EXACT_NUMBER_RESOURCE_LIMIT: 정확수 표현에 필요한 자원 한도를 넘었습니다".to_string()))?;
        Ok(Value::ExactNumber(std::sync::Arc::new(value)))
    }

    pub(super) fn apply_exact_number_suffix(&self, value: &ddonirang_core::exact_number::RuntimeExactNumber, symbol: &str) -> Result<Value, EvalError> {
        use ddonirang_core::{exact_number::RuntimeExactNumber, exact_unit::ExactUnitValue};
        let (dim, scale, offset) = if let Some(spec) = ddonirang_core::units::unit_spec_from_symbol(symbol) {
            let offset = ExactUnitValue::canonical_magnitude(&BigRational::zero(), spec);
            let scale = ExactUnitValue::canonical_magnitude(&BigRational::from_integer(1.into()), spec) - &offset;
            (spec.dim, scale, offset)
        } else {
            let (dim, scale) = ddonirang_core::units::linear_unit_expression(symbol)
                .ok_or_else(|| EvalError::from(format!("단위 '{symbol}'를 알 수 없습니다")))?;
            (dim, scale, BigRational::zero())
        };
        if !value.dim().is_dimensionless() {
            if value.dim() != dim { return Err(EvalError::UnitMismatch { left: value.dim(), right: dim, legacy_span: None }); }
            return Ok(Value::ExactNumber(std::sync::Arc::new(value.clone())));
        }
        let charge = |before: &[&BigInt], after: &[&BigInt]| self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after);
        let number = value.number().scale(&scale, charge).and_then(|number| number.add_rational(&offset, charge))
            .map_err(|error| match error {
                ddonirang_core::exact_statistics::StatisticsError::Resource(error) => EvalError::from(error),
                _ => EvalError::ExactNumeric { code: "E_EXACT_OPERATION_UNDECIDABLE", message: "이 정확식의 단위 변환을 현재 규칙으로 결정할 수 없습니다".into() },
            })?;
        let quantity = RuntimeExactNumber::from_quantity(number, dim, 64 * 1024 * 1024)
            .map_err(|_| EvalError::ExactNumeric { code: "E_EXACT_NUMBER_RESOURCE_LIMIT", message: "정확수 표현에 필요한 자원 한도를 넘었습니다".into() })?;
        Ok(Value::ExactNumber(std::sync::Arc::new(quantity)))
    }

    pub(super) fn eval_exact_numeric_infix(&self, op: &str, left: &Value, right: &Value) -> Result<Value, EvalError> {
        use ddonirang_core::exact_number::RuntimeExactNumber;
        use ddonirang_core::exact_statistics::{ExactNumber, StatisticsError};
        fn input(value: &Value) -> Result<(ExactNumber, UnitDim), EvalError> {
            match value {
                Value::ExactNumber(value) => Ok((value.number().clone(),value.dim())),
                Value::ExactUnit(value) => Ok((ExactNumber::from_rational(value.magnitude().clone()),value.dim())),
                Value::Integer(value) => Ok((ExactNumber::from_rational(value.ratio().clone()),UnitDim::NONE)),
                Value::Rational(value) => Ok((ExactNumber::from_rational(value.ratio().clone()),UnitDim::NONE)),
                Value::Fixed64(value) if value.frac_part() == 0 => Ok((ExactNumber::from_rational(BigRational::from_integer(BigInt::from(value.int_part()))),UnitDim::NONE)),
                _ => Err(EvalError::ExactNumeric { code: "E_TYPE_MISMATCH", message: "정확수 연산에는 바른수, 나눔수, 정확수가 필요합니다".into() }),
            }
        }
        let (a, left_dim) = input(left)?;
        let (b, right_dim) = input(right)?;
        let dimension = if matches!(op, "*" | "/") {
            left_dim.checked_combine(right_dim, op == "/").ok_or_else(|| EvalError::ExactNumeric { code: "E_UNIT_DIMENSION_OVERFLOW", message: "단위 차원 지수 범위를 넘었습니다".into() })?
        } else {
            if left_dim != right_dim { return Err(EvalError::UnitMismatch { left: left_dim, right: right_dim, legacy_span: None }); }
            left_dim
        };
        let charge = |before: &[&BigInt], after: &[&BigInt]|
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after);
        if matches!(op, "==" | "!=" | "<" | "<=" | ">" | ">=") {
            // The two single-root forms compare as they always did.
            let order = match a.checked_equal(&b) {
                Some(equal) if matches!(op, "==" | "!=") => return Ok(Value::Bool(equal == (op == "=="))),
                _ => a.exact_order(&b, charge).map_err(|error| match error {
                    StatisticsError::Resource(error) => error.into(),
                    _ => EvalError::ExactNumeric { code: "E_EXACT_COMPARISON_UNDECIDABLE",
                        message: "두 정확식이 너무 가까워 현재 계산으로는 견줄 수 없습니다".into() },
                })?,
            };
            return Ok(Value::Bool(match op {
                "==" => order.is_eq(), "!=" => order.is_ne(), "<" => order.is_lt(),
                "<=" => order.is_le(), ">" => order.is_gt(), _ => order.is_ge(),
            }));
        }
        let result = match op {
            "+" => a.add(&b, charge),
            "-" => b.scale(&BigRational::from_integer((-1).into()), charge).and_then(|negated| a.add(&negated, charge)),
            "*" => a.multiply(&b, charge),
            "/" => a.divide(&b, charge),
            // a - b * trunc(a / b): the sign follows the left side, as for the other numbers.
            "%" => a.divide(&b, charge).and_then(|quotient| {
                let side = |ratio: &BigRational| ratio.trunc();
                let whole = match quotient.to_rational() {
                    Ok(ratio) => ratio.trunc(),
                    Err(_) => quotient.grid_representative(side, charge)?.trunc(),
                };
                a.add(&b.scale(&-whole, charge)?, charge)
            }),
            _ => Err(StatisticsError::UndecidableOperation),
        }.map_err(|error| match error {
            StatisticsError::Resource(error) => error.into(),
            StatisticsError::DivisionByZero => EvalError::DivisionByZero,
            _ => EvalError::ExactNumeric { code: "E_EXACT_OPERATION_UNDECIDABLE", message: "현재 계산으로는 이 정확식의 연산을 결정할 수 없습니다".into() },
        })?;
        let value = RuntimeExactNumber::from_quantity(result, dimension, 64 * 1024 * 1024)
            .map_err(|_| EvalError::ExactNumeric { code: "E_EXACT_NUMBER_RESOURCE_LIMIT", message: "정확수 표현에 필요한 자원 한도를 넘었습니다".into() })?;
        Ok(Value::ExactNumber(std::sync::Arc::new(value)))
    }

    pub(super) fn convert_exact_integer(&self, source: &Value) -> Result<Value, EvalError> {
        use ddonirang_core::exact_statistics::RationalConversionError;
        let ratio = match source {
            Value::Integer(value) => return Ok(Value::Integer(value.clone())),
            Value::Fixed64(value) if value.frac_part() == 0 => return Ok(Value::Fixed64(*value)),
            Value::Rational(value) => value.ratio().clone(),
            Value::ExactNumber(value) if value.dim().is_dimensionless() => value.number().to_rational().map_err(|error| {
                match error {
                    RationalConversionError::Irrational => EvalError::ExactNumeric { code: "E_EXACT_TO_INTEGER_NONINTEGER", message: "이 정확수는 바른수로 나타낼 수 없습니다".into() },
                    RationalConversionError::Undecidable => EvalError::ExactNumeric { code: "E_EXACT_TO_INTEGER_UNDECIDABLE", message: "현재 계산으로는 이 값이 바른수인지 판정할 수 없습니다".into() },
                }
            })?,
            _ => return Err(EvalError::ExactNumeric { code: "E_TYPE_MISMATCH", message: "바른수로 변환에는 정확한 수가 필요합니다".into() }),
        };
        self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[ratio.numer(), ratio.denom()], &[])?;
        if !ratio.is_integer() {
            return Err(EvalError::ExactNumeric { code: "E_EXACT_TO_INTEGER_NONINTEGER", message: "이 정확수는 바른수로 나타낼 수 없습니다".into() });
        }
        Ok(make_integer_value(ratio.numer()))
    }

    pub(super) fn convert_number(&self, source: &Value, to_binary64: bool) -> Result<Value, EvalError> {
        use ddonirang_core::binary64::Binary64Value;
        use ddonirang_core::exact_unit::ExactUnitValue;
        let (ratio, dim) = match source {
            Value::Formula(formula) if to_binary64 => {
                if formula.is_degree() {
                    return Err("도 단위의 값은 바로 셈수로 바꿀 수 없습니다. 각도를 라디안으로 바꾼 뒤 셈수로를 쓰세요.".to_owned().into());
                }
                if let Some(advice) = formula.degree_trig_advice() {
                    return Err(advice.into());
                }
                return Err("변환할 수 크기 또는 수의 씨가 맞지 않습니다".to_owned().into());
            }
            Value::ExactNumber(value) if to_binary64 => {
                let bits = value.number().nearest_binary64_bits(|before, after|
                    self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after))
                    .map_err(|error| match error {
                        ddonirang_core::exact_statistics::StatisticsError::Resource(error) => error.into(),
                        _ => EvalError::ExactNumeric { code: "E_EXACT_OPERATION_UNDECIDABLE",
                            message: "현재 계산으로는 이 정확식을 셈수로 바꿀 수 없습니다".into() },
                    })?.map_err(EvalError::Binary64Conversion)?;
                return Binary64Value::from_bits(bits, value.dim()).map(Value::Binary64).map_err(EvalError::Binary64Conversion);
            }
            Value::ExactNumber(value) if !to_binary64 => (value.number().to_rational().map_err(|error| EvalError::ExactNumeric { code: error.code(), message: error.message().into() })?, value.dim()),
            Value::Binary64(value) if to_binary64 => return Ok(Value::Binary64(*value)),
            Value::Binary64(value) => (value.exact_ratio(), value.dim()),
            Value::ExactUnit(unit) if to_binary64 => (unit.magnitude().clone(), unit.dim()),
            Value::Rational(value) => (value.ratio().clone(), ddonirang_core::UnitDim::NONE),
            Value::Integer(value) => (value.ratio().clone(), ddonirang_core::UnitDim::NONE),
            Value::Fixed64(value) => (ExactNumeric::from_fixed64(*value).value, ddonirang_core::UnitDim::NONE),
            Value::Unit(unit) => (ExactNumeric::from_fixed64(unit.value).value, unit.dim),
            _ => return Err("변환할 수 크기 또는 수의 씨가 맞지 않습니다".to_string().into()),
        };
        self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[ratio.numer(), ratio.denom()], &[])?;
        if to_binary64 {
            return Binary64Value::from_exact(&ratio, dim).map(Value::Binary64).map_err(EvalError::Binary64Conversion);
        }
        if dim.is_dimensionless() {
            Ok(make_rational_with_intent(&ratio, ExactDisplayIntent::Fraction))
        } else {
            ExactUnitValue::from_canonical_with_intent(ratio, dim, ExactDisplayIntent::Fraction)
                .map(Value::ExactUnit).map_err(super::numeric_analysis::exact_unit_error)
        }
    }

    pub(super) fn eval_barunsu_infix(&self, op: &str, left: &Value, right: &Value) -> Result<Value, EvalError> {
        if let (Value::Fixed64(a), Value::Fixed64(b)) = (left, right) {
            if a.frac_part() == 0 && b.frac_part() == 0 {
                let (a, b) = (a.int_part(), b.int_part());
                let value = match op {
                    "+" => a + b, "-" => a - b, "*" => a * b,
                    "%" if b == 0 => return Err(unit_error(UnitError::DivisionByZero)),
                    "%" => a % b, _ => unreachable!("integer operator"),
                };
                if let Ok(small) = i32::try_from(value) {
                    return Ok(Value::Fixed64(Fixed64::from_i32(small)));
                }
            }
        }
        self.charge_big_number_parts(&[left, right])?;
        let a = bigint_from_value(left)?;
        let b = bigint_from_value(right)?;
        let result = match op {
            "+" => a + b, "-" => a - b, "*" => a * b,
            "%" if b.is_zero() => return Err(unit_error(UnitError::DivisionByZero)),
            "%" => a % b, _ => unreachable!("integer operator"),
        };
        self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[], &[&result])?;
        Ok(make_integer_value(&result))
    }

    /// A whole power of a value that may hold square roots.
    pub(super) fn eval_exact_number_power(&self, base: &Value, exponent: i64) -> Result<Value, EvalError> {
        let one = make_integer_value(&BigInt::from(1));
        if exponent == 0 {
            if matches!(self.eval_exact_numeric_infix("==", base, &make_integer_value(&BigInt::from(0)))?, Value::Bool(true)) {
                return Err("0의 0제곱은 정의되지 않습니다".to_owned().into());
            }
            // The kind of a power is the kind of its base.
            return self.eval_exact_numeric_infix("/", base, base);
        }
        let mut factor = if exponent < 0 { self.eval_exact_numeric_infix("/", &one, base)? } else { base.clone() };
        let mut remaining = exponent.unsigned_abs();
        let mut result: Option<Value> = None;
        loop {
            if remaining & 1 == 1 {
                result = Some(match result {
                    Some(value) => self.eval_exact_numeric_infix("*", &value, &factor)?,
                    None => factor.clone(),
                });
            }
            remaining >>= 1;
            if remaining == 0 { break; }
            factor = self.eval_exact_numeric_infix("*", &factor, &factor)?;
        }
        Ok(result.expect("nonzero exponent"))
    }

    pub(super) fn eval_exact_rational_power(
        &self,
        mut base: BigRational,
        exponent: i64,
    ) -> Result<BigRational, EvalError> {
        if base.is_zero() && exponent <= 0 {
            return if exponent == 0 {
                Err("0의 0제곱은 정의되지 않습니다".to_owned().into())
            } else {
                Err(unit_error(UnitError::DivisionByZero))
            };
        }
        if exponent < 0 {
            base = base.recip();
        }
        let mut remaining = exponent.unsigned_abs();
        let bits_per_power = base.numer().bits().max(base.denom().bits()).saturating_sub(1);
        let lower_bound_bytes = bits_per_power.saturating_mul(remaining) / 8;
        self.work_cost.borrow().preflight_exact_primitive_work(lower_bound_bytes)?;
        let mut result = BigRational::from_integer(BigInt::from(1));
        let multiply = |left: &BigRational, right: &BigRational| -> Result<BigRational, EvalError> {
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                &[left.numer(), left.denom(), right.numer(), right.denom()],
                &[],
            )?;
            let product = left * right;
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                &[],
                &[product.numer(), product.denom()],
            )?;
            Ok(product)
        };
        while remaining != 0 {
            if remaining & 1 != 0 {
                result = multiply(&result, &base)?;
            }
            remaining >>= 1;
            if remaining != 0 {
                base = multiply(&base, &base)?;
            }
        }
        Ok(result)
    }
}

// Infix operations only read operands. Keep the existing conversion and errors
// for legacy carriers, but borrow the canonical ratios already held by values.
fn infix_ratio(value: &Value) -> Result<Option<std::borrow::Cow<'_, BigRational>>, EvalError> {
    use std::borrow::Cow;
    match value {
        Value::Integer(number) => Ok(Some(Cow::Borrowed(number.ratio()))),
        Value::Rational(number) => Ok(Some(Cow::Borrowed(number.ratio()))),
        _ => Ok(exact_numeric_from_value(value)?.map(|exact| Cow::Owned(exact.value))),
    }
}

pub(super) fn eval_exact_numeric_infix(
    op: &str,
    left: &Value,
    right: &Value,
) -> Result<Option<Value>, EvalError> {
    if !is_exact_numeric_family_value(left) && !is_exact_numeric_family_value(right) {
        return Ok(None);
    }
    let left_kind = numeric_pack_kind(left);
    let right_kind = numeric_pack_kind(right);
    let both_factor =
        left_kind == Some(NUMERIC_KIND_FACTOR) && right_kind == Some(NUMERIC_KIND_FACTOR);
    let Some(left_exact) = infix_ratio(left)? else {
        return Ok(None);
    };
    let Some(right_exact) = infix_ratio(right)? else {
        return Ok(None);
    };

    use ddonirang_numeric::{exact_binary_ratio, ExactBinaryError};
    let Some(value) = exact_binary_ratio(op, left_exact.as_ref(), right_exact.as_ref())
        .map_err(|error| match error {
            ExactBinaryError::DivisionByZero => unit_error(UnitError::DivisionByZero),
            ExactBinaryError::IntegerOperandsRequired => {
                "나머지 연산은 정수형(바른수/곱수)만 지원합니다".to_owned().into()
            }
        })?
    else {
        return Ok(None);
    };
    let out = ExactNumeric { value };
    if both_factor && matches!(op, "*" | "/") && out.is_integer() {
        let integer = out.value.to_integer();
        let (value, _) = make_factor_value(&make_integer_value(&integer))?;
        return Ok(Some(value));
    }
    let prefer_rational = op == "/"
        || left_kind == Some(NUMERIC_KIND_RATIONAL)
        || right_kind == Some(NUMERIC_KIND_RATIONAL)
        || both_factor && matches!(op, "+" | "-")
        || !left_exact.is_integer()
        || !right_exact.is_integer();
    if prefer_rational {
        let intent = value_display_intent(left).combine(value_display_intent(right), op == "/");
        return Ok(Some(make_rational_with_intent(&out.value, intent)));
    }
    if !prefer_rational && out.is_integer()
        && (left_kind == Some(NUMERIC_KIND_INTEGER) || right_kind == Some(NUMERIC_KIND_INTEGER)) {
        return Ok(Some(make_integer_value(out.value.numer())));
    }
    Ok(Some(exact_numeric_to_value(out, prefer_rational)))
}

pub(super) fn eval_exact_numeric_compare_infix(
    op: &str,
    left: &Value,
    right: &Value,
) -> Result<Option<bool>, EvalError> {
    // The operator expectation must issue source literals before evaluation.
    // Do not reverse-convert an otherwise anonymous Fixed64 to a rational at
    // equality time, including recursive collection comparisons. Preserve the
    // existing integer-family/i64 producer path. Only typed integer and
    // rational carriers may cross here; anonymous Fixed64 stays unresolved.
    // F5-GA[EXACT-KIND]: 같은 불변 값이 Some(나눔수)인 분기에서만 다시 읽으며 두 조회 사이 변경이 없다.
    let unresolved = if numeric_pack_kind(left) == Some(NUMERIC_KIND_RATIONAL) && matches!(right, Value::Fixed64(_)) {
        Some(("오른쪽", numeric_pack_kind(left).expect("exact kind")))
    } else if numeric_pack_kind(right) == Some(NUMERIC_KIND_RATIONAL) && matches!(left, Value::Fixed64(_)) {
        Some(("왼쪽", numeric_pack_kind(right).expect("exact kind")))
    } else { None };
    if let Some((side, exact_kind))=unresolved {
        return Err(format!("E_NUMERIC_COMPARISON_TYPE_UNRESOLVED: {op} 비교에서 {exact_kind}와 비교할 {side} 계산식의 수 종류를 확정할 수 없습니다. 미지원 수 혼합을 참·거짓으로 처리하지 않습니다. 두 값을 같은 수 종류로 명시해 주세요").into());
    }
    if let (Some(left), Some(right)) = (numeric_pack_kind(left), numeric_pack_kind(right)) {
        if left != right && !matches!((left, right),
            (NUMERIC_KIND_INTEGER, NUMERIC_KIND_RATIONAL)
            | (NUMERIC_KIND_RATIONAL, NUMERIC_KIND_INTEGER)) {
            return Err(format!("E_NUMERIC_COMPARISON_TYPE_MISMATCH: {op} 비교의 왼쪽은 {left}, 오른쪽은 {right}입니다. 형식이 정해진 서로 다른 수 종류는 자동 변환하여 비교하지 않습니다").into());
        }
    }
    if !is_exact_numeric_family_value(left) && !is_exact_numeric_family_value(right) {
        return Ok(None);
    }
    let Some(left_exact) = infix_ratio(left)? else {
        return Ok(None);
    };
    let Some(right_exact) = infix_ratio(right)? else {
        return Ok(None);
    };
    let ord = left_exact.as_ref().cmp(right_exact.as_ref());
    let out = match op {
        "==" => ord == std::cmp::Ordering::Equal,
        "!=" => ord != std::cmp::Ordering::Equal,
        "<" => ord == std::cmp::Ordering::Less,
        "<=" => ord != std::cmp::Ordering::Greater,
        ">" => ord == std::cmp::Ordering::Greater,
        ">=" => ord != std::cmp::Ordering::Less,
        _ => return Ok(None),
    };
    Ok(Some(out))
}

pub(super) fn is_exact_numeric_family_value(value: &Value) -> bool {
    matches!(
        numeric_pack_kind(value),
        Some(NUMERIC_KIND_BIG_INT | NUMERIC_KIND_RATIONAL | NUMERIC_KIND_FACTOR | NUMERIC_KIND_INTEGER)
    )
}

pub(super) fn exact_numeric_from_value(value: &Value) -> Result<Option<ExactNumeric>, EvalError> {
    match value {
        Value::Rational(value) => Ok(Some(ExactNumeric { value: value.ratio().clone() })),
        Value::Integer(value) => Ok(Some(ExactNumeric { value: value.ratio().clone() })),
        Value::Fixed64(n) => Ok(Some(ExactNumeric::from_fixed64(*n))),
        Value::Unit(unit) if unit.is_dimensionless() => {
            Ok(Some(ExactNumeric::from_fixed64(unit.value)))
        }
        Value::Pack(fields) => match numeric_pack_kind(value) {
            Some(NUMERIC_KIND_BIG_INT) => {
                let raw = fields
                    .get("값")
                    .and_then(|v| match v {
                        Value::String(text) => Some(text.as_str()),
                        _ => None,
                    })
                    .ok_or_else(|| EvalError::from("큰바른수.값이 없습니다".to_string()))?;
                let parsed = parse_bigint_text(raw, "큰바른수")?;
                Ok(Some(ExactNumeric::from_bigint(parsed)))
            }
            Some(NUMERIC_KIND_RATIONAL) => {
                let num_raw = fields
                    .get("분자")
                    .and_then(|v| match v {
                        Value::String(text) => Some(text.as_str()),
                        _ => None,
                    })
                    .ok_or_else(|| EvalError::from("나눔수.분자가 없습니다".to_string()))?;
                let den_raw = fields
                    .get("분모")
                    .and_then(|v| match v {
                        Value::String(text) => Some(text.as_str()),
                        _ => None,
                    })
                    .ok_or_else(|| EvalError::from("나눔수.분모가 없습니다".to_string()))?;
                let num = parse_bigint_text(num_raw, "나눔수 분자")?;
                let den = parse_bigint_text(den_raw, "나눔수 분모")?;
                if den.is_zero() {
                    return Err("나눔수의 분모는 0일 수 없습니다".to_string().into());
                }
                Ok(Some(ExactNumeric {
                    value: BigRational::new(num, den),
                }))
            }
            Some(NUMERIC_KIND_FACTOR) => {
                if let Some(raw) = fields.get("값").and_then(|v| match v {
                    Value::String(text) => Some(text.as_str()),
                    _ => None,
                }) {
                    let parsed = parse_bigint_text(raw, "곱수 값")?;
                    return Ok(Some(ExactNumeric::from_bigint(parsed)));
                }
                let approx = numeric_pack_approx(value)
                    .ok_or_else(|| EvalError::from("곱수 근사값이 없습니다".to_string()))?;
                if approx.frac_part() != 0 {
                    return Err("곱수 근사값은 정수여야 합니다".to_string().into());
                }
                Ok(Some(ExactNumeric::from_bigint(BigInt::from(
                    approx.int_part(),
                ))))
            }
            _ => Ok(None),
        },
        _ => Ok(None),
    }
}

pub(super) fn exact_cmp(left: &ExactNumeric, right: &ExactNumeric) -> std::cmp::Ordering {
    left.value.cmp(&right.value)
}

pub(super) fn make_integer_value(value: &BigInt) -> Value {
    if let Some(small) = value.to_i32() {
        Value::Fixed64(Fixed64::from_i32(small))
    } else {
        Value::Integer(ddonirang_core::saved_rational::NormalizedLargeIntegerV1::from_integer(value.clone())
            .expect("large integer canonical range checked"))
    }
}

pub(super) fn make_big_int_pack_from_bigint(value: &BigInt) -> Value {
    let mut fields = BTreeMap::new();
    fields.insert("값".to_string(), Value::String(value.to_string()));
    if let Some(v) = value.to_i64() {
        fields.insert(
            NUMERIC_PACK_APPROX_KEY.to_string(),
            Value::Fixed64(Fixed64::from_i64(v)),
        );
    }
    make_numeric_pack(NUMERIC_KIND_BIG_INT, fields)
}

pub(super) fn make_rational_pack_from_big_rational(value: &BigRational) -> Value {
    make_rational_with_intent(value, ExactDisplayIntent::Neutral)
}

pub(super) fn make_rational_with_intent(value: &BigRational, intent: ExactDisplayIntent) -> Value {
    Value::Rational(ddonirang_core::saved_rational::NormalizedRationalValueV1::from_ratio_with_intent(value.clone(), intent))
}

pub(super) fn literal_display_intent(expr: &ddonirang_lang::Expr) -> ExactDisplayIntent {
    match expr.numeric_literal_source.as_ref() {
        Some(source) if source.is_decimal() => ExactDisplayIntent::Decimal,
        Some(_) => ExactDisplayIntent::Neutral,
        None => match &expr.kind {
            ddonirang_lang::ExprKind::Literal(ddonirang_lang::Literal::ExactDecimal { value, .. }) => value.display_intent(),
            _ => ExactDisplayIntent::Legacy,
        },
    }
}

pub(super) fn value_display_intent(value: &Value) -> ExactDisplayIntent {
    match value {
        Value::Rational(value) => value.display_intent(),
        Value::Integer(_) => ExactDisplayIntent::Neutral,
        Value::Fixed64(value) if value.frac_part() == 0 => ExactDisplayIntent::Neutral,
        Value::ExactUnit(value) => value.saved_magnitude().display_intent(),
        _ => ExactDisplayIntent::Legacy,
    }
}

fn exact_numeric_to_value(value: ExactNumeric, prefer_rational: bool) -> Value {
    if prefer_rational || !value.is_integer() {
        make_rational_pack_from_big_rational(&value.value)
    } else {
        let integer = value.value.to_integer();
        make_integer_value(&integer)
    }
}


// Fixed generic software path. The lock pins the code and the numeric profile
// distinguishes saved states and input records that use these functions.
pub(super) fn binary64_transcendental(
    operation: &str,
    input: ddonirang_core::binary64::Binary64Value,
) -> Result<ddonirang_core::binary64::Binary64Value, EvalError> {
    use ddonirang_core::binary64::{Binary64ArithmeticError, Binary64Value};
    use ddonirang_core::UnitDim;
    let required = if matches!(operation, "sin" | "cos" | "tan") { UnitDim::ANGLE } else { UnitDim::NONE };
    if !input.dim().is_dimensionless() && input.dim() != required {
        return Err(unit_error(UnitError::DimensionMismatch { left: input.dim(), right: required }));
    }
    // FIXED64_LINT_ALLOW: pinned software functions consume finite binary64 bits.
    let value = f64::from_bits(input.bits());
    let result = match operation {
        "sin" => libm::sin(value),
        "cos" => libm::cos(value),
        "tan" => libm::tan(value),
        "asin" if (-1.0..=1.0).contains(&value) => libm::asin(value),
        "acos" if (-1.0..=1.0).contains(&value) => libm::acos(value),
        "asin" | "acos" => return Err(EvalError::Binary64Arithmetic(Binary64ArithmeticError::Domain)),
        "atan" => libm::atan(value),
        "ln" if value > 0.0 => libm::log(value),
        "ln" => return Err(EvalError::Binary64Arithmetic(Binary64ArithmeticError::Domain)),
        _ => return Err("8셈수 수식에서 지원하지 않는 함수입니다".to_owned().into()),
    };
    Binary64Value::from_bits(result.to_bits(), UnitDim::NONE)
        .map_err(|_| EvalError::Binary64Arithmetic(Binary64ArithmeticError::Overflow))
}

#[cfg(test)]
mod approximation_tests {
    use super::*;

    #[test]
    fn large_exact_numbers_are_divided_before_narrowing_and_never_cut() {
        let ratio = |numer: i64, denom: i64| make_rational_with_intent(
            &BigRational::new(numer.into(), denom.into()), ExactDisplayIntent::Neutral);
        assert_eq!(numeric_pack_approx(&ratio(1, 3)), Some(Fixed64::from_i64(1) / Fixed64::from_i64(3)));
        assert_eq!(numeric_pack_approx(&ratio(-7, 2)), Some(Fixed64::from_i64(-7) / Fixed64::from_i64(2)));
        assert_eq!(numeric_pack_approx(&ratio(5_000_000_000, 1_000_000_001)).map(Fixed64::int_part), Some(4));
        assert_eq!(numeric_pack_approx(&ratio(50_000_000_001, 10)), None);
        assert_eq!(numeric_pack_approx(&make_big_int_pack_from_bigint(&12.into())), Some(Fixed64::from_i64(12)));
        for large in [5_000_000_000_i64, -5_000_000_000] {
            assert_eq!(numeric_pack_approx(&make_big_int_pack_from_bigint(&large.into())), None);
        }
        for value in [ratio(50_000_000_001, 10), make_integer_value(&5_000_000_000_i64.into())] {
            assert!(matches!(value_to_fixed64_coerce(&value), Err(EvalError::ArithmeticFault(ddonirang_core::ArithmeticFaultKind::Overflow))));
        }
    }
}

/// The whole number a range bound stands for, when it is one.
pub(super) fn whole_range_bound(value: &Value) -> Option<BigInt> {
    match value {
        Value::ExactNumber(number) if number.dim().is_dimensionless() => match number.number().to_rational() {
            Ok(ratio) if ratio.is_integer() => Some(ratio.to_integer()),
            _ => None,
        },
        Value::Integer(number) => Some(number.ratio().to_integer()),
        Value::Fixed64(number) if number.frac_part() == 0 => Some(BigInt::from(number.int_part())),
        _ => None,
    }
}

/// What to say when a range without a step starts above its end.
pub(super) fn backward_range_message(bounds: Option<(String, String)>) -> String {
    let lead = match bounds {
        Some((from, to)) => format!("처음({from})이 끝({to})보다 큰데"),
        None => "처음이 끝보다 큰데".to_string(),
    };
    format!("E_RANGE_STEP_DIRECTION: {lead} 간격을 적지 않았습니다. 간격을 빼면 1씩 올라갑니다. 내려가려면 `5..(-1)..=3`처럼 가운데에 음수 간격을 적고, 0번 돌아도 되는 되풀이는 `0..<개수`처럼 끝을 빼는 꼴로 적으세요")
}

#[cfg(test)]
mod probable_prime_tests {
    use super::*;

    #[test]
    fn primality_agrees_with_a_sieve_and_rejects_known_strong_pseudoprimes() {
        const LIMIT: usize = 100_000;
        let mut prime = vec![true; LIMIT + 1];
        prime[0] = false;
        prime[1] = false;
        for step in 2..=316 {
            if prime[step] {
                for multiple in (step * step..=LIMIT).step_by(step) {
                    prime[multiple] = false;
                }
            }
        }
        for (n, expected) in prime.iter().enumerate() {
            assert_eq!(is_probable_prime_bigint(&BigInt::from(n)), *expected, "{n}");
        }
        for n in (103..=LIMIT).step_by(2).filter(|n| prime[*n]) {
            assert!(is_strong_lucas_probable_prime(&BigInt::from(n)), "{n}");
        }
        // Strong pseudoprimes to the first 8, 11, 12 and 13 prime bases.
        for (left, right) in [(10_670_053_i64, 32_010_157_i64), (149_491, 747_451 * 34_233_211),
            (399_165_290_221, 798_330_580_441), (1_287_836_182_261, 2_575_672_364_521)] {
            assert!(!is_probable_prime_bigint(&(BigInt::from(left) * BigInt::from(right))), "{left} * {right}");
        }
        // Mersenne primes of 89, 127 and 521 bits, and a composite Mersenne number.
        for (power, expected) in [(89, true), (127, true), (521, true), (101, false)] {
            assert_eq!(is_probable_prime_bigint(&((BigInt::from(1u8) << power) - 1)), expected, "2^{power} - 1");
        }
    }
}
