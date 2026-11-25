//! 验证外部价格源的 Provider 选择、免费价格与无效文档拒绝

use gateway_admin::ports::pricing::{PricingCatalogSource, PricingSourceModel, PricingSourceScope};
use gateway_host::pricing;
use serde_json::json;

fn direct_scope(vendors: &[&str]) -> PricingSourceScope {
    PricingSourceScope {
        catalogs: vendors
            .iter()
            .map(|vendor| (vendor.to_string(), PricingCatalogSource::Direct))
            .collect(),
    }
}

#[test]
fn source_selects_supported_providers_and_preserves_free_prices() {
    let catalog = json!({
        "openai":{"models":{
            "free":{"modalities":{"output":["text"]},"cost":{"input":0,"output":0}},
            "normal":{"modalities":{"output":["text"]},"cost":{"input":2.5,"output":10,"cache_read":0.25}},
            "image":{"modalities":{"output":["image"]},"cost":{"input":1,"output":2}},
            "invalid":{"modalities":{"output":["text"]},"cost":{"input":-1,"output":2}},
            "wrong-tier":{"modalities":{"output":["text"]},"cost":{"input":1,"output":2,"tiers":[{"tier":{"size":200000},"input":2,"output":4}]}}
        }},
        "xai":{"models":{}},
        "unrelated":{"models":{"secret":{}}}
    });
    let result = pricing::decode_catalog(
        &serde_json::to_vec(&catalog).unwrap(),
        &direct_scope(&["openai", "xai"]),
    )
    .unwrap();
    let models = &result.prices["openai"];
    assert_eq!(models.len(), 2);
    assert_eq!(models["free"].bands["standard"].input.ticks_per_token(), 0);
    assert_eq!(
        models["normal"].bands["standard"]
            .cache_read
            .ticks_per_token(),
        2500
    );
    assert_eq!(result.skipped.len(), 3);
    assert!(!result.prices.contains_key("unrelated"));
}

#[test]
fn source_rejects_empty_partial_or_malformed_documents() {
    let scope = direct_scope(&["openai", "xai"]);
    for document in [
        json!({}),
        json!({"openai":{"models":{}}}),
        json!({"openai":{"models":{}},"xai":{"models":{}}}),
    ] {
        assert!(pricing::decode_catalog(&serde_json::to_vec(&document).unwrap(), &scope).is_err());
    }
    assert!(pricing::decode_catalog(b"not json", &scope).is_err());
}

#[test]
fn relay_sources_merge_into_newapi_with_source_precedence() {
    let catalog = json!({
        "openai":{"models":{}},
        "xai":{"models":{}},
        "deepseek":{"models":{
            "deepseek-v4-flash":{"modalities":{"output":["text"]},"cost":{"input":0.15,"output":0.6,"reasoning":0.6,"cache_read":0.003}},
            "odd-reasoning":{"modalities":{"output":["text"]},"cost":{"input":1,"output":2,"reasoning":3}}
        }},
        "zai":{"models":{
            "glm-5.3":{"modalities":{"output":["text"]},"cost":{"input":1.4,"output":4.4,"cache_read":0.26,"cache_write":0}}
        }},
        "zhipuai":{"models":{
            "glm-5.3":{"modalities":{"output":["text"]},"cost":{"input":1.19,"output":4.18}},
            "glm-4.6v":{"modalities":{"output":["text"]},"cost":{"input":0.1,"output":0.4,"tiers":[{"tier":{"type":"context","size":32000},"input":0.3,"output":0.9}]}}
        }}
    });
    let mut scope = direct_scope(&["openai", "xai"]);
    scope.catalogs.insert(
        "newapi".into(),
        PricingCatalogSource::OrderedStandard(&["deepseek", "zai", "zhipuai"]),
    );
    let result = pricing::decode_catalog(&serde_json::to_vec(&catalog).unwrap(), &scope).unwrap();
    let relayed = &result.prices["newapi"];

    assert_eq!(relayed.len(), 2);
    let flash = &relayed["deepseek-v4-flash"].bands["standard"];
    assert_eq!(flash.output.ticks_per_token(), 6_000);
    assert_eq!(flash.cache_read.ticks_per_token(), 30);
    // 同名模型采用国际站价格，不被后续来源覆盖
    assert_eq!(
        relayed["glm-5.3"].bands["standard"].input.ticks_per_token(),
        14_000
    );
    assert!(
        result
            .skipped
            .contains(&"deepseek/odd-reasoning".to_owned())
    );
    assert!(result.skipped.contains(&"zhipuai/glm-4.6v".to_owned()));
    assert!(!result.prices.contains_key("deepseek"));
}

#[test]
fn source_exposes_google_anthropic_and_vertex_reference_prices_with_supported_context_tiers() {
    let source = json!({
        "openai":{"models":{}}, "xai":{"models":{}},
        "google":{"models":{
            "flash":{"modalities":{"output":["text"]},"cost":{"input":0.3,"output":2.5,"input_audio":1}},
            "pro":{"modalities":{"output":["text"]},"cost":{"input":1.25,"output":10,"tiers":[{"tier":{"type":"context","size":200000},"input":2.5,"output":15}]}},
            "image":{"modalities":{"output":["text","image"]},"cost":{"input":0.5,"output":3}}
        }},
        "anthropic":{"models":{"sonnet":{"modalities":{"output":["text"]},"cost":{"input":2,"output":10,"cache_write":2.5,"cache_read":0.1}}}},
        "google-vertex":{"models":{"openai/gpt-oss-120b-maas":{"modalities":{"output":["text"]},"cost":{"input":0.09,"output":0.36}}}}
    });
    let mut scope = direct_scope(&["openai", "xai"]);
    scope.catalogs.insert(
        "mapped-provider".into(),
        PricingCatalogSource::References(
            [
                ("flash-ref", "google", "flash"),
                ("pro-ref", "google", "pro"),
                ("image-ref", "google", "image"),
                ("sonnet-ref", "anthropic", "sonnet"),
                ("oss-ref", "google-vertex", "openai/gpt-oss-120b-maas"),
            ]
            .into_iter()
            .map(|(id, provider, model)| {
                (
                    id.to_owned(),
                    PricingSourceModel {
                        provider: provider.to_owned(),
                        model: model.to_owned(),
                    },
                )
            })
            .collect(),
        ),
    );
    let result = pricing::decode_catalog(&serde_json::to_vec(&source).unwrap(), &scope).unwrap();
    let models = &result.prices["mapped-provider"];
    assert_eq!(
        models["flash-ref"].bands["standard"]
            .input
            .ticks_per_token(),
        3000
    );
    assert_eq!(
        models["pro-ref"].bands["long_standard"]
            .output
            .ticks_per_token(),
        150000
    );
    assert_eq!(
        models["sonnet-ref"].bands["standard"]
            .cache_write
            .ticks_per_token(),
        25000
    );
    assert_eq!(
        models["oss-ref"].bands["standard"].output.ticks_per_token(),
        3600
    );
    assert_eq!(result.skipped, ["mapped-provider/image-ref"]);
}

#[test]
fn source_reads_the_registered_scope_without_a_host_allowlist() {
    let price = json!({"modalities":{"output":["text"]},"cost":{"input":1,"output":2}});
    let source = serde_json::to_vec(
        &json!({"custom-vendor":{"models":{"v1":price}}, "other":{"models":{"v1":price}}}),
    )
    .unwrap();
    let scope = direct_scope(&["custom-vendor"]);
    let preview = pricing::decode_catalog(&source, &scope).unwrap();
    assert_eq!(preview.prices.keys().collect::<Vec<_>>(), ["custom-vendor"]);
}
