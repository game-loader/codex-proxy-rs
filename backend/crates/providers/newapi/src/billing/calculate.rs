//! 中转用量按生效的标准档价格计算费用

use gateway_core::metering::{
    CalculatedCostAmounts, CalculatedCostBreakdown, CalculatedCostRates, CurrencyCode, Decimal,
    ModelPriceOverride, Money,
};

/// 按生效的 `standard` 档价格估算费用，缺少价目时不估算
#[must_use]
pub fn billing_breakdown(
    input_tokens: u64,
    output_tokens: u64,
    cached_input_tokens: u64,
    cache_write_input_tokens: u64,
    pricing: Option<&ModelPriceOverride>,
) -> Option<CalculatedCostBreakdown> {
    let pricing = pricing?;
    let rates = pricing.bands.get("standard")?;
    let uncached = input_tokens
        .checked_sub(cached_input_tokens)?
        .checked_sub(cache_write_input_tokens)?;
    let input = u128::from(uncached).checked_mul(rates.input.ticks_per_token())?;
    let cache_read =
        u128::from(cached_input_tokens).checked_mul(rates.cache_read.ticks_per_token())?;
    let cache_write =
        u128::from(cache_write_input_tokens).checked_mul(rates.cache_write.ticks_per_token())?;
    let output = u128::from(output_tokens).checked_mul(rates.output.ticks_per_token())?;
    let total = input
        .checked_add(cache_read)?
        .checked_add(cache_write)?
        .checked_add(output)?;
    CalculatedCostBreakdown::new(
        CalculatedCostAmounts::new(
            usd_money(input)?,
            usd_money(output)?,
            usd_money(cache_read)?,
            usd_money(cache_write)?,
            usd_money(total)?,
            usd_money(total)?,
        ),
        CalculatedCostRates::new(
            usd_per_million(rates.input.ticks_per_token())?,
            usd_per_million(rates.output.ticks_per_token())?,
            usd_per_million(rates.cache_read.ticks_per_token())?,
            usd_per_million(rates.cache_write.ticks_per_token())?,
        ),
        None,
        100,
    )
    .with_custom_multiplier(pricing.multiplier_bps)
}

fn usd_money(ticks: u128) -> Option<Money> {
    Some(Money::new(
        Decimal::from_scaled(ticks).ok()?,
        CurrencyCode::new("USD").ok()?,
    ))
}

fn usd_per_million(per_token_ticks: u128) -> Option<Money> {
    usd_money(per_token_ticks.checked_mul(1_000_000)?)
}
