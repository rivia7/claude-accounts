//! cca 自己的 MCP 服务（多账号协作的 swarm/mcp.rs、在 iPhone 上登录时接着做的 login/ios_agent.rs）都要的几样：工具的说明、JSON-RPC 的回话

use crate::dict;
use crate::py::json;
use crate::py::obj::{Dict, List, V};

/// 一个参数：种类和说明
pub fn prop(kind: &str, desc: &str) -> V {
    V::Dict(dict! { "type" => kind, "description" => desc })
}

pub fn tool_doc(name: &str, desc: &str, props: &[(&str, V)], required: &[&str]) -> V {
    let p = Dict::new();
    for (k, v) in props {
        p.set(*k, v.clone());
    }
    let req = List::new();
    for r in required {
        req.push(*r);
    }
    V::Dict(
        dict! { "name" => name, "description" => desc, "inputSchema" => dict! { "type" => "object", "properties" => p, "required" => req } },
    )
}

/// `initialize` 的回话（只有工具）。instructions：给会话里的模型的说明
pub fn hello(params: &Dict, name: &str, instructions: &str) -> V {
    V::Dict(dict! {
        "protocolVersion" => params.str("protocolVersion").map_or_else(|| "2025-06-18".to_string(), |v| v.to_string()),
        "capabilities" => dict! { "tools" => Dict::new() },
        "serverInfo" => dict! { "name" => name, "version" => env!("CARGO_PKG_VERSION") },
        "instructions" => instructions,
    })
}

pub fn rpc_result(id: V, result: V) -> String {
    json::dumps(&V::Dict(dict! { "jsonrpc" => "2.0", "id" => id, "result" => result }), json::LINE)
}

pub fn rpc_error(id: V, code: i64, message: &str) -> String {
    json::dumps(
        &V::Dict(dict! { "jsonrpc" => "2.0", "id" => id, "error" => dict! { "code" => code, "message" => message } }),
        json::LINE,
    )
}
