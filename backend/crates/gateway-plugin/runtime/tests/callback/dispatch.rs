//! 验证回调方法精确分派，未知方法不进入其他能力的授权或资源处理

use gateway_admin::{
    model::plugins::management::PluginManagementRequest, ports::plugin_management::PluginManagement,
};
use serde_json::{Value, json};

#[tokio::test]
async fn callback_dispatch_keeps_admin_behavior_and_limits_key_reads() {
    let Some(environment) = crate::support::environment::Environment::create().await else {
        eprintln!("SKIP: plugin integration environment absent");
        return;
    };
    let (runtime, core) = environment.plugin(json!({
        "management_registration":{"routes":[{"method":"GET","path":"dispatch","request_content_types":[],"response_content_types":["application/json"]}]},
        "data_queries":[
            {"method":"host.unknown","query":{}},
            {"method":"host.middleware.unknown","query":{}},
            {"method":"host.upstream.unknown","query":{}},
            {"method":"host.http.unknown","query":{}},
            {"method":gateway_plugin_sdk::call::host::HTTP_DO,"query":{}},
            {"method":gateway_plugin_sdk::call::middleware::NEXT_METHOD,"query":{}},
            {"method":gateway_plugin_sdk::call::middleware::http::DISPATCH_METHOD,"params":{}},
            {"method":gateway_plugin_sdk::call::host::MODEL_EXECUTE,"query":{}},
            {"method":gateway_plugin_sdk::call::services::CALL_METHOD,"params":{"operation":"settings.replace","input":null}},
            {"method":gateway_plugin_sdk::call::services::usage::STATISTICS_QUERY,"query":{}}
        ]
    })).await;
    let generation = core
        .snapshots()
        .acquire()
        .unwrap()
        .extensions()
        .unwrap()
        .clone();
    let view = runtime.views(&generation).await.unwrap().remove(0);
    let request = || PluginManagementRequest {
        request_context: None,
        headers: Vec::new(),
        method: "GET".into(),
        path: "dispatch".into(),
        query: String::new(),
        content_type: None,
        body: Vec::new(),
        request_id: "callback-dispatch".into(),
    };
    let response = runtime
        .handle(&generation, &view.target, request())
        .await
        .unwrap();
    let results: Vec<Value> = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(
        results
            .iter()
            .take(6)
            .map(|result| result["error"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "unsupported",
            "unsupported",
            "unsupported",
            "unsupported",
            "invalid_input",
            "permission_denied"
        ]
    );
    let response = runtime
        .handle_key_read(&generation, &view.target, request())
        .await
        .unwrap();
    let results: Vec<Value> = serde_json::from_slice(&response.body).unwrap();
    // Key 调用在回调分派前拒绝权限较高的能力；只读用量请求仍进入输入校验
    for result in &results[..9] {
        assert_eq!(result["error"], "permission_denied");
    }
    assert_eq!(results[9]["error"], "invalid_input");
    drop(generation);
    environment.release_plugin_accounts(&runtime);
    runtime.shutdown().await;
    drop(core);
    drop(runtime);
    environment.close().await;
}
