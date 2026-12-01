//! 中转内置价格与覆盖规则测试

use std::collections::BTreeMap;

use gateway_admin::ports::provider::{ProviderAdmin, ProviderUsagePricingInput};
use gateway_core::metering::{ModelPriceOverride, TokenPrice, TokenPriceOverride, Usage};

use crate::support::ports_with_account;

fn admin() -> std::sync::Arc<dyn ProviderAdmin> {
    let ports = ports_with_account("acct_relay", "http://127.0.0.1:9/v1");
    provider_newapi::initialize(&ports).unwrap().admin
}

fn input(model: &str) -> ProviderUsagePricingInput {
    let mut usage = Usage::new();
    usage.input_tokens = Some(1_000_000);
    usage.cached_input_tokens = Some(900_000);
    usage.cache_write_input_tokens = Some(20_000);
    usage.output_tokens = Some(100_000);
    ProviderUsagePricingInput {
        upstream_model_id: model.to_owned(),
        service_tier: None,
        usage,
    }
}

fn total(
    admin: &dyn ProviderAdmin,
    model: &str,
    pricing: Option<&ModelPriceOverride>,
) -> Option<String> {
    admin
        .evaluate_usage_pricing(&input(model), pricing)
        .unwrap()
        .map(|breakdown| breakdown.calculated_cost().total().amount().canonical())
}

fn price(value: &str) -> TokenPrice {
    TokenPrice::try_from(value.to_owned()).unwrap()
}

#[test]
fn catalog_lists_builtin_standard_prices() {
    let catalog = admin().pricing_catalog();
    let kimi = &catalog["k3.1-pro-highspeed"];
    assert_eq!(kimi.multiplier_bps, 10_000);
    assert_eq!(kimi.bands.keys().collect::<Vec<_>>(), ["standard"]);
    assert_eq!(kimi.bands["standard"].input, price("4"));
    assert_eq!(
        catalog["gpt-6.1-sol"].bands["standard"].cache_read,
        price("0.1")
    );
}

#[test]
fn unconfigured_models_use_builtin_prices() {
    let admin = admin();
    // 0.1M 未命中 × 4 + 0.9M 命中 × 0.2 + 0.1M 输出 × 20
    assert_eq!(
        total(admin.as_ref(), "k3.1-pro-highspeed", None).as_deref(),
        Some("2.58")
    );
    assert_eq!(total(admin.as_ref(), "unknown-model", None), None);
    for (model, expected) in [
        ("codex-auto-review", "0"),
        ("gpt-6.2-astra", "5.2"),
        ("gpt-6.2-sol", "1.3"),
        ("glm-5.3", "0.814"),
        ("glm-5.4", "0.814"),
        ("deepseek-v4-pro", "0.5676"),
        ("deepseek-flash", "0.1554"),
        ("deepseek-v4-flash", "0.1554"),
        ("deepseek-v4-flash-vision-exp", "0.1554"),
    ] {
        assert_eq!(
            total(admin.as_ref(), model, None).as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn overrides_take_precedence_by_band_and_multiplier() {
    let admin = admin();
    let multiplier_only = ModelPriceOverride {
        multiplier_bps: 20_000,
        bands: BTreeMap::new(),
    };
    assert_eq!(
        total(admin.as_ref(), "k3.1-pro-highspeed", Some(&multiplier_only)).as_deref(),
        Some("5.16")
    );
    let custom = ModelPriceOverride {
        multiplier_bps: 10_000,
        bands: BTreeMap::from([(
            "standard".to_owned(),
            TokenPriceOverride {
                input: price("1"),
                output: price("1"),
                cache_read: price("0"),
                cache_write: price("1"),
            },
        )]),
    };
    // 0.1M × 1 + 0.1M × 1
    for model in [
        "k3.1-pro-highspeed",
        "glm-5.3",
        "glm-5.4",
        "deepseek-flash",
        "deepseek-v4-pro",
        "codex-auto-review",
    ] {
        assert_eq!(
            total(admin.as_ref(), model, Some(&custom)).as_deref(),
            Some("0.2")
        );
    }
    assert_eq!(
        total(admin.as_ref(), "glm-5.4", Some(&multiplier_only)).as_deref(),
        Some("1.628")
    );
}
