//! Transparent, local financing estimates. No lender fees, insurance, or
//! unsupported developer instalment interest assumptions are invented.
use crate::model::Rp;
use serde::Serialize;

const MAX_PRICE: f64 = 1_000_000_000_000.0;
const MAX_ANNUAL_RATE: f64 = 100.0;
const MAX_MONTHS: u32 = 600;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MortgageResult {
    pub loan_amount: f64,
    pub monthly_payment: f64,
    pub total_repayment: f64,
    pub overpayment: f64,
    pub total_cost: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InstallmentResult {
    pub remaining: f64,
    pub monthly_payment: f64,
    pub last_payment: f64,
    pub total_cost: f64,
}

fn kopecks_to_rub(kopecks: i64) -> f64 {
    kopecks as f64 / 100.0
}

fn input_money(value: f64, field: &str) -> Rp<i64> {
    if !value.is_finite() || !(0.0..=MAX_PRICE).contains(&value) {
        return Err(format!("{field}: укажите сумму от 0 до 1 трлн ₽."));
    }
    // Major-unit inputs are normalized to the nearest kopeck once.
    Ok((value * 100.0).round() as i64)
}

fn terms(price: f64, down_payment: f64, months: u32) -> Rp<(i64, i64)> {
    let price_minor = input_money(price, "Стоимость объекта")?;
    let down_minor = input_money(down_payment, "Первоначальный взнос")?;
    if price < 0.01 || price_minor == 0 {
        return Err("Стоимость объекта должна быть не менее 0,01 ₽.".into());
    }
    if down_payment > price || down_minor > price_minor {
        return Err("Первоначальный взнос не может превышать стоимость объекта.".into());
    }
    if !(1..=MAX_MONTHS).contains(&months) {
        return Err("Укажите целый срок от 1 до 600 месяцев.".into());
    }
    Ok((price_minor, down_minor))
}

fn round_minor(value: f64) -> Rp<i64> {
    // All supported scenarios fit within exact integer representation. Validate
    // anyway, so a change in input bounds cannot silently saturate a cast.
    if !value.is_finite() || !(0.0..=9_000_000_000_000_000.0).contains(&value) {
        return Err("Расчётная сумма превышает допустимый диапазон.".into());
    }
    Ok(value.round() as i64)
}

/// Estimate a fixed-rate mortgage with standard monthly annuity payments.
/// annual_rate is nominal annual percent (e.g. 12 means 12%). Calculations are
/// made before display rounding; a lender's payment schedule may round each
/// payment differently. Total repayment excludes the initial down payment.
pub fn mortgage(
    price: f64,
    down_payment: f64,
    annual_rate: f64,
    months: u32,
) -> Rp<MortgageResult> {
    let (price_minor, down_minor) = terms(price, down_payment, months)?;
    if !annual_rate.is_finite() || !(0.0..=MAX_ANNUAL_RATE).contains(&annual_rate) {
        return Err("Годовая ставка должна быть от 0 до 100%.".into());
    }
    let loan = price_minor - down_minor;
    let n = f64::from(months);
    let r = annual_rate / 1200.0;
    let monthly = if loan == 0 || r == 0.0 {
        loan as f64 / n
    } else {
        // Standard annuity P*r/(1-(1+r)^(-n)); log1p/expm1 avoid loss of
        // precision for near-zero rates and avoid positive-power overflow.
        let denominator = -(-n * r.ln_1p()).exp_m1();
        if denominator == 0.0 {
            // Rate so tiny that even the stable denominator underflowed.
            loan as f64 / n
        } else {
            loan as f64 * (r / denominator)
        }
    };
    let monthly_minor = round_minor(monthly)?;
    let total_minor = round_minor(monthly * n)?.max(loan);
    let interest_minor = total_minor - loan;
    let total_cost = total_minor
        .checked_add(down_minor)
        .ok_or("Расчётная сумма слишком велика.")?;
    Ok(MortgageResult {
        loan_amount: kopecks_to_rub(loan),
        monthly_payment: kopecks_to_rub(monthly_minor),
        total_repayment: kopecks_to_rub(total_minor),
        overpayment: kopecks_to_rub(interest_minor),
        total_cost: kopecks_to_rub(total_cost),
    })
}

/// Split the remaining stated purchase price into equal-sized approximate
/// monthly instalments. All rounding is in integer kopecks; the last payment
/// adjusts the remainder so no additional sum or negative payment is implied.
/// Developer-specific fees, balloon payments and interest are not assumed.
pub fn installment(price: f64, down_payment: f64, months: u32) -> Rp<InstallmentResult> {
    let (price_minor, down_minor) = terms(price, down_payment, months)?;
    let remaining = price_minor - down_minor;
    let n = i64::from(months);
    let mut regular = (remaining + n / 2) / n;
    if regular * (n - 1) > remaining {
        // Tiny balances can round every normal payment up by a kopeck,
        // overpaying before the last month. Round down in that rare case.
        regular = remaining / n;
    }
    let last = remaining - regular * (n - 1);
    Ok(InstallmentResult {
        remaining: kopecks_to_rub(remaining),
        monthly_payment: kopecks_to_rub(regular),
        last_payment: kopecks_to_rub(last),
        total_cost: kopecks_to_rub(price_minor),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_annuity_and_total_cost() {
        // Fixed-rate 100,000 principal, 6% nominal, 360 payments.
        // Standard formula before rounding: 599.550525... per month.
        let x = mortgage(120_000.0, 20_000.0, 6.0, 360).unwrap();
        assert_eq!(x.loan_amount, 100_000.0);
        assert_eq!(x.monthly_payment, 599.55);
        assert_eq!(x.total_repayment, 215_838.19);
        assert_eq!(x.overpayment, 115_838.19);
        assert_eq!(x.total_cost, 235_838.19);
        let one_month = mortgage(1_000.0, 0.0, 12.0, 1).unwrap();
        assert_eq!(one_month.monthly_payment, 1_010.0);
        assert_eq!(one_month.overpayment, 10.0);
    }

    #[test]
    fn zero_near_zero_and_full_down_payment() {
        let x = mortgage(120_000.0, 20_000.0, 0.0, 120).unwrap();
        assert_eq!(x.monthly_payment, 833.33);
        assert_eq!(x.total_repayment, 100_000.0);
        assert_eq!(x.overpayment, 0.0);
        assert_eq!(x.total_cost, 120_000.0);
        let near = mortgage(120_000.0, 20_000.0, 1e-12, 120).unwrap();
        assert_eq!(near, x);
        let full = mortgage(2_000_000.0, 2_000_000.0, 18.0, 240).unwrap();
        assert_eq!(full.loan_amount, 0.0);
        assert_eq!(full.monthly_payment, 0.0);
        assert_eq!(full.total_repayment, 0.0);
        assert_eq!(full.overpayment, 0.0);
        assert_eq!(full.total_cost, 2_000_000.0);
    }

    #[test]
    fn instalment_rounding_and_boundaries() {
        let x = installment(1_000.01, 100.0, 3).unwrap();
        assert_eq!(x.remaining, 900.01);
        assert_eq!(x.monthly_payment, 300.0);
        assert_eq!(x.last_payment, 300.01);
        assert_eq!(x.total_cost, 1_000.01);
        let rounded_up = installment(10.01, 0.0, 3).unwrap();
        assert_eq!(rounded_up.monthly_payment, 3.34);
        assert_eq!(rounded_up.last_payment, 3.33);
        let tiny = installment(0.06, 0.0, 10).unwrap();
        assert_eq!(tiny.monthly_payment, 0.0);
        assert_eq!(tiny.last_payment, 0.06);
        let full = installment(100.0, 100.0, 1).unwrap();
        assert_eq!(full.remaining, 0.0);
        assert_eq!(full.monthly_payment, 0.0);
        assert_eq!(full.last_payment, 0.0);
        assert_eq!(full.total_cost, 100.0);
        let high = mortgage(MAX_PRICE, 0.0, MAX_ANNUAL_RATE, MAX_MONTHS).unwrap();
        assert!(high.total_cost.is_finite() && high.overpayment > MAX_PRICE);
    }

    #[test]
    fn rejects_invalid_terms() {
        for (price, down, n) in [
            (0.0, 0.0, 120),
            (0.001, 0.0, 120),
            (0.009, 0.0, 120),
            (-1.0, 0.0, 120),
            (f64::NAN, 1.0, 120),
            (f64::INFINITY, 1.0, 120),
            (MAX_PRICE + 1.0, 0.0, 120),
            (100.0, -1.0, 120),
            (100.0, 101.0, 120),
            (100.0, f64::NAN, 120),
            (100.0, 10.0, 0),
            (100.0, 10.0, 601),
        ] {
            assert!(mortgage(price, down, 6.0, n).is_err());
            assert!(installment(price, down, n).is_err());
        }
        for rate in [-0.1, 100.001, f64::NAN, f64::INFINITY] {
            assert!(mortgage(100.0, 10.0, rate, 12).is_err());
        }
    }
}
